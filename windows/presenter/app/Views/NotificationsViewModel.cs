using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Runtime.CompilerServices;

namespace Loom.Views
{
    public sealed class NotificationsChat(long id, string title, bool isMuted)
    {
        public long Id { get; } = id;

        public string Title { get; } = title;

        public bool IsMuted { get; } = isMuted;
    }

    public sealed class NotificationsScope
    {
        public NotificationsScope(string title, string glyph, int count)
        {
            Title = title;
            Glyph = glyph;

            for (int i = 0; i < count; i++)
            {
                Chats.Add(new NotificationsChat(i + 1, $"{title}, chat {i + 1}", i % 3 == 0));
            }
        }

        public string Title { get; }

        public string Glyph { get; }

        public ObservableCollection<NotificationsChat> Chats { get; } = new();

        public event Action<long> ChatRequested;

        public void Open(long chatId) => ChatRequested?.Invoke(chatId);

        public string ExceptionsCount => Chats.Count == 0 ? "No exceptions" : Chats.Count == 1 ? "1 exception" : $"{Chats.Count} exceptions";
    }

    public sealed class NotificationsViewModel : INotifyPropertyChanged
    {
        private bool _inAppSounds = true;
        private bool _inAppPreview = true;
        private bool _isContactEnabled = true;
        private bool _isPinnedEnabled = true;
        private bool _includeMutedChats;
        private bool _includeMutedChatsInFolderCounters;
        private bool _countUnreadMessages = true;

        public event PropertyChangedEventHandler PropertyChanged;

        public event Action<NotificationsScope> ExceptionsRequested;

        public IReadOnlyList<NotificationsScope> Scopes { get; } =
        [
            new("Private Chats", "", 3),
            new("Groups", "", 1000),
            new("Channels", "", 0)
        ];

        public bool InAppSounds { get => _inAppSounds; set => Set(ref _inAppSounds, value); }

        public bool InAppPreview { get => _inAppPreview; set => Set(ref _inAppPreview, value); }

        public bool IsContactEnabled { get => _isContactEnabled; set => Set(ref _isContactEnabled, value); }

        public bool IsPinnedEnabled { get => _isPinnedEnabled; set => Set(ref _isPinnedEnabled, value); }

        public bool IncludeMutedChats { get => _includeMutedChats; set => Set(ref _includeMutedChats, value); }

        public bool IncludeMutedChatsInFolderCounters { get => _includeMutedChatsInFolderCounters; set => Set(ref _includeMutedChatsInFolderCounters, value); }

        public bool CountUnreadMessages { get => _countUnreadMessages; set => Set(ref _countUnreadMessages, value); }

        public void OpenExceptions(int scope) => ExceptionsRequested?.Invoke(Scopes[scope]);

        public void Reset()
        {
            InAppSounds = InAppPreview = IsContactEnabled = IsPinnedEnabled = CountUnreadMessages = true;
            IncludeMutedChats = IncludeMutedChatsInFolderCounters = false;

            foreach (var scope in Scopes)
            {
                scope.Chats.Clear();
            }

            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Scopes)));
        }

        private void Set(ref bool field, bool value, [CallerMemberName] string name = null)
        {
            if (field != value)
            {
                field = value;
                PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
            }
        }
    }
}
