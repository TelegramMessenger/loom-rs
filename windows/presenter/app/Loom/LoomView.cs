using System;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;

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

    public readonly record struct LoomGlyph(string Text, string Family, double Size);

    public abstract unsafe partial class LoomView
    {
        private readonly LoomArena _arena = new();
        private readonly LoomArena _glyphs = new();

        private LoomPresenter _presenter;
        private GCHandle _handle;
        private nint _view;

        public static Func<string, long?, string> Localize { get; set; } = (key, count) => key;

        public static Func<string, LoomGlyph?> Glyph { get; set; } = name => null;

        public bool IsOpen => _view != 0;

        protected LoomArena Arena => _arena;

        protected abstract LoomPage Page { get; }

        protected virtual ILoomContents Contents => null;

        internal LoomPresenter Presenter => _presenter;

        private static double Now => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

        internal void Open(LoomPresenter presenter)
        {
            _presenter = presenter;
            _handle = GCHandle.Alloc(this);

            var context = (void*)GCHandle.ToIntPtr(_handle);
            var app = new LoomApp { Context = context };
            var host = new LoomPresenterApp { Context = context };
            Connect(&app, &host, Contents != null);

            nint view;
            if (LoomNative.loom_presenter_open(presenter.Handle, Page.Handle, &app, &host, &view) != LoomStatus.Ok)
            {
                var error = LoomNative.loom_error().ToString();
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
            OnClosing();
            Release();
            Closed();
            _view = 0;
            LoomNative.loom_presenter_close(_presenter.Handle);
            _handle.Free();
            _arena.Dispose();
            _glyphs.Dispose();
            _presenter = null;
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

        protected virtual void Update(string property)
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

        protected virtual LoomValue OnRows(ulong list, ulong first, ulong count) => default;

        protected void Set(ReadOnlySpan<byte> name, bool value) => Set(name, LoomValue.From(value));

        protected void Set(ReadOnlySpan<byte> name, long value) => Set(name, LoomValue.From(value));

        protected void Set(ReadOnlySpan<byte> name, double value) => Set(name, LoomValue.From(value));

        protected void Set(ReadOnlySpan<byte> name, string value) => Set(name, LoomValue.From(_arena.String(value)));

        protected void Set(ReadOnlySpan<byte> name, LoomValue value)
        {
            if (_view != 0)
            {
                fixed (byte* data = name)
                {
                    LoomNative.loom_view_set(_view, Now, new LoomString { Data = data, Size = (nuint)name.Length }, &value);
                }

                LoomNative.loom_presenter_refresh(_presenter.Handle);
            }

            _arena.Reset();
        }

        protected void Set(ReadOnlySpan<byte> name, ulong list, ref ulong size, int count, bool isReplaced)
        {
            size = (ulong)count;
            Set(name, LoomValue.Long(list, size));

            if (isReplaced && count > 0)
            {
                Edit(list, new LoomRowChange { First = 0, Removed = size, Added = size });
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

                LoomNative.loom_presenter_refresh(_presenter.Handle);
            }

            _arena.Reset();
        }

        protected void Watch(LoomString* names, int count) => LoomNative.loom_view_watch(_view, names, (nuint)count);

        private void Edit(ulong list, LoomRowChange change)
        {
            if (_view != 0)
            {
                LoomNative.loom_view_rows_changed(_view, Now, list, &change, 1);
                LoomNative.loom_presenter_refresh(_presenter.Handle);
            }
        }

        protected void RowChanged(ulong list, int index) => Edit(list, new LoomRowChange { First = (ulong)index, Removed = 1, Added = 1 });

        protected bool RowHeld(ulong list, int index) => RowsHeld(list, index, out var first, out _) && first == index;

        protected bool RowsHeld(ulong list, int from, out int first, out int count)
        {
            ulong at = 0, many = 0;
            var held = _view != 0 && from >= 0 && LoomNative.loom_view_rows_held(_view, list, (ulong)from, &at, &many) != 0;
            first = (int)at;
            count = (int)many;
            return held;
        }

        protected void RowsChanged(ulong list, NotifyCollectionChangedEventArgs args, ref ulong size, int count)
        {
            var changes = stackalloc LoomRowChange[2];
            var length = 1;

            switch (args.Action)
            {
                case NotifyCollectionChangedAction.Add:
                    changes[0] = new LoomRowChange { First = (ulong)args.NewStartingIndex, Added = (ulong)args.NewItems.Count };
                    break;
                case NotifyCollectionChangedAction.Remove:
                    changes[0] = new LoomRowChange { First = (ulong)args.OldStartingIndex, Removed = (ulong)args.OldItems.Count };
                    break;
                case NotifyCollectionChangedAction.Replace:
                    changes[0] = new LoomRowChange { First = (ulong)args.NewStartingIndex, Removed = (ulong)args.OldItems.Count, Added = (ulong)args.NewItems.Count };
                    break;
                case NotifyCollectionChangedAction.Move:
                    changes[0] = new LoomRowChange { First = (ulong)args.OldStartingIndex, Removed = (ulong)args.OldItems.Count };
                    changes[1] = new LoomRowChange { First = (ulong)args.NewStartingIndex, Added = (ulong)args.NewItems.Count };
                    length = 2;
                    break;
                default:
                    changes[0] = new LoomRowChange { First = 0, Removed = size, Added = (ulong)count };
                    break;
            }

            size = (ulong)count;

            if (_view != 0)
            {
                LoomNative.loom_view_rows_changed(_view, Now, list, changes, (nuint)length);
                LoomNative.loom_presenter_refresh(_presenter.Handle);
            }
        }

        public void SizeChanged(ulong item)
        {
            if (_view != 0)
            {
                LoomNative.loom_view_size_changed(_view, item);
                LoomNative.loom_presenter_refresh(_presenter.Handle);
            }
        }

        public void Changed(ulong item, string text, bool done)
        {
            if (_view != 0)
            {
                var value = LoomValue.From(_arena.String(text));
                LoomNative.loom_view_changed(_view, Now, item, &value, done ? (byte)1 : (byte)0);
                LoomNative.loom_presenter_refresh(_presenter.Handle);
            }

            _arena.Reset();
        }

        private void Hear(LoomEvent* e)
        {
            if (!Handle(in *e))
            {
                OnEvent(in *e);
            }
        }

        private void AnswerRows(ulong list, ulong first, ulong count, LoomAnswer* answer)
        {
            var mark = _arena.Mark();
            var value = OnRows(list, first, count);
            LoomNative.loom_answer(answer, &value);
            _arena.Rewind(mark);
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

        private static LoomView Of(void* context) => (LoomView)GCHandle.FromIntPtr((nint)context).Target;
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

        private void OnPropertyChanged(object sender, PropertyChangedEventArgs e) => Update(e.PropertyName);
    }
}
