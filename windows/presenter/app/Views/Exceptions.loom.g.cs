using System;
using System.Collections.Specialized;

namespace Loom.Views
{
    partial class ExceptionsLoom
    {
        private const ulong ChatsList = 1;

        private ulong _chatsSize;

        protected override LoomPage Page => LoomPages.Get("Exceptions");

        private void SetChats(int count)
        {
            _chatsSize = (ulong)count;
            Set("chats"u8, LoomValue.Long(ChatsList, _chatsSize));
        }

        private void ChatsChanged(NotifyCollectionChangedEventArgs e, int count) => RowsChanged(ChatsList, e, ref _chatsSize, count);

        partial void ReadChats(ulong first, ref ChatsRows rows);

        partial void OnOpen(long chatId);

        protected override unsafe void OnEvent(in LoomEvent e)
        {
            if (e.Kind == LoomEventKind.Named && e.Name.Is("open"u8))
            {
                OnOpen(e.Arguments[0].Integer);
            }
        }

        protected override LoomValue OnRows(ulong list, ulong first, ulong count)
        {
            if (list != ChatsList)
            {
                return default;
            }

            var rows = new ChatsRows(Arena, (int)count);
            ReadChats(first, ref rows);
            return rows.ToValue();
        }

        private unsafe ref struct ChatsRows
        {
            private readonly LoomArena _arena;
            private readonly LoomValue* _items;
            private int _count;

            public ChatsRows(LoomArena arena, int capacity)
            {
                _arena = arena;
                _items = arena.Values(capacity);
                Capacity = capacity;
                _count = 0;
            }

            public int Capacity { get; }

            public void Add(long id, string title, bool muted)
            {
                if (_count == Capacity)
                {
                    throw new InvalidOperationException();
                }

                var fields = _arena.Fields(3);

                fields[0] = new LoomField(_arena.String("id"u8), LoomValue.From(id));
                fields[1] = new LoomField(_arena.String("title"u8), LoomValue.From(_arena.String(title)));
                fields[2] = new LoomField(_arena.String("muted"u8), LoomValue.From(muted));

                _items[_count++] = LoomValue.Fields(fields, 3);
            }

            public LoomValue ToValue() => LoomValue.List(_items, _count);
        }
    }
}
