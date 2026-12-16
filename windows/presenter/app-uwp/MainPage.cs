using System;
using Loom.Views;
using Windows.UI;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Loom
{
    public sealed class MainPage : Grid
    {
        public MainPage()
        {
            Background = new SolidColorBrush(Color.FromArgb(255, 243, 243, 243));
            Children.Add(Presenter.Element);
            Presenter.Theme(false, Look.Colors(false), Look.Fonts);

            LoomView.Localize = Strings.Get;
            Settings.ExceptionsRequested += OnExceptionsRequested;

            foreach (var scope in Settings.Scopes)
            {
                scope.ChatRequested += OnChatRequested;
            }

            OpenSettings();
        }

        public LoomPresenter Presenter { get; } = new();

        public NotificationsViewModel Settings { get; } = new();

        public long Chat { get; private set; }

        public void OpenSettings() => Presenter.Open(new NotificationsLoom(Settings));

        private void OnExceptionsRequested(NotificationsScope scope) => Presenter.Open(new ExceptionsLoom(scope));

        private void OnChatRequested(long chatId) => Chat = chatId;
    }
}
