using System.ComponentModel;

namespace Loom.Views
{
    public sealed class TextViewModel : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler PropertyChanged { add { } remove { } }

        public string Typed { get; set; } = "\uE001 Typed";
    }

    [LoomPage("Texts.loom")]
    public sealed partial class TextLoom : LoomView<TextViewModel>;
}
