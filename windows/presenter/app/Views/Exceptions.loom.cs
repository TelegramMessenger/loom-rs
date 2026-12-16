using System;
using System.Collections.ObjectModel;
using System.Collections.Specialized;

namespace Loom.Views
{
    public sealed partial class ExceptionsLoom : LoomView
    {
        private readonly ObservableCollection<NotificationsChat> _items;

        public ExceptionsLoom(ObservableCollection<NotificationsChat> items)
        {
            _items = items;
        }

        public event EventHandler<long> ChatRequested;

        protected override void OnOpened()
        {
            _items.CollectionChanged += OnCollectionChanged;
        }

        protected override void OnUpdate()
        {
            SetChats(_items.Count);
        }

        protected override void OnClosing()
        {
            _items.CollectionChanged -= OnCollectionChanged;
        }

        private void OnCollectionChanged(object sender, NotifyCollectionChangedEventArgs e)
        {
            ChatsChanged(e, _items.Count);
        }

        partial void ReadChats(ulong first, ref ChatsRows rows)
        {
            for (int i = (int)first; i < (int)first + rows.Capacity; i++)
            {
                var chat = _items[i];
                rows.Add(chat.Id, chat.Title, chat.IsMuted);
            }
        }

        partial void OnOpen(long chatId) => ChatRequested?.Invoke(this, chatId);
    }
}
