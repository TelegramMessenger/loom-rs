using System;
using Loom.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    public sealed class MainWindow : Window
    {
        private static readonly LoomTextStyle[] _fonts =
        [
            new("body", "Segoe UI Variable Text", 14),
            new("subtitle", "Segoe UI Variable Text", 14, 600),
            new("caption", "Segoe UI Variable Small", 12),
            new("icon", "Segoe Fluent Icons", 25),
            new("iconSmall", "Segoe Fluent Icons", 16)
        ];

        private readonly LoomPage _page;
        private readonly TextBlock _said = new() { TextWrapping = TextWrapping.Wrap };

        public MainWindow(string page, bool settings, bool empty = false)
        {
            Title = "Loom";
            ToolTipService.SetToolTip(Before, "A tooltip of XAML's");
            SystemBackdrop = new MicaBackdrop();

            var dark = new ToggleSwitch { Header = "Dark" };
            dark.Toggled += OnDarkToggled;

            var left = new StackPanel { Spacing = 12, Padding = new Thickness(16), Width = 180 };
            left.Children.Add(Before);
            left.Children.Add(dark);
            left.Children.Add(_said);
            if (page.EndsWith("Rows.loom"))
            {
                left.Children.Add(new CheckBox { Content = "XAML", IsChecked = true });
                left.Children.Add(new RadioButton { Content = "XAML", IsChecked = true });
                left.Children.Add(new CheckBox { Content = "XAML" });
                left.Children.Add(new RadioButton { Content = "XAML", GroupName = "other" });
                left.Children.Add(new CheckBox { Content = "XAML", IsChecked = true, IsEnabled = false });
                left.Children.Add(new RadioButton { Content = "XAML", IsChecked = true, IsEnabled = false, GroupName = "disabled" });
            }

            Root = new Grid { Background = new SolidColorBrush(Background(false)) };
            Root.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Root.ColumnDefinitions.Add(new ColumnDefinition());
            Root.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Root.Children.Add(left);
            Grid.SetColumn(After, 2);
            Root.Children.Add(After);
            Content = Root;

            Contents.Pressed += Say;
            AppWindow.Resize(new Windows.Graphics.SizeInt32(700, 900));

            if (settings)
            {
                LoomView.Strings = Strings.Get;
                Settings = new NotificationsViewModel();
            }
            else
            {
                _page = LoomPage.Compile(page, "Pages/unigram.prelude.loom");
            }

            if (!empty)
            {
                Show();
            }
        }

        public Grid Root { get; }

        public Button Before { get; } = new() { Content = "Before" };

        public Button After { get; } = new() { Content = "After", VerticalAlignment = VerticalAlignment.Bottom };

        public LoomPresenter Presenter { get; private set; }

        public Contents Contents { get; } = new();

        public NotificationsViewModel Settings { get; }

        public event Action<string> Said;

        public void Say(string text) => Said?.Invoke(text);

        public void Show(NotificationsScope scope = null)
        {
            Presenter = new LoomPresenter();
            Grid.SetColumn(Presenter.Element, 1);
            Root.Children.Insert(1, Presenter.Element);
            Theme(false);

            if (scope != null)
            {
                OnExceptionsRequested(this, scope);
            }
            else if (Settings != null)
            {
                OpenSettings();
            }
            else
            {
                var view = new TestView(_page, Contents);
                view.Said += OnSaid;
                Presenter.Open(view);
            }
        }

        public void Open(string page)
        {
            var view = new TestView(LoomPage.Compile(page, "Pages/unigram.prelude.loom"), Contents);
            view.Said += OnSaid;
            Presenter.Open(view);
        }

        public void Put(FrameworkElement page)
        {
            Grid.SetColumn(page, 1);
            Root.Children.Insert(1, page);
        }

        public void Hide()
        {
            Root.Children.Remove(Presenter.Element);
            Presenter.Dispose();
            Presenter = null;
        }

        private static Windows.UI.Color Background(bool dark) => dark ? Windows.UI.Color.FromArgb(255, 32, 32, 32) : Windows.UI.Color.FromArgb(255, 243, 243, 243);

        private void OnDarkToggled(object sender, RoutedEventArgs e)
        {
            var dark = ((ToggleSwitch)sender).IsOn;
            Root.RequestedTheme = dark ? ElementTheme.Dark : ElementTheme.Light;
            Root.Background = new SolidColorBrush(Background(dark));
            Theme(dark);
        }

        private void Theme(bool dark)
        {
            Presenter?.Theme(dark,
            [
                ("text", dark ? 0xffffffff : 0xff111111),
                ("secondary", dark ? 0xff9d9d9d : 0xff666666),
                ("disabled", dark ? 0x5dffffffu : 0x5c000000u),
                ("danger", dark ? 0xffff99a4 : 0xffc42b1c),
                ("card", dark ? 0x0dffffff : 0xb3ffffff),
                ("cardOver", dark ? 0x15ffffffu : 0x80f9f9f9),
                ("cardPressed", dark ? 0x08ffffffu : 0x4df9f9f9),
                ("cardLine", dark ? 0x19000000u : 0x0f000000u),
                ("accent", 0xff2080f0)
            ], _fonts);
        }

        public void OpenSettings()
        {
            var view = new NotificationsLoom(Settings);
            view.ExceptionsRequested += OnExceptionsRequested;
            Presenter.Open(view);
        }

        private void OnExceptionsRequested(object sender, NotificationsScope scope)
        {
            var view = new ExceptionsLoom(scope.Chats);
            view.ChatRequested += OnChatRequested;
            Presenter.Open(view);
        }

        private void OnChatRequested(object sender, long chatId) => OnSaid($"chat {chatId}");

        private void OnSaid(string text)
        {
            _said.Text = text;
            Said?.Invoke(text);
        }
    }
}
