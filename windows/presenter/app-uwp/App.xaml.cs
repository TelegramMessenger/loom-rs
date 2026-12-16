using Windows.ApplicationModel.Activation;
using Windows.Foundation;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;

namespace Loom
{
    public sealed partial class App : Application
    {
        public App()
        {
            InitializeComponent();
            UnhandledException += OnUnhandledException;
        }

        protected override void OnLaunched(LaunchActivatedEventArgs args)
        {
            ApplicationView.PreferredLaunchViewSize = new Size(700, 900);
            ApplicationView.PreferredLaunchWindowingMode = ApplicationViewWindowingMode.PreferredLaunchViewSize;

            if (Window.Current.Content == null)
            {
                var page = new MainPage();
                Window.Current.Content = page;
                new Check(page).Start();
            }

            Window.Current.Activate();
        }

        private void OnUnhandledException(object sender, UnhandledExceptionEventArgs e) => Check.Log($"WRONG {e.Exception}");
    }
}
