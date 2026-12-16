using System;

namespace Loom.Views
{
    partial class NotificationsLoom
    {
        protected override LoomPage Page => LoomPages.Get("Notifications");

        private ScopesWriter BeginScopes(int count) => new(this, count);

        private void SetInAppSounds(bool value) => Set("inAppSounds"u8, value);

        private void SetInAppPreview(bool value) => Set("inAppPreview"u8, value);

        private void SetContactJoined(bool value) => Set("contactJoined"u8, value);

        private void SetPinnedMessages(bool value) => Set("pinnedMessages"u8, value);

        private void SetBadgeMuted(bool value) => Set("badgeMuted"u8, value);

        private void SetBadgeMutedFolders(bool value) => Set("badgeMutedFolders"u8, value);

        private void SetBadgeUnread(bool value) => Set("badgeUnread"u8, value);

        partial void OnExceptions(long index);

        partial void OnInAppSounds(bool value);

        partial void OnInAppPreview(bool value);

        partial void OnContactJoined(bool value);

        partial void OnPinnedMessages(bool value);

        partial void OnBadgeMuted(bool value);

        partial void OnBadgeMutedFolders(bool value);

        partial void OnBadgeUnread(bool value);

        partial void OnReset();

        protected override unsafe void OnEvent(in LoomEvent e)
        {
            if (e.Kind != LoomEventKind.Named)
            {
                return;
            }

            var name = e.Name;
            var arguments = e.Arguments;

            if (name.Is("exceptions"u8)) OnExceptions(arguments[0].Integer);
            else if (name.Is("inAppSounds"u8)) OnInAppSounds(arguments[0].Boolean != 0);
            else if (name.Is("inAppPreview"u8)) OnInAppPreview(arguments[0].Boolean != 0);
            else if (name.Is("contactJoined"u8)) OnContactJoined(arguments[0].Boolean != 0);
            else if (name.Is("pinnedMessages"u8)) OnPinnedMessages(arguments[0].Boolean != 0);
            else if (name.Is("badgeMuted"u8)) OnBadgeMuted(arguments[0].Boolean != 0);
            else if (name.Is("badgeMutedFolders"u8)) OnBadgeMutedFolders(arguments[0].Boolean != 0);
            else if (name.Is("badgeUnread"u8)) OnBadgeUnread(arguments[0].Boolean != 0);
            else if (name.Is("reset"u8)) OnReset();
        }

        private unsafe ref struct ScopesWriter
        {
            private readonly NotificationsLoom _view;
            private readonly LoomValue* _items;
            private readonly int _capacity;
            private int _count;

            public ScopesWriter(NotificationsLoom view, int count)
            {
                _view = view;
                _items = view.Arena.Values(count);
                _capacity = count;
                _count = 0;
            }

            public void Add(string title, string icon, string exceptions)
            {
                if (_count == _capacity)
                {
                    throw new InvalidOperationException();
                }

                var arena = _view.Arena;
                var fields = arena.Fields(3);

                fields[0] = new LoomField(arena.String("title"u8), LoomValue.From(arena.String(title)));
                fields[1] = new LoomField(arena.String("icon"u8), LoomValue.From(arena.String(icon)));
                fields[2] = new LoomField(arena.String("exceptions"u8), LoomValue.From(arena.String(exceptions)));

                _items[_count++] = LoomValue.Fields(fields, 3);
            }

            public void Send() => _view.Set("scopes"u8, LoomValue.List(_items, _count));
        }
    }
}
