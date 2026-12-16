using System;
using System.ComponentModel;

namespace Loom.Views
{
    public sealed partial class NotificationsLoom : LoomView
    {
        private readonly NotificationsViewModel _viewModel;

        public NotificationsLoom(NotificationsViewModel viewModel)
        {
            _viewModel = viewModel;
        }

        public event EventHandler<NotificationsScope> ExceptionsRequested;

        protected override void OnOpened()
        {
            _viewModel.PropertyChanged += OnPropertyChanged;
            Update();
        }

        protected override void OnClosing()
        {
            _viewModel.PropertyChanged -= OnPropertyChanged;
        }

        private void OnPropertyChanged(object sender, PropertyChangedEventArgs e)
        {
            Update();
        }

        private void Update()
        {
            var scopes = BeginScopes(_viewModel.Scopes.Count);

            foreach (var scope in _viewModel.Scopes)
            {
                scopes.Add(scope.Title, scope.Glyph, scope.ExceptionsCount);
            }

            scopes.Send();

            SetInAppSounds(_viewModel.InAppSounds);
            SetInAppPreview(_viewModel.InAppPreview);
            SetContactJoined(_viewModel.IsContactEnabled);
            SetPinnedMessages(_viewModel.IsPinnedEnabled);
            SetBadgeMuted(_viewModel.IncludeMutedChats);
            SetBadgeMutedFolders(_viewModel.IncludeMutedChatsInFolderCounters);
            SetBadgeUnread(_viewModel.CountUnreadMessages);
        }

        partial void OnExceptions(long index) => ExceptionsRequested?.Invoke(this, _viewModel.Scopes[(int)index]);

        partial void OnInAppSounds(bool value) => _viewModel.InAppSounds = value;

        partial void OnInAppPreview(bool value) => _viewModel.InAppPreview = value;

        partial void OnContactJoined(bool value) => _viewModel.IsContactEnabled = value;

        partial void OnPinnedMessages(bool value) => _viewModel.IsPinnedEnabled = value;

        partial void OnBadgeMuted(bool value) => _viewModel.IncludeMutedChats = value;

        partial void OnBadgeMutedFolders(bool value) => _viewModel.IncludeMutedChatsInFolderCounters = value;

        partial void OnBadgeUnread(bool value) => _viewModel.CountUnreadMessages = value;

        partial void OnReset() => _viewModel.Reset();
    }
}
