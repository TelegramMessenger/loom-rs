using System.ComponentModel;

namespace Loom.Views
{
    public sealed class MaterialsViewModel : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler PropertyChanged { add { } remove { } }
    }

    [LoomPage("Materials.loom")]
    public sealed partial class MaterialsLoom : LoomView<MaterialsViewModel>;
}
