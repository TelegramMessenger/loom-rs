using System;
using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Microsoft.UI.Xaml.Controls;

namespace Loom
{
    public unsafe delegate void LoomEventHandler(LoomPresenter sender, LoomEvent* e);

    public unsafe interface ILoomContents
    {
        object Make(LoomPresenter presenter, LoomItem* item);

        void Change(LoomPresenter presenter, LoomItem* item);

        void Drop(LoomPresenter presenter, ulong item);

        bool Measure(LoomMeasure* what, out LoomPoint size);
    }

    public sealed unsafe class LoomPresenter : IDisposable
    {
        private readonly nint _presenter;

        private GCHandle _handle;
        private nint _view;

        public LoomPresenter()
        {
            nint presenter, element;
            if (LoomNative.loom_presenter_create(&presenter, &element) != LoomStatus.Ok)
            {
                throw new InvalidOperationException("The presenter could not be made.");
            }

            _presenter = presenter;
            Element = WinRT.MarshalInspectable<Panel>.FromAbi(element);
            Marshal.Release(element);
        }

        public Panel Element { get; }

        public ILoomContents Contents { get; set; }

        public event LoomEventHandler Received;

        public static double Now => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

        public void Open(LoomPage page)
        {
            Close();
            _handle = GCHandle.Alloc(this);

            var app = new LoomApp { Context = (void*)GCHandle.ToIntPtr(_handle) };
            var host = new LoomPresenterApp { Context = app.Context, Event = &OnEvent };
            if (Contents != null)
            {
                app.Measure = &OnMeasure;
                host.Make = &OnMake;
                host.Change = &OnChange;
                host.Drop = &OnDrop;
            }

            nint view;
            if (LoomNative.loom_presenter_open(_presenter, page.Handle, &app, &host, &view) != LoomStatus.Ok)
            {
                var error = LoomNative.loom_error().ToString();
                _handle.Free();
                throw new InvalidOperationException(error);
            }

            _view = view;
        }

        public void Close()
        {
            if (_view != 0)
            {
                _view = 0;
                LoomNative.loom_presenter_close(_presenter);
                _handle.Free();
            }
        }

        public void Dispose()
        {
            Close();
        }

        public void Set(ReadOnlySpan<byte> name, LoomValue value)
        {
            if (_view != 0)
            {
                fixed (byte* data = name)
                {
                    LoomNative.loom_view_set(_view, Now, new LoomString { Data = data, Size = (nuint)name.Length }, &value);
                }

                LoomNative.loom_presenter_refresh(_presenter);
            }
        }

        public void Changed(ulong item, string text, bool done)
        {
            var bytes = System.Text.Encoding.UTF8.GetBytes(text);
            fixed (byte* data = bytes)
            {
                var value = LoomValue.From(new LoomString { Data = data, Size = (nuint)bytes.Length });
                LoomNative.loom_view_changed(_view, Now, item, &value, done);
            }

            LoomNative.loom_presenter_refresh(_presenter);
        }

        public void Theme(bool dark, ReadOnlySpan<(string Name, uint Color)> colors)
        {
            var names = new byte[colors.Length][];
            for (int i = 0; i < colors.Length; i++)
            {
                names[i] = GC.AllocateArray<byte>(System.Text.Encoding.UTF8.GetByteCount(colors[i].Name), pinned: true);
                System.Text.Encoding.UTF8.GetBytes(colors[i].Name, names[i]);
            }

            var named = stackalloc LoomNamedColor[colors.Length];
            for (int i = 0; i < colors.Length; i++)
            {
                named[i] = new LoomNamedColor
                {
                    Name = new LoomString { Data = (byte*)Unsafe.AsPointer(ref MemoryMarshal.GetArrayDataReference(names[i])), Size = (nuint)names[i].Length },
                    Color = colors[i].Color
                };
            }

            var theme = new LoomTheme { Colors = named, ColorCount = (nuint)colors.Length, Dark = dark ? (byte)1 : (byte)0 };
            LoomNative.loom_presenter_theme(_presenter, &theme);
            GC.KeepAlive(names);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void OnEvent(void* context, LoomEvent* e)
        {
            var presenter = Of(context);
            presenter.Received?.Invoke(presenter, e);
        }

        private static LoomPresenter Of(void* context) => (LoomPresenter)GCHandle.FromIntPtr((nint)context).Target;

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static nint OnMake(void* context, LoomItem* item)
        {
            var presenter = Of(context);
            var made = presenter.Contents.Make(presenter, item);
            return made == null ? 0 : WinRT.MarshalInspectable<object>.FromManaged(made);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void OnChange(void* context, LoomItem* item)
        {
            var presenter = Of(context);
            presenter.Contents.Change(presenter, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void OnDrop(void* context, ulong item)
        {
            var presenter = Of(context);
            presenter.Contents.Drop(presenter, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte OnMeasure(void* context, LoomMeasure* what, LoomPoint* size)
        {
            return Of(context).Contents.Measure(what, out *size) ? (byte)1 : (byte)0;
        }
    }
}
