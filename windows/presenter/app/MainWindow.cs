using System;
using System.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    public sealed unsafe class MainWindow : Window
    {
        private readonly LoomPage _page;
        private readonly TextBlock _said = new() { TextWrapping = TextWrapping.Wrap };

        public MainWindow(string page)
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

            Root = new Grid { Background = new SolidColorBrush(Microsoft.UI.Colors.White) };
            Root.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Root.ColumnDefinitions.Add(new ColumnDefinition());
            Root.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Root.Children.Add(left);
            Grid.SetColumn(After, 2);
            Root.Children.Add(After);
            Content = Root;

            Contents.Pressed += Say;
            AppWindow.Resize(new Windows.Graphics.SizeInt32(700, 900));
            _page = LoomPage.Compile(page);
            Show();
        }

        public Grid Root { get; }

        public Button Before { get; } = new() { Content = "Before" };

        public Button After { get; } = new() { Content = "After", VerticalAlignment = VerticalAlignment.Bottom };

        public LoomPresenter Presenter { get; private set; }

        public Contents Contents { get; } = new();

        public event Action<string> Said;

        public void Say(string text) => Said?.Invoke(text);

        public void Show()
        {
            Presenter = new LoomPresenter { Contents = Contents };
            Presenter.Received += OnReceived;
            Grid.SetColumn(Presenter.Element, 1);
            Root.Children.Insert(1, Presenter.Element);
            Presenter.Theme(false, [("text", 0xff111111), ("accent", 0xff2080f0)]);
            Presenter.Open(_page);
        }

        public void Hide()
        {
            Root.Children.Remove(Presenter.Element);
            Presenter.Received -= OnReceived;
            Presenter.Dispose();
            Presenter = null;
        }

        private void OnDarkToggled(object sender, RoutedEventArgs e)
        {
            var dark = ((ToggleSwitch)sender).IsOn;
            Root.RequestedTheme = dark ? ElementTheme.Dark : ElementTheme.Light;
            Root.Background = new SolidColorBrush(dark ? Microsoft.UI.Colors.Black : Microsoft.UI.Colors.White);
            Presenter?.Theme(dark, [("text", dark ? 0xffffffff : 0xff111111), ("accent", 0xff2080f0)]);
        }

        private void OnReceived(LoomPresenter sender, LoomEvent* e)
        {
            if (e->Kind != LoomEventKind.Named)
            {
                return;
            }

            var text = new StringBuilder(e->Name.ToString());
            for (nuint i = 0; i < e->ArgumentCount; i++)
            {
                text.Append(' ').Append(e->Arguments[i]);
            }

            _said.Text = text.ToString();
            Said?.Invoke(_said.Text);
        }
    }
}
