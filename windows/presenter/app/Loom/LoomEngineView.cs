#nullable enable

using System.Diagnostics;

namespace Loom
{
    internal readonly unsafe partial struct LoomEngineView
    {
        private readonly nint _view;

        public LoomEngineView(nint view) => _view = view;

        public bool IsOpen => _view != 0;

        private static double Now => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

        public LoomStatus Reload(LoomPage page) => LoomNative.loom_view_reload(_view, page.Handle);

        public void LocaleChanged() => LoomNative.loom_view_locale(_view);

        public void Set(LoomString name, LoomValue value) => LoomNative.loom_view_set(_view, Now, name, &value);

        public void Watch(LoomString* names, int count) => LoomNative.loom_view_watch(_view, names, (nuint)count);

        public void Send(LoomString name, LoomValue* values, int count) => LoomNative.loom_view_send(_view, Now, name, values, (nuint)count);

        public void Answer(ulong call, LoomValue value, bool failed) => LoomNative.loom_view_answer(_view, Now, call, &value, failed ? (byte)1 : (byte)0);

        public LoomStatus Deliver(ulong subscription, LoomValue value) => LoomNative.loom_view_deliver(_view, Now, subscription, &value);

        public bool RowsChanged(ulong list, LoomRowChange* changes, int count) => LoomNative.loom_view_rows_changed(_view, Now, list, changes, (nuint)count) == LoomStatus.Ok;

        public bool RowsHeld(ulong list, int from, out int first, out int count)
        {
            ulong at = 0, many = 0;
            var held = LoomNative.loom_view_rows_held(_view, list, (ulong)from, &at, &many) != 0;
            first = (int)at;
            count = (int)many;
            return held;
        }

        public void SizeChanged(ulong item) => LoomNative.loom_view_size_changed(_view, item);

        public void Changed(ulong item, LoomValue value, bool done) => LoomNative.loom_view_changed(_view, Now, item, &value, done ? (byte)1 : (byte)0);

        public ulong Find(LoomString name) => LoomNative.loom_view_find(_view, name);

        public bool Corners(ulong item, LoomPoint* corners) => LoomNative.loom_view_corners(_view, Now, item, corners) != 0;
    }
}
