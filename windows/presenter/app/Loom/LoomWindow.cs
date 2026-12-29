#nullable enable

using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.UI.Dispatching;

namespace Loom
{
    [Flags]
    internal enum LoomPresenterState : uint
    {
        Free = 0,
        Refuses = 1,
        Draws = 2
    }

    public sealed class LoomWindow : IDisposable
    {
        private nint _handle;
        private (string Name, LoomArgument Value)[] _values = [];

        public LoomWindow() : this(LoomContext.Shared)
        {
        }

        public LoomWindow(LoomLibraries libraries) : this(new LoomContext(libraries))
        {
        }

        private LoomWindow(LoomContext context)
        {
            Context = context;
            _handle = context.Add();
        }

        ~LoomWindow() => Free();

        internal LoomContext Context { get; }

        internal nint Handle => _handle != 0 ? _handle : throw new ObjectDisposedException(nameof(LoomWindow));

        public unsafe void Theme(bool dark, ReadOnlySpan<LoomThemeColor> colors, ReadOnlySpan<LoomTextStyle> fonts = default, bool rightToLeft = false)
        {
            using var theme = new LoomWrittenTheme(dark, colors, fonts, rightToLeft);
            var environment = theme.Environment;
            LoomNative.loom_presenter_window_theme(Handle, &environment, theme.Materials, theme.MaterialCount);
        }

        public unsafe void Values(params (string Name, LoomArgument Value)[]? values)
        {
            values ??= [];
            if (_values.AsSpan().SequenceEqual(values))
            {
                return;
            }

            using var arena = new LoomArena();
            var fields = arena.Fields(values.Length);
            for (int i = 0; i < values.Length; i++)
            {
                fields[i] = new LoomField(arena.String(values[i].Name), values[i].Value.Write(arena));
            }

            if (LoomNative.loom_presenter_window_values(Handle, fields, (nuint)values.Length) != LoomStatus.Ok)
            {
                throw new InvalidOperationException(LoomNative.loom_error().ToString());
            }

            _values = Array.ConvertAll(values, x => (x.Name, x.Value.Kept()));
        }

        public void Dispose()
        {
            Free();
            GC.SuppressFinalize(this);
        }

        private void Free()
        {
            if (Interlocked.Exchange(ref _handle, 0) is not 0 and var handle)
            {
                LoomNative.loom_presenter_window_free(handle);
            }
        }
    }

    internal sealed unsafe partial class LoomContext(LoomLibraries libraries)
    {
        private static readonly List<LoomContext> _all = new();

        [ThreadStatic]
        private static LoomContext? _shared;

        private readonly Dictionary<ulong, LoomView> _followed = new();
        private readonly Stack<LoomView> _measuring = new();
        private DispatcherQueue? _dispatcher;
        private GCHandle _handle;
        private nint _native;

        public static ulong Assets { get; set; }

        public static bool? PowerSaving { get; set; }

        public static LoomContext Shared => _shared ??= new LoomContext(LoomLibraries.Shared);

        public LoomArena Texts { get; } = new();

        public LoomArena Glyphs { get; } = new();

        public nint Engine { get; private set; }

        public LoomImplementation[] Functions { get; private set; } = [];

        public LoomWindow? Around => _measuring.TryPeek(out var view) ? view.Presenter?.Window : null;

        public nint Add()
        {
            var isFirst = _native == 0;
            if (isFirst)
            {
                _handle = GCHandle.Alloc(this);
            }

            var owner = new LoomPresenterOwner { Context = (void*)GCHandle.ToIntPtr(_handle), Ended = EndedCallback };
            nint context, window;
            var status = LoomNative.loom_presenter_window_create(_native, &owner, null, &context, &window);
            if (status != LoomStatus.Ok)
            {
                throw new InvalidOperationException("The window's engine could not be made.");
            }

            _native = context;
            if (isFirst)
            {
                LoomNative.loom_presenter_graphics(_native, GraphicsCallback);
                _dispatcher = DispatcherQueue.GetForCurrentThread();
                lock (_all)
                {
                    _all.Add(this);
                }

                Surround();
            }

            return window;
        }

        public static void Surround(Action change)
        {
            LoomContext[] all;
            lock (_all)
            {
                change();
                all = _all.ToArray();
            }

            foreach (var context in all)
            {
                if (context._dispatcher?.HasThreadAccess != false)
                {
                    context.Surround();
                }
                else
                {
                    context._dispatcher.TryEnqueue(context.Surround);
                }
            }
        }

        private void Surround()
        {
            if (_native == 0)
            {
                return;
            }

            ulong assets;
            bool? saves;
            lock (_all)
            {
                (assets, saves) = (Assets, PowerSaving);
            }

            var surroundings = new LoomPresenterSurroundings
            {
                Assets = assets,
                PowerSaving = saves switch { null => LoomPresenterChoice.Follows, true => LoomPresenterChoice.On, false => LoomPresenterChoice.Off }
            };
            LoomNative.loom_presenter_surroundings(_native, &surroundings);
        }

        public void Begin()
        {
            if (Engine != 0)
            {
                return;
            }

            Functions = libraries.Seal();
            using var arena = new LoomArena();
            var names = (LoomString*)arena.Alloc((nuint)(Functions.Length * sizeof(LoomString)));
            for (int i = 0; i < Functions.Length; i++)
            {
                names[i] = arena.String(Functions[i].Name);
            }

            var context = (void*)GCHandle.ToIntPtr(_handle);
            var app = new LoomApp { Context = context, Functions = names, FunctionCount = (nuint)Functions.Length };
            var assets = new LoomPresenterAssets { Context = context };
            LoomView.Answer(&app, &assets);

            nint engine;
            var status = LoomNative.loom_presenter_begin(_native, &app, &assets, &engine);
            Engine = engine;
            if (status != LoomStatus.Ok)
            {
                throw new InvalidOperationException(LoomNative.loom_error().ToString());
            }
        }

        public string Explain(string error) => libraries.Explain(error);

        public bool IsReady(ulong port) => LoomNative.loom_presenter_ready(_native, port) != 0;

        public bool IsAsking => State(ulong.MaxValue).HasFlag(LoomPresenterState.Refuses);

        public LoomPresenterState State(ulong port) => LoomNative.loom_presenter_state(_native, port);

        public void Later(ulong port, Action call) => LoomNative.loom_presenter_later(_native, port, RunCallback, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(call)));

        public void Follow(ulong subscription, LoomView view) => _followed[subscription] = view;

        public LoomView? Unfollow(ulong subscription) => _followed.Remove(subscription, out var view) ? view : null;

        public void Measure(LoomView view) => _measuring.Push(view);

        public void Measured() => _measuring.Pop();

        private void End()
        {
            lock (_all)
            {
                _all.Remove(this);
            }

            _native = Engine = 0;
            _handle.Free();
            Texts.Dispose();
            Glyphs.Dispose();
            if (_shared == this)
            {
                _shared = null;
            }
        }

        private static void Run(nint state)
        {
            var handle = GCHandle.FromIntPtr(state);
            var call = (Action)handle.Target!;
            handle.Free();
            call();
        }

        public static LoomContext Of(void* context) => (LoomContext)GCHandle.FromIntPtr((nint)context).Target!;
    }
}
