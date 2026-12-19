using System.ComponentModel;

namespace Loom.Views
{
    public sealed class LibraryViewModel : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler PropertyChanged { add { } remove { } }

        public string Heard { get; private set; }

        public void Said(string text) => Heard = text;
    }

    [LoomPage("Library.loom")]
    public sealed partial class LibraryLoom : LoomView<LibraryViewModel>;
}
