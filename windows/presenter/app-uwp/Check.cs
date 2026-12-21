using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using Loom.Views;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.Storage;
using Windows.System.Power;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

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
            await MaterialsAsync();
            page.OpenText();
        }

        private async Task MaterialsAsync()
        {
            var blue = Color.FromArgb(255, 0x30, 0x80, 0xff);
            var brush = LoomThemeColor.From("header", new AcrylicBrush { TintColor = blue, TintOpacity = 0.4, TintLuminosityOpacity = 0.5, FallbackColor = blue });
            Right("an acrylic brush becomes a material", brush is { Color: 0xff3080ff, Material: { Tint: 0xff3080ff, TintOpacity: 0.4, LuminosityOpacity: 0.5 } },
                $"{brush.Color:x8} {brush.Material?.Tint:x8} {brush.Material?.TintOpacity} {brush.Material?.LuminosityOpacity}");
            var plain = LoomThemeColor.From("header", new AcrylicBrush { FallbackColor = Color.FromArgb(255, 0xf9, 0xf9, 0xf9), AlwaysUseFallback = true });
            Right("an acrylic brush that always falls back has no material", plain is { Color: 0xfff9f9f9, Material: null }, $"{plain.Color:x8} {plain.Material}");

            ApplicationView.GetForCurrentView().TryResizeView(new Size(700, 480));
            page.Presenter.Open(new MaterialsLoom(new MaterialsViewModel()));
            var scale = DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;
            var bounds = Window.Current.Bounds;
            var fast = CompositionCapabilities.GetForCurrentView().AreEffectsFast();
            Log($"materials at {bounds.X * scale} {bounds.Y * scale} {bounds.Width * scale} {bounds.Height * scale}, scale {scale}; effects: transparency {new UISettings().AdvancedEffectsEnabled}, fast {fast}, energy saver {PowerManager.EnergySaverStatus}");
            await Task.Delay(1000);
            await HeadersAsync("light");
            await ShotAsync("panel");
            await TwinAsync("light", () => new AcrylicBrush { TintColor = Color.FromArgb(255, 0xfc, 0xfc, 0xfc), TintOpacity = 0, TintLuminosityOpacity = 1, FallbackColor = Color.FromArgb(255, 0xf9, 0xf9, 0xf9) });
            await TwinAsync("blue", () => new AcrylicBrush { TintColor = blue, TintOpacity = 0.4, TintLuminosityOpacity = 0.5, FallbackColor = blue });
            await TwinAsync("dark", () => new AcrylicBrush { TintColor = Color.FromArgb(255, 0x2c, 0x2c, 0x2c), TintOpacity = 0.15, FallbackColor = Color.FromArgb(255, 0x2c, 0x2c, 0x2c) });
            page.Presenter.Theme(false, Look.Colors(false), Look.Fonts);

            if (File.Exists(Path.Combine(ApplicationData.Current.LocalFolder.Path, "sandbox.txt")))
            {
                await TransparencyAsync(false);
                await HeadersAsync("off");
                await TransparencyAsync(true);
                await HeadersAsync("on");
            }
            else
            {
                Log("skipped: transparency is turned off and on only in Windows Sandbox");
            }

            page.Presenter.Theme(false, Look.Colors(false).Where(x => x.Name != "header").Append(brush).ToArray(), Look.Fonts);
            await HeadersAsync("blue");
            page.Presenter.Theme(false, Look.Colors(false).Where(x => x.Name != "header").Append(new LoomThemeColor("header", 0xff3080ff, material: new LoomMaterial(0xff3080ff, 1, 0.5))).ToArray(), Look.Fonts);
            await HeadersAsync("opaque");
            page.Presenter.Theme(false, Look.Colors(false).Where(x => x.Name != "header").Append(plain).ToArray(), Look.Fonts);
            await HeadersAsync("plain");
            page.Presenter.Theme(false, Look.Colors(false), Look.Fonts);
            Log("materials done");
        }

        private async Task TwinAsync(string name, Func<AcrylicBrush> make)
        {
            var acrylic = make();
            var twin = new Border { Width = 120, Height = 48, Margin = new Thickness(16, 0, 0, 0), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, Background = acrylic };
            page.Presenter.Element.Margin = new Thickness(160, 0, 0, 0);
            page.Children.Add(twin);
            page.Presenter.Theme(false, Look.Colors(false).Where(x => x.Name != "header").Append(LoomThemeColor.From("header", acrylic)).ToArray(), Look.Fonts);
            page.Presenter.ScrollTo(0);
            await Task.Delay(500);
            await ShotAsync($"twin {name}");
            page.Children.Remove(twin);
            page.Presenter.Element.Margin = default;
        }

        private async Task HeadersAsync(string name)
        {
            foreach (var position in new[] { 0.0, 20, 40, 60, 80, 100 })
            {
                page.Presenter.ScrollTo(position);
                await ShotAsync($"{name} {position}");
            }

            page.Presenter.ScrollTo(0);
        }

        private static async Task ShotAsync(string name)
        {
            await Task.Delay(300);
            Log($"shot {name}");
            await Task.Delay(1200);
        }

        private static async Task TransparencyAsync(bool on)
        {
            Log($"transparency: turn it {(on ? "on" : "off")}");
            var settings = new UISettings();
            for (int i = 0; i < 200 && settings.AdvancedEffectsEnabled != on; i++)
            {
                await Task.Delay(100);
            }

            await Task.Delay(1000);
            Log($"transparency {(on ? "on" : "off")}: Windows says {settings.AdvancedEffectsEnabled}");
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
