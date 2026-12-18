using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using Loom.Views;
using Windows.Foundation;
using Windows.Storage;
using Windows.UI.Xaml;

namespace Loom
{
    internal sealed class Check(MainPage page)
    {
        private static readonly string _log = Path.Combine(ApplicationData.Current.LocalFolder.Path, "check.txt");

        private int _wrong;

        public static void Log(string text) => File.AppendAllText(_log, text + "\r\n");

        public void Start()
        {
            File.Delete(_log);
            page.Loaded += OnLoaded;
        }

        private async void OnLoaded(object sender, RoutedEventArgs e)
        {
            page.Loaded -= OnLoaded;

            try
            {
                await RunAsync();
            }
            catch (Exception error)
            {
                Right("no exception", false, error.ToString());
            }

            Log(_wrong == 0 ? "ALL RIGHT" : $"{_wrong} WRONG");
        }

        private async Task RunAsync()
        {
            var settings = page.Settings;
            await Task.Delay(1500);
            Right("the page is open", page.Presenter.View is NotificationsLoom { IsOpen: true }, "it isn't");

            await ClickAsync(200, 290);
            Right("a check box reaches the view model", !settings.InAppSounds, "it doesn't");
            settings.InAppPreview = false;
            await Task.Delay(1000);

            await ClickAsync(200, 111);
            Right("a row opens another page", page.Presenter.View is ExceptionsLoom { IsOpen: true }, "it doesn't");
            await ClickAsync(200, 80);
            Right("a click on a chat", page.Chat == 2, $"it is {page.Chat}");
            settings.Scopes[1].Chats.RemoveAt(0);
            await Task.Delay(1000);
            await ClickAsync(200, 80);
            Right("a removed row is gone", page.Chat == 3, $"it is {page.Chat}");

            await KindsCheck.RunAsync(page.Presenter, Right);
            await LibraryCheck.RunAsync(page.Presenter, Right);

            GC.Collect();
            GC.WaitForPendingFinalizers();
            page.OpenSettings();
            await Task.Delay(500);
            await ClickAsync(200, 290);
            Right("the callbacks survive a collection", settings.InAppSounds, "they don't");
            page.OpenText();
        }

        private void Right(string what, bool isRight, string otherwise)
        {
            _wrong += isRight ? 0 : 1;
            Log(isRight ? $"right: {what}" : $"WRONG: {what}: {otherwise}");
        }

        private async Task ClickAsync(double x, double y)
        {
            var presenter = page.Presenter;
            var at = presenter.Element.TransformToVisual(Window.Current.Content).Inverse.TransformPoint(new Point(x, y));
            foreach (var action in new uint[] { 0, 1, 2, 5 })
            {
                loom_presenter_pretend_pointer(presenter.Handle, action, 0, 0, new Spot { X = at.X, Y = at.Y }, default, false);
                await Task.Delay(60);
            }

            await Task.Delay(500);
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Spot
        {
            public double X, Y;
        }

        [DllImport("loom_presenter")]
        private static extern uint loom_presenter_pretend_pointer(IntPtr presenter, uint action, uint button, uint modifiers, Spot at, Spot wheel,
            [MarshalAs(UnmanagedType.U1)] bool handled);
    }
}
