#nullable enable

using System;
using System.Text;

namespace Loom
{
    public sealed unsafe class LoomArena : IDisposable
    {
        private const int BlockSize = 4 * 1024;
        private const int Header = 16;

        private byte* _first;
        private byte* _block;
        private nuint _used;
        private nuint _size;

        public readonly struct Position
        {
            internal readonly byte* Block;
            internal readonly nuint Used;

            internal Position(byte* block, nuint used)
            {
                Block = block;
                Used = used;
            }
        }

        public Position Mark() => new(_block, _used);

        public void Rewind(Position position)
        {
            if (position.Block == null)
            {
                Reset();
                return;
            }

            while (_block != null && _block != position.Block)
            {
                var previous = *(byte**)_block;
                LoomNative.Free(_block);
                _block = previous;
                _size = previous == null ? 0 : *(nuint*)(previous + 8);
            }

            if (_block == null)
            {
                _first = null;
                _used = 0;
                return;
            }

            _used = position.Used;
        }

        public void Reset()
        {
            if (_first != null)
            {
                Rewind(new Position(_first, Header));
            }
        }

        public void* Alloc(nuint size)
        {
            size = (size + 7) & ~(nuint)7;

            if (_used + size > _size)
            {
                _size = size + Header > BlockSize ? size + Header : BlockSize;
                var block = (byte*)LoomNative.Alloc(_size);
                *(byte**)block = _block;
                *(nuint*)(block + 8) = _size;
                _block = block;
                _used = Header;

                if (_first == null)
                {
                    _first = block;
                }
            }

            var result = _block + _used;
            _used += size;
            return result;
        }

        public LoomValue* Values(int count) => (LoomValue*)Alloc((nuint)(count * sizeof(LoomValue)));

        public LoomField* Fields(int count) => (LoomField*)Alloc((nuint)(count * sizeof(LoomField)));

        public LoomString String(string? text)
        {
            if (text == null || text.Length == 0)
            {
                return default;
            }

            var size = Encoding.UTF8.GetByteCount(text);
            var data = (byte*)Alloc((nuint)size);
            fixed (char* characters = text)
            {
                Encoding.UTF8.GetBytes(characters, text.Length, data, size);
            }

            return new LoomString { Data = data, Size = (nuint)size };
        }

        public LoomString String(ReadOnlySpan<byte> text)
        {
            var data = (byte*)Alloc((nuint)text.Length);
            text.CopyTo(new Span<byte>(data, text.Length));
            return new LoomString { Data = data, Size = (nuint)text.Length };
        }

        public LoomValue Case(ReadOnlySpan<byte> of, ReadOnlySpan<byte> name, LoomValue holds)
        {
            var fields = Fields(3);
            fields[0] = new LoomField(LoomString.Constant("$enum"u8), LoomValue.From(LoomString.Constant(of)));
            fields[1] = new LoomField(LoomString.Constant("$case"u8), LoomValue.From(LoomString.Constant(name)));
            fields[2] = new LoomField(LoomString.Constant("$payload"u8), holds);
            return LoomValue.Fields(fields, 3);
        }

        public void Dispose()
        {
            Reset();
            LoomNative.Free(_first);
            _first = _block = null;
            _used = _size = 0;
        }
    }
}
