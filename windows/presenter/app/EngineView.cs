using System.Runtime.InteropServices;

namespace Loom
{
    internal readonly unsafe partial struct LoomEngineView
    {
        [DllImport("loom_presenter")]
        private static extern ulong loom_port_at(nint context, ulong port, double now, LoomPoint point);

        [DllImport("loom_presenter")]
        private static extern LoomStatus loom_root_free(nint context, ulong root);

        public ulong At(LoomPoint point) => loom_port_at(_context, _port, Now, point);

        public LoomStatus EndRoot() => loom_root_free(_context, _root);
    }

    public abstract partial class LoomView
    {
        internal LoomEngineView Engine => _view;
    }
}
