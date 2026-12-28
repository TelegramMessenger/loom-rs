namespace Loom.Views
{
    public sealed class AroundViewModel
    {
    }

    [LoomPage("Around.loom")]
    public sealed partial class AroundLoom : LoomView<AroundViewModel>
    {
        public AroundLoom() : base(new AroundViewModel())
        {
        }
    }
}
