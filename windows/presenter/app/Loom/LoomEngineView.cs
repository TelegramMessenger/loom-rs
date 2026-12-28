#nullable enable

using System.Diagnostics;

namespace Loom
{
    internal readonly unsafe partial struct LoomEngineView
    {
        private readonly nint _context;
        private readonly ulong _root;
        private readonly ulong _port;

        public LoomEngineView(nint context, ulong root, ulong port)
        {
            _context = context;
            _root = root;
            _port = port;
        }

        public bool IsOpen => _port != 0;

        public ulong Root => _root;

        public ulong Port => _port;

        private static double Now => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

        private bool HasFailed => LoomNative.loom_port_rows_changed(_context, _port, Now, ulong.MaxValue, null, 0) is LoomStatus.Failed or LoomStatus.Gone;

        public LoomStatus Reload(nint from, nint to)
        {
            if (HasFailed)
            {
                return LoomStatus.Failed;
            }

            var swap = new LoomPageSwap { From = from, To = to };
            return LoomNative.loom_root_reload(_context, _root, &swap, 1);
        }

        public void Set(LoomString name, LoomValue value) => LoomNative.loom_port_set(_context, _port, Now, name, &value);

        public void Watch(LoomString* names, int count) => LoomNative.loom_port_watch(_context, _port, names, (nuint)count);

        public void Send(LoomString name, LoomValue* values, int count) => LoomNative.loom_port_send(_context, _port, Now, name, values, (nuint)count);

        public void Answer(ulong call, LoomValue value, bool failed) => LoomNative.loom_context_answer(_context, Now, call, &value, failed ? (byte)1 : (byte)0);

        public LoomStatus Deliver(ulong subscription, LoomValue value) => LoomNative.loom_context_deliver(_context, Now, subscription, &value);

        public bool RowsChanged(ulong list, LoomRowChange* changes, int count) => LoomNative.loom_port_rows_changed(_context, _port, Now, list, changes, (nuint)count) == LoomStatus.Ok;

        public bool RowsHeld(ulong list, int from, out int first, out int count)
        {
            ulong at = 0, many = 0;
            var held = LoomNative.loom_port_rows_held(_context, _port, list, (ulong)from, &at, &many) != 0;
            first = (int)at;
            count = (int)many;
            return held;
        }

        public void SizeChanged(ulong item) => LoomNative.loom_port_size_changed(_context, _port, item);

        public void Changed(ulong item, LoomValue value, bool done) => LoomNative.loom_port_changed(_context, _port, Now, item, &value, done ? (byte)1 : (byte)0);

        public ulong Find(LoomString name) => LoomNative.loom_port_find(_context, _port, name);

        public bool Corners(ulong item, LoomPoint* corners) => LoomNative.loom_port_corners(_context, _port, Now, item, corners) != 0;
    }
}
