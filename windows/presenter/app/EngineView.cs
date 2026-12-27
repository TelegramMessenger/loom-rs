using System.Runtime.InteropServices;

namespace Loom
{
    internal readonly unsafe partial struct LoomEngineView
    {
        [DllImport("loom_presenter")]
        private static extern ulong loom_port_at(nint context, ulong port, double now, LoomPoint point);

        public ulong At(LoomPoint point) => loom_port_at(_context, _port, Now, point);
    }

    public abstract partial class LoomView
    {
        internal LoomEngineView Engine => _view;
    }
}
