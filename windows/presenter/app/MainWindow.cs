using System;
using Loom.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    public sealed class MainWindow : Window
    {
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
            Resize(700, 900);

            if (settings)
            {
                LoomView.Localize = Strings.Get;
                Settings = new NotificationsViewModel();
                Settings.ExceptionsRequested += OnExceptionsRequested;

                foreach (var scope in Settings.Scopes)
                {
                    scope.ChatRequested += OnChatRequested;
                }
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

        public LoomWindow Loom { get; } = new();

        public LoomPresenter Presenter { get; private set; }

        public Contents Contents { get; } = new();

        public NotificationsViewModel Settings { get; }

        public event Action<string> Said;

        public void Say(string text) => Said?.Invoke(text);

        public void Resize(int width, int height)
        {
            var scale = Input.ScaleOf(WinRT.Interop.WindowNative.GetWindowHandle(this));
            AppWindow.Resize(new Windows.Graphics.SizeInt32((int)(width * scale), (int)(height * scale)));
        }

        public void Use(LoomLibraries libraries)
        {
            Hide();
            Show(new LoomPresenter(new LoomWindow(libraries)));
        }

        private void Show(LoomPresenter presenter)
        {
            Presenter = presenter;
            Grid.SetColumn(Presenter.Element, 1);
            Root.Children.Insert(1, Presenter.Element);
            Theme(false);
        }

        public void Show(NotificationsScope scope = null)
        {
            Show(new LoomPresenter(Loom));

            if (scope != null)
            {
                OnExceptionsRequested(scope);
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

        public void Open(string page) => Open(new TestView(LoomPage.Compile(page, "Pages/unigram.prelude.loom"), Contents));

        internal void Open(TestView view)
        {
            view.Said += OnSaid;
            Presenter.Open(view);
        }

        public void Put(FrameworkElement page)
        {
            Grid.SetColumn(page, 1);
            Root.Children.Insert(1, page);
        }

        internal void Arrive(TestView view, FrameworkElement from, Action then, int at = 1, FocusState state = FocusState.Programmatic)
        {
            Presenter = new LoomPresenter(Loom);
            Theme(false);
            Grid.SetColumn(Presenter.Element, 1);
            Presenter.Element.Loaded += OnLoaded;
            Open(view);
            Root.Children.Insert(at, Presenter.Element);

            void OnLoaded(object sender, RoutedEventArgs e)
            {
                Presenter.Element.Loaded -= OnLoaded;
                if (from == null)
                {
                    return;
                }

                (FocusManager.FindFirstFocusableElement(Presenter.Element) as Control)?.Focus(state);
                Root.Children.Remove(from);
                then?.Invoke();
            }
        }

        public void Hide() => Hide(Presenter);

        public void Hide(LoomPresenter presenter)
        {
            Root.Children.Remove(presenter.Element);
            presenter.Dispose();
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

        private void Theme(bool dark) => Presenter?.Theme(dark, Look.Colors(dark), Look.Fonts);

        public void OpenSettings() => Presenter.Open(new NotificationsLoom(Settings));

        public void OpenScope(NotificationsScope scope) => OnExceptionsRequested(scope);

        private void OnExceptionsRequested(NotificationsScope scope) => Presenter.Open(new ExceptionsLoom(scope));

        private void OnChatRequested(long chatId) => OnSaid($"chat {chatId}");

        private void OnSaid(string text)
        {
            _said.Text = text;
            Said?.Invoke(text);
        }
    }
}
