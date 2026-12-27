#nullable enable

using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using Microsoft.UI.Dispatching;

namespace Loom
{
    public unsafe interface ILoomContents
    {
        nint Make(LoomView view, LoomItem* item);

        bool Change(LoomView view, LoomItem* item);

        void Drop(LoomView view, ulong item);

        void Playable(LoomView view, ulong item, bool playable);

        bool Measure(LoomMeasure* what, out LoomPoint size);
    }

    public readonly record struct LoomGlyph(string Text, string? Family, double Size);

    public abstract unsafe partial class LoomView
    {
        private const int MostFailures = 256;

        private readonly LoomArena _arena = new();
        private readonly LoomArena _glyphs = new();
        private readonly Dictionary<ulong, LoomCall> _calls = new();
        private readonly Dictionary<ulong, LoomSubscription> _subscriptions = new();
        private readonly List<LoomFailure> _failures = new();

        private LoomPresenter? _presenter;
        private GCHandle _handle;
        private nint _view;
        private int _opened;
        private int _thread;
        private ulong _asked;
        private DispatcherQueue? _dispatcher;
        private LoomImplementation[] _functions = [];
        private LoomSubscription? _subscribing;
        private LoomAnswer* _first;

        public static Func<string, long?, string?> Localize { get; set; } = (key, count) => key;

        public static Func<string, LoomGlyph?> Glyph { get; set; } = name => null;

        public static CultureInfo? Culture { get; set; }

        public static TimeZoneInfo? TimeZone { get; set; }

        public static LoomFormatter? Formatter { get; set; } = new LoomFormatter();

        public bool IsOpen => _view != 0;

        public LoomLibraries? Libraries { get; set; } = LoomLibraries.Shared;

        protected LoomArena Arena => _arena;

        protected abstract LoomPage Page { get; }

        protected virtual ILoomContents? Contents => null;

        internal LoomPresenter? Presenter => _presenter;

        private static double Now => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

        internal void Open(LoomPresenter presenter)
        {
            _presenter = presenter;
            _handle = GCHandle.Alloc(this);

            _opened++;
            _thread = Environment.CurrentManagedThreadId;
            _dispatcher = DispatcherQueue.GetForCurrentThread();
            _functions = Libraries?.All ?? [];

            var context = (void*)GCHandle.ToIntPtr(_handle);
            var mark = _arena.Mark();
            var names = (LoomString*)_arena.Alloc((nuint)(_functions.Length * sizeof(LoomString)));
            for (int i = 0; i < _functions.Length; i++)
            {
                names[i] = _arena.String(_functions[i].Name);
            }

            var app = new LoomApp { Context = context, Functions = names, FunctionCount = (nuint)_functions.Length };
            var host = new LoomPresenterApp { Context = context };
            Connect(&app, &host, Contents != null);

            nint view;
            var status = LoomNative.loom_presenter_open(presenter.Handle, Page.Handle, &app, &host, &view);
            _arena.Rewind(mark);
            if (status != LoomStatus.Ok)
            {
                var error = LoomNative.loom_error().ToString();
                End();
                _handle.Free();
                throw new InvalidOperationException(error);
            }

            _view = view;
            Opened();
            Watch();
            Listen();
            OnOpened();
            Update();
        }

        internal void Close()
        {
            try
            {
                OnClosing();
            }
            finally
            {
                Release();
                Closed();
                _view = 0;
                LoomNative.loom_presenter_close(_presenter!.Handle);
                try
                {
                    End();
                }
                finally
                {
                    _handle.Free();
                    _arena.Dispose();
                    _glyphs.Dispose();
                    _presenter = null;
                }
            }
        }

        static partial void Connect(LoomApp* app, LoomPresenterApp* host, bool hasContents);

        partial void Opened();

        partial void Closed();

        internal virtual void Listen()
        {
        }

        protected virtual void Release()
        {
        }

        protected virtual void Watch()
        {
        }

        protected virtual void Update()
        {
        }

        protected virtual void Update(string? property)
        {
        }

        protected virtual bool Handle(in LoomEvent e) => false;

        protected virtual void OnOpened()
        {
        }

        protected virtual void OnClosing()
        {
        }

        protected virtual void OnEvent(in LoomEvent e)
        {
        }

        protected virtual void OnUpdateFailed(LoomStatus status, string error) => Debug.WriteLine(error);

        protected virtual LoomValue OnRows(ulong list, ulong first, ulong count) => default;

        protected virtual LoomRowPlace OnRowWithKey(ulong list, in LoomValue key, out ulong row)
        {
            row = 0;
            return LoomRowPlace.Unknown;
        }

        protected virtual long RowCount(ulong list) => -1;

        protected internal T Whole<T>(LoomValue value, Func<LoomValue, T> read)
        {
            if (!HasLongList(value))
            {
                return read(value);
            }

            var mark = _arena.Mark();
            try
            {
                return read(Filled(value));
            }
            finally
            {
                _arena.Rewind(mark);
            }
        }

        protected void Set(ReadOnlySpan<byte> name, bool value) => Set(name, LoomValue.From(value));

        protected void Set(ReadOnlySpan<byte> name, long value) => Set(name, LoomValue.From(value));

        protected void Set(ReadOnlySpan<byte> name, double value) => Set(name, LoomValue.From(value));

        protected void Set(ReadOnlySpan<byte> name, string? value) => Set(name, LoomValue.From(_arena.String(value)));

        protected void Set(ReadOnlySpan<byte> name, LoomValue value)
        {
            if (_view != 0)
            {
                fixed (byte* data = name)
                {
                    LoomNative.loom_view_set(_view, Now, new LoomString { Data = data, Size = (nuint)name.Length }, &value);
                }

                LoomNative.loom_presenter_refresh(_presenter!.Handle);
            }

            _arena.Reset();
        }

        protected bool Bounds(ReadOnlySpan<byte> id, out LoomRect bounds)
        {
            bounds = default;
            if (_view == 0)
            {
                return false;
            }

            ulong item;
            fixed (byte* data = id)
            {
                item = LoomNative.loom_view_find(_view, new LoomString { Data = data, Size = (nuint)id.Length });
            }

            var corners = stackalloc LoomPoint[4];
            if (item == 0 || LoomNative.loom_view_corners(_view, Now, item, corners) == 0)
            {
                return false;
            }

            double left = corners[0].X, top = corners[0].Y, right = left, bottom = top;
            for (var i = 1; i < 4; i++)
            {
                left = Math.Min(left, corners[i].X);
                top = Math.Min(top, corners[i].Y);
                right = Math.Max(right, corners[i].X);
                bottom = Math.Max(bottom, corners[i].Y);
            }

            bounds = new LoomRect { X = left, Y = top, Width = right - left, Height = bottom - top };
            return true;
        }

        protected void Set(ReadOnlySpan<byte> name, ref LoomRows rows, int count, bool isReplaced)
        {
            rows.Asked(_asked);
            var isChanged = isReplaced || !rows.IsDrawn;
            var size = rows.Size;
            rows.Size = (ulong)count;

            if (size == 0)
            {
                rows.Renew();
            }
            else if (isReplaced)
            {
                Edit(ref rows, new LoomRowChange { First = 0, Removed = size, Added = rows.Size });
            }

            Set(name, LoomValue.Long(rows.List, rows.Size));
            rows.Given();
            if (isChanged)
            {
                SetApart(ref rows);
            }
        }

        protected void Send(ReadOnlySpan<byte> name, LoomValue* values, int count)
        {
            if (_view != 0)
            {
                fixed (byte* data = name)
                {
                    LoomNative.loom_view_send(_view, Now, new LoomString { Data = data, Size = (nuint)name.Length }, values, (nuint)count);
                }

                LoomNative.loom_presenter_refresh(_presenter!.Handle);
            }

            _arena.Reset();
        }

        protected void Watch(LoomString* names, int count) => LoomNative.loom_view_watch(_view, names, (nuint)count);

        private void Edit(ref LoomRows rows, LoomRowChange change) => Edit(ref rows, &change, 1);

        private void Edit(ref LoomRows rows, LoomRowChange* changes, int count)
        {
            if (_view != 0)
            {
                rows.Asked(_asked);
                if (LoomNative.loom_view_rows_changed(_view, Now, rows.List, changes, (nuint)count) == LoomStatus.Ok)
                {
                    rows.Edited();
                    SetApart(ref rows);
                }

                LoomNative.loom_presenter_refresh(_presenter!.Handle);
            }
        }

        private void SetApart(ref LoomRows rows)
        {
            var none = default(LoomRowChange);
            if (_view != 0 && rows.IsDrawn && LoomNative.loom_view_rows_changed(_view, Now, rows.List, &none, 1) == LoomStatus.Ok)
            {
                rows.Edited();
            }
        }

        protected void RowChanged(ref LoomRows rows, int index) => Edit(ref rows, new LoomRowChange { First = (ulong)index, Removed = 1, Added = 1 });

        protected bool RowHeld(ulong list, int index) => RowsHeld(list, index, out var first, out _) && first == index;

        protected bool RowsHeld(ulong list, int from, out int first, out int count)
        {
            ulong at = 0, many = 0;
            var held = _view != 0 && from >= 0 && LoomNative.loom_view_rows_held(_view, list, (ulong)from, &at, &many) != 0;
            first = (int)at;
            count = (int)many;
            return held;
        }

        protected void RowsChanged(ref LoomRows rows, NotifyCollectionChangedEventArgs args, int count)
        {
            var changes = stackalloc LoomRowChange[2];
            var length = 1;

            switch (args.Action)
            {
                case NotifyCollectionChangedAction.Add:
                    changes[0] = new LoomRowChange { First = (ulong)args.NewStartingIndex, Added = (ulong)args.NewItems!.Count };
                    break;
                case NotifyCollectionChangedAction.Remove:
                    changes[0] = new LoomRowChange { First = (ulong)args.OldStartingIndex, Removed = (ulong)args.OldItems!.Count };
                    break;
                case NotifyCollectionChangedAction.Replace:
                    changes[0] = new LoomRowChange { First = (ulong)args.NewStartingIndex, Removed = (ulong)args.OldItems!.Count, Added = (ulong)args.NewItems!.Count };
                    break;
                case NotifyCollectionChangedAction.Move:
                    changes[0] = new LoomRowChange { First = (ulong)args.OldStartingIndex, Removed = (ulong)args.OldItems!.Count };
                    changes[1] = new LoomRowChange { First = (ulong)args.NewStartingIndex, Added = (ulong)args.NewItems!.Count };
                    length = 2;
                    break;
                default:
                    changes[0] = new LoomRowChange { First = 0, Removed = rows.Size, Added = (ulong)count };
                    break;
            }

            rows.Size = (ulong)count;
            Edit(ref rows, changes, length);
        }

        public void SizeChanged(ulong item)
        {
            if (_view != 0)
            {
                LoomNative.loom_view_size_changed(_view, item);
                LoomNative.loom_presenter_refresh(_presenter!.Handle);
            }
        }

        public void Changed(ulong item, string text, bool done)
        {
            if (_view != 0)
            {
                var value = LoomValue.From(_arena.String(text));
                LoomNative.loom_view_changed(_view, Now, item, &value, done ? (byte)1 : (byte)0);
                LoomNative.loom_presenter_refresh(_presenter!.Handle);
            }

            _arena.Reset();
        }

        public void LocaleChanged()
        {
            if (_view != 0)
            {
                LoomNative.loom_view_locale(_view);
                LoomNative.loom_presenter_refresh(_presenter!.Handle);
            }
        }

        private void Hear(LoomEvent* e)
        {
            if (e->Kind == LoomEventKind.Cancel && _calls.TryGetValue(e->Call, out var cancelled))
            {
                _calls.Remove(e->Call);
                var opened = _opened;
                cancelled.Cancel();
                if (!IsOpen || opened != _opened)
                {
                    return;
                }
            }
            else if (e->Kind == LoomEventKind.Call && Run(e))
            {
                return;
            }

            var failure = e->Kind == LoomEventKind.Failed && e->ArgumentCount > 0 ? Unheard(e->Function, e->Arguments[0].ToText()) : null;
            if (!Handle(in *e))
            {
                OnEvent(in *e);
            }

            if (failure != null)
            {
                ExceptionDispatchInfo.Throw(failure.Error);
            }
        }

        private LoomFailure? Unheard(uint function, string? text)
        {
            var at = _failures.FindIndex(x => x.Function == function && x.Text == text);
            if (at < 0)
            {
                return null;
            }

            var failure = _failures[at];
            _failures.RemoveRange(0, at + 1);
            return failure;
        }

        private bool Run(LoomEvent* e)
        {
            var function = e->Function < (uint)_functions.Length ? _functions[e->Function] : null;
            if (function == null)
            {
                return false;
            }

            var call = new LoomCall(this, e->Call, _opened, e->Function);
            if (e->Call == 0)
            {
                if (function.Action == null)
                {
                    return false;
                }

                var start = _arena.Mark();
                try
                {
                    function.Action(new LoomArguments(e->Arguments, e->ArgumentCount, _arena, this), call);
                }
                finally
                {
                    _arena.Rewind(start);
                }

                return true;
            }

            _calls[e->Call] = call;
            if (function.Async == null)
            {
                call.Fail("unimplemented");
                return true;
            }

            var mark = _arena.Mark();
            try
            {
                function.Async(new LoomArguments(e->Arguments, e->ArgumentCount, _arena, this), call);
            }
            catch (Exception error)
            {
                call.Fail(error.Message);
            }

            _arena.Rewind(mark);
            return true;
        }

        private void AnswerCall(uint function, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var called = function < (uint)_functions.Length ? _functions[function] : null;
            if (called?.Pure == null)
            {
                return;
            }

            var mark = _arena.Mark();
            var found = called.Empty;
            try
            {
                found = called.Pure(new LoomArguments(arguments, count, _arena, this));
            }
            finally
            {
                var value = found.Write(_arena);
                LoomNative.loom_answer(answer, &value);
                _arena.Rewind(mark);
            }
        }

        private void Subscribe(ulong subscription, uint function, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var body = function < (uint)_functions.Length ? _functions[function].Source : null;
            if (body == null)
            {
                return;
            }

            var source = new LoomSubscription(this, subscription, _opened);
            _subscriptions[subscription] = source;

            var outer = _subscribing;
            var first = _first;
            _subscribing = source;
            _first = answer;
            Action? cancel = null;
            var isFollowed = false;
            try
            {
                cancel = body(new LoomArguments(arguments, count, _arena, this), new LoomCall(this, 0, _opened, function), source.Push);
                isFollowed = true;
            }
            finally
            {
                _subscribing = outer;
                _first = first;

                if (!isFollowed)
                {
                    _subscriptions.Remove(subscription);
                    source.End();
                }
            }

            if (source.IsLive)
            {
                source.Cancel = cancel;
            }
            else
            {
                cancel?.Invoke();
            }
        }

        private void Unsubscribe(ulong subscription)
        {
            if (_subscriptions.TryGetValue(subscription, out var source))
            {
                _subscriptions.Remove(subscription);
                source.End();
            }
        }

        internal void Push(LoomSubscription source, int opened, LoomArgument value)
        {
            if (Environment.CurrentManagedThreadId == _thread)
            {
                Deliver(source, opened, value);
            }
            else
            {
                _dispatcher?.TryEnqueue(() => Deliver(source, opened, value));
            }
        }

        internal void Post(LoomCall call, int opened, LoomArgument value, bool failed, LoomFailure? failure) => _dispatcher?.TryEnqueue(() => Answer(call, opened, value, failed, failure));

        internal void Post(LoomCall call, int opened, string name, LoomArgument[]? values) => _dispatcher?.TryEnqueue(() => Send(call, opened, name, values));

        private void Deliver(LoomSubscription source, int opened, LoomArgument value)
        {
            if (!source.IsLive || opened != _opened)
            {
                return;
            }

            var mark = _arena.Mark();
            var written = value.Write(_arena);
            if (_subscribing == source)
            {
                LoomNative.loom_answer(_first, &written);
            }
            else if (_view != 0)
            {
                if (LoomNative.loom_view_deliver(_view, Now, source.Id, &written) == LoomStatus.BadCall)
                {
                    _dispatcher?.TryEnqueue(() => Deliver(source, opened, value));
                }
                else
                {
                    LoomNative.loom_presenter_refresh(_presenter!.Handle);
                }
            }

            _arena.Rewind(mark);
        }

        private void Answer(LoomCall call, int opened, LoomArgument value, bool failed, LoomFailure? failure)
        {
            if (_view == 0 || opened != _opened || !_calls.TryGetValue(call.Id, out var pending) || pending != call)
            {
                return;
            }

            _calls.Remove(call.Id);
            if (failure != null)
            {
                _failures.RemoveRange(0, Math.Max(_failures.Count - MostFailures + 1, 0));
                _failures.Add(failure);
            }

            var mark = _arena.Mark();
            var written = value.Write(_arena);
            LoomNative.loom_view_answer(_view, Now, call.Id, &written, failed ? (byte)1 : (byte)0);
            LoomNative.loom_presenter_refresh(_presenter!.Handle);
            _arena.Rewind(mark);
        }

        private void Send(LoomCall call, int opened, string name, LoomArgument[]? values)
        {
            if (_view == 0 || opened != _opened || call.IsCancelled)
            {
                return;
            }

            values ??= [];
            var mark = _arena.Mark();
            var written = _arena.Values(values.Length);
            for (int i = 0; i < values.Length; i++)
            {
                written[i] = values[i].Write(_arena);
            }

            LoomNative.loom_view_send(_view, Now, _arena.String(name), written, (nuint)values.Length);
            LoomNative.loom_presenter_refresh(_presenter!.Handle);
            _arena.Rewind(mark);
        }

        private void End()
        {
            _subscribing = null;
            _first = null;
            _functions = [];
            _failures.Clear();

            if (_subscriptions.Count > 0)
            {
                var sources = new LoomSubscription[_subscriptions.Count];
                _subscriptions.Values.CopyTo(sources, 0);
                _subscriptions.Clear();
                foreach (var source in sources)
                {
                    source.End();
                }
            }

            if (_calls.Count > 0)
            {
                var calls = new LoomCall[_calls.Count];
                _calls.Values.CopyTo(calls, 0);
                _calls.Clear();
                CancelFrom(calls, 0);
            }
        }

        private static void CancelFrom(LoomCall[] calls, int next)
        {
            try
            {
                while (next < calls.Length)
                {
                    calls[next++].Cancel();
                }
            }
            finally
            {
                if (next < calls.Length)
                {
                    CancelFrom(calls, next);
                }
            }
        }

        private void AnswerRows(ulong list, ulong first, ulong count, LoomAnswer* answer)
        {
            var mark = _arena.Mark();
            try
            {
                _asked++;
                if (RowCount(list) is >= 0 and var rows)
                {
                    count = Math.Min(count, (ulong)rows - Math.Min(first, (ulong)rows));
                }

                var value = OnRows(list, first, count);
                LoomNative.loom_answer(answer, &value);
            }
            finally
            {
                _arena.Rewind(mark);
            }
        }

        private static bool HasLongList(LoomValue value)
        {
            for (int i = 0; i < value.Count; i++)
            {
                if (HasLongList(value.Kind == LoomValueKind.Record ? value.Record.Data[i].Value : value.Items.Data[i]))
                {
                    return true;
                }
            }

            return value.Kind == LoomValueKind.LongList;
        }

        private LoomValue Filled(LoomValue value)
        {
            switch (value.Kind)
            {
                case LoomValueKind.LongList:
                    var rows = RowCount(value.LongList.Id);
                    return OnRows(value.LongList.Id, 0, rows < 0 ? value.LongList.Size : (ulong)rows);
                case LoomValueKind.Items:
                    var items = _arena.Values(value.Count);
                    for (int i = 0; i < value.Count; i++)
                    {
                        items[i] = Filled(value.Items.Data[i]);
                    }

                    return LoomValue.List(items, value.Count);
                case LoomValueKind.Record:
                    var fields = _arena.Fields(value.Count);
                    for (int i = 0; i < value.Count; i++)
                    {
                        fields[i] = new LoomField(value.Record.Data[i].Name, Filled(value.Record.Data[i].Value));
                    }

                    return LoomValue.Fields(fields, value.Count);
                default:
                    return value;
            }
        }

        private void AnswerString(LoomString key, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var text = Localize(key.ToString(), count == 1 && arguments[0].Kind == LoomValueKind.Int ? arguments[0].Integer : null);
            if (text == null)
            {
                return;
            }

            var mark = _arena.Mark();
            var value = LoomValue.From(_arena.String(text));
            LoomNative.loom_answer(answer, &value);
            _arena.Rewind(mark);
        }

        private void AnswerFormat(uint format, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var formatter = Formatter;
            if (formatter == null)
            {
                return;
            }

            var first = count > 0 ? arguments[0] : default;
            var second = count > 1 ? arguments[1] : default;
            string text;

            switch (format)
            {
                case 0 when Exact(first, out var number):
                    text = formatter.Number(number, DigitsOf(second));
                    break;
                case 1 when Exact(first, out var fraction):
                    text = formatter.Percent(fraction, DigitsOf(second));
                    break;
                case 2 when first.Kind == LoomValueKind.Int && second.Kind == LoomValueKind.String:
                    text = formatter.Currency(first.Integer, second.String.ToString());
                    break;
                case 3 when IsNumber(first):
                    text = formatter.Date(first.ToDouble(), (LoomDateStyle)second.ToInt64());
                    break;
                case 4 when IsNumber(first) && IsNumber(second):
                    text = formatter.RelativeDate(first.ToDouble(), second.ToDouble());
                    break;
                case 5 when IsNumber(first):
                    text = formatter.FileSize(first.ToDouble());
                    break;
                case 6 when IsNumber(first):
                    text = formatter.Duration(first.ToDouble(), (LoomDurationStyle)second.ToInt64());
                    break;
                case 7:
                    var offset = LoomValue.From(formatter.UtcOffset(IsNumber(first) ? first.ToDouble() : null));
                    LoomNative.loom_answer(answer, &offset);
                    return;
                default:
                    return;
            }

            if (text == null)
            {
                return;
            }

            var mark = _arena.Mark();
            var value = LoomValue.From(_arena.String(text));
            LoomNative.loom_answer(answer, &value);
            _arena.Rewind(mark);
        }

        private static bool IsNumber(LoomValue value) => value.Kind is LoomValueKind.Int or LoomValueKind.Number;

        private static int? DigitsOf(LoomValue value) => value.Kind == LoomValueKind.Int ? (int)value.Integer : null;

        private static bool Exact(LoomValue value, out decimal number)
        {
            number = 0;
            if (value.Kind == LoomValueKind.Int)
            {
                number = value.Integer;
                return true;
            }

            if (value.Kind != LoomValueKind.Number || double.IsNaN(value.Number) || Math.Abs(value.Number) >= 7.9e28)
            {
                return false;
            }

            number = (decimal)value.Number;
            return true;
        }

        private bool AnswerGlyph(LoomString name, LoomNativeGlyph* glyph)
        {
            if (Glyph(name.ToString()) is not LoomGlyph found || string.IsNullOrEmpty(found.Text))
            {
                return false;
            }

            _glyphs.Reset();
            glyph->Text = _glyphs.String(found.Text);
            glyph->Family = _glyphs.String(found.Family ?? string.Empty);
            glyph->Size = found.Size;
            return true;
        }

        private static LoomView Of(void* context) => (LoomView)GCHandle.FromIntPtr((nint)context).Target!;
    }

    public abstract class LoomView<T> : LoomView where T : class
    {
        protected LoomView(T viewModel)
        {
            ViewModel = viewModel;
        }

        public T ViewModel { get; }

        internal override void Listen()
        {
            if (ViewModel is INotifyPropertyChanged changes)
            {
                changes.PropertyChanged += OnPropertyChanged;
            }
        }

        protected override void Release()
        {
            if (ViewModel is INotifyPropertyChanged changes)
            {
                changes.PropertyChanged -= OnPropertyChanged;
            }
        }

        private void OnPropertyChanged(object? sender, PropertyChangedEventArgs e) => Update(e.PropertyName);
    }
}
