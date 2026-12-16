using Loom.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Loom.Twin
{
    public sealed partial class NotificationsPage : UserControl
    {
        public NotificationsPage(NotificationsViewModel viewModel)
        {
            ViewModel = viewModel;
            InitializeComponent();
            Unloaded += OnUnloaded;
        }

        public NotificationsViewModel ViewModel { get; }

        private void OnUnloaded(object sender, RoutedEventArgs e) => Bindings.StopTracking();
    }
}
