using System.Collections.ObjectModel;
using Loom.Views;
using Microsoft.UI.Xaml.Controls;

namespace Loom.Twin
{
    public sealed partial class ExceptionsPage : UserControl
    {
        public ExceptionsPage(ObservableCollection<NotificationsChat> items)
        {
            Items = items;
            InitializeComponent();
        }

        public ObservableCollection<NotificationsChat> Items { get; }

        public static string State(bool muted) => muted ? "Off" : "On";
    }
}
