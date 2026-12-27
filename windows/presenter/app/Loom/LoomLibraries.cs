#nullable enable

using System;
using System.Collections.Generic;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace Loom
{
    public delegate LoomArgument LoomPureBody(LoomArguments arguments);

    public delegate void LoomCallBody(LoomArguments arguments, LoomCall call);

    public delegate Action? LoomSourceBody(LoomArguments arguments, LoomCall call, Action<LoomArgument> push);

    public readonly unsafe struct LoomArguments
    {
        private readonly LoomValue* _values;
        private readonly LoomView? _view;

        internal LoomArguments(LoomValue* values, nuint count, LoomArena arena, LoomView? view = null)
        {
            _values = values;
            _view = view;
            Count = (int)count;
            Arena = arena;
        }

        public int Count { get; }

        public LoomArena Arena { get; }

        public LoomValue this[int index] => (uint)index < (uint)Count ? _values[index] : default;

        public T Whole<T>(int index, Func<LoomValue, T> read) => _view == null ? read(this[index]) : _view.Whole(this[index], read);
    }

    public sealed class LoomLibraries
    {
        public static LoomLibraries Shared { get; } = new();

        private readonly object _lock = new();
        private readonly Dictionary<string, LoomImplementation> _functions = new(StringComparer.Ordinal);
        private readonly HashSet<string> _late = new(StringComparer.Ordinal);
        private LoomImplementation[]? _all;

        public void Implement(string name, LoomPureBody body, LoomArgument empty = default) => Change(name, x => (x.Pure, x.Empty) = (body, empty));

        public void ImplementAction(string name, LoomCallBody body) => Change(name, x => x.Action = body);

        public void ImplementAsync(string name, LoomCallBody body) => Change(name, x => x.Async = body);

        public void ImplementSource(string name, LoomSourceBody body) => Change(name, x => x.Source = body);

        internal LoomImplementation[] Seal()
        {
            lock (_lock)
            {
                if (_all == null)
                {
                    _all = new LoomImplementation[_functions.Count];
                    _functions.Values.CopyTo(_all, 0);
                }

                return _all;
            }
        }

        internal string Explain(string error)
        {
            lock (_lock)
            {
                foreach (var name in _late)
                {
                    if (error.Contains(name, StringComparison.Ordinal))
                    {
                        return $"{error} ({name} was implemented only after the first page had opened)";
                    }
                }
            }

            return error;
        }

        private void Change(string name, Action<LoomImplementation> change)
        {
            if (string.IsNullOrEmpty(name))
            {
                throw new ArgumentException("A function needs its full name, such as chats.title.", nameof(name));
            }

            lock (_lock)
            {
                if (_all != null)
                {
                    _late.Add(name);
                    throw new InvalidOperationException($"{name} comes too late: a page has already opened with these functions. Implement all of them before the first page opens.");
                }

                if (!_functions.TryGetValue(name, out var found))
                {
                    _functions[name] = found = new LoomImplementation(name);
                }

                var copy = found.Copy();
                change(copy);
                _functions[name] = copy;
            }
        }
    }

    internal sealed class LoomImplementation
    {
        public LoomImplementation(string name)
        {
            Name = Encoding.UTF8.GetBytes(name);
        }

        public byte[] Name { get; }

        public LoomPureBody? Pure { get; set; }

        public LoomArgument Empty { get; set; }

        public LoomCallBody? Action { get; set; }

        public LoomCallBody? Async { get; set; }

        public LoomSourceBody? Source { get; set; }

        public LoomImplementation Copy() => (LoomImplementation)MemberwiseClone();
    }

    public sealed class LoomCall
    {
        private readonly object _lock = new();
        private readonly int _opened;
        private readonly uint _function;
        private List<Action>? _cancels;
        private bool _completed;
        private bool _cancelled;

        internal LoomCall(LoomView view, ulong id, int opened, uint function)
        {
            View = view;
            Id = id;
            _opened = opened;
            _function = function;
            _completed = id == 0;
        }

        public ulong Id { get; }

        public LoomView View { get; }

        public bool IsCancelled
        {
            get
            {
                lock (_lock)
                {
                    return _cancelled;
                }
            }
        }

        public void Reply(LoomArgument value = default) => Complete(value, false);

        public void Fail(LoomArgument error) => Complete(error, true);

        public async void Answer<T>(Func<CancellationToken, Task<T>> run, Func<T, LoomArgument> write)
        {
            try
            {
                Reply(write(await run(Token())));
            }
            catch (Exception error)
            {
                Complete(error.Message, true, new LoomFailure(_function, error.Message, error));
            }
        }

        public async void Answer(Func<CancellationToken, Task> run)
        {
            try
            {
                await run(Token());
                Reply();
            }
            catch (Exception error)
            {
                Complete(error.Message, true, new LoomFailure(_function, error.Message, error));
            }
        }

        public void OnCancel(Action handler)
        {
            lock (_lock)
            {
                if (!_cancelled)
                {
                    if (!_completed)
                    {
                        (_cancels ??= new List<Action>()).Add(handler);
                    }

                    return;
                }
            }

            handler();
        }

        public void Send(string name, params LoomArgument[]? values) => View.Post(this, _opened, name, values);

        internal void Cancel()
        {
            List<Action>? handlers;
            lock (_lock)
            {
                if (_completed)
                {
                    return;
                }

                _completed = true;
                _cancelled = true;
                handlers = _cancels;
                _cancels = null;
            }

            if (handlers != null)
            {
                foreach (var handler in handlers)
                {
                    handler();
                }
            }
        }

        private CancellationToken Token()
        {
            var source = new CancellationTokenSource();
            OnCancel(source.Cancel);
            return source.Token;
        }

        private void Complete(LoomArgument value, bool failed, LoomFailure? failure = null)
        {
            lock (_lock)
            {
                if (_completed)
                {
                    return;
                }

                _completed = true;
                _cancels = null;
            }

            View.Post(this, _opened, value, failed, failure);
        }
    }

    internal sealed record LoomFailure(uint Function, string Text, Exception Error);

    internal sealed class LoomSubscription
    {
        private readonly LoomView _view;
        private readonly int _opened;
        private int _live = 1;

        public LoomSubscription(LoomView view, ulong id, int opened)
        {
            _view = view;
            Id = id;
            _opened = opened;
            Push = Pushed;
        }

        public ulong Id { get; }

        public Action<LoomArgument> Push { get; }

        public Action? Cancel { get; set; }

        public bool IsLive => Volatile.Read(ref _live) != 0;

        public void End()
        {
            if (Interlocked.Exchange(ref _live, 0) != 0)
            {
                Cancel?.Invoke();
            }
        }

        private void Pushed(LoomArgument value)
        {
            if (IsLive)
            {
                _view.Push(this, _opened, value);
            }
        }
    }
}
