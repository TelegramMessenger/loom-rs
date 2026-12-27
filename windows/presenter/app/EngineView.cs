using System.Runtime.InteropServices;

namespace Loom
{
    internal readonly unsafe partial struct LoomEngineView
    {
        [DllImport("loom_presenter")]
        private static extern ulong loom_view_at(nint view, double now, LoomPoint point);

        public ulong At(LoomPoint point) => loom_view_at(_view, Now, point);
    }

    public abstract partial class LoomView
    {
        internal LoomEngineView Engine => _view;
    }
}
