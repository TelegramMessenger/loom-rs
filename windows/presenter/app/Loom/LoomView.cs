using System;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Loom
{
    public unsafe interface ILoomContents
    {
        object Make(LoomView view, LoomItem* item);

        void Change(LoomView view, LoomItem* item);

        void Drop(LoomView view, ulong item);

        bool Measure(LoomMeasure* what, out LoomPoint size);
    }

    public abstract unsafe partial class LoomView
    {
        private readonly LoomArena _arena = new();

        private LoomPresenter _presenter;
        private GCHandle _handle;
        private nint _view;

        public static Func<string, long?, string> Localize { get; set; } = (key, count) => key;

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
            var app = new LoomApp { Context = context, ReadRows = &ReadRows, String = &String };
            var host = new LoomPresenterApp { Context = context, Event = &Event };

            if (Contents != null)
            {
                app.Measure = &Measure;
                host.Make = &Make;
                host.Change = &Change;
                host.Drop = &Drop;
            }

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
            _presenter = null;
        }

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

        public void Changed(ulong item, string text, bool done)
        {
            if (_view != 0)
            {
                var value = LoomValue.From(_arena.String(text));
                LoomNative.loom_view_changed(_view, Now, item, &value, done);
                LoomNative.loom_presenter_refresh(_presenter.Handle);
            }

            _arena.Reset();
        }

        private static LoomView Of(void* context) => (LoomView)GCHandle.FromIntPtr((nint)context).Target;

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Event(void* context, LoomEvent* e)
        {
            var view = Of(context);
            if (!view.Handle(in *e))
            {
                view.OnEvent(in *e);
            }
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void ReadRows(void* context, ulong list, ulong first, ulong count, LoomAnswer* answer)
        {
            var view = Of(context);
            var mark = view._arena.Mark();
            var value = view.OnRows(list, first, count);
            LoomNative.loom_answer(answer, &value);
            view._arena.Rewind(mark);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void String(void* context, LoomString key, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var view = Of(context);
            var text = Localize(key.ToString(), count == 1 && arguments[0].Kind == LoomValueKind.Int ? arguments[0].Integer : null);
            if (text != null)
            {
                var mark = view._arena.Mark();
                var value = LoomValue.From(view._arena.String(text));
                LoomNative.loom_answer(answer, &value);
                view._arena.Rewind(mark);
            }
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static nint Make(void* context, LoomItem* item)
        {
            var view = Of(context);
            var made = view.Contents.Make(view, item);
            return made == null ? 0 : WinRT.MarshalInspectable<object>.FromManaged(made);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Change(void* context, LoomItem* item)
        {
            var view = Of(context);
            view.Contents.Change(view, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Drop(void* context, ulong item)
        {
            var view = Of(context);
            view.Contents.Drop(view, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte Measure(void* context, LoomMeasure* what, LoomPoint* size) => Of(context).Contents.Measure(what, out *size) ? (byte)1 : (byte)0;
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
