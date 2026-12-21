#nullable enable

namespace Loom
{
    public readonly struct LoomArgument
    {
        private readonly LoomValue _value;
        private readonly string? _text;
        private readonly LoomArgument[]? _items;
        private readonly string[]? _names;

        private LoomArgument(LoomValue value, string? text = null, LoomArgument[]? items = null, string[]? names = null)
        {
            _value = value;
            _text = text;
            _items = items;
            _names = names;
        }

        public static LoomArgument None => default;

        public static implicit operator LoomArgument(bool value) => new(LoomValue.From(value));

        public static implicit operator LoomArgument(long value) => new(LoomValue.From(value));

        public static implicit operator LoomArgument(double value) => new(LoomValue.From(value));

        public static implicit operator LoomArgument(string? value) => value == null ? default : new(default, value);

        public static implicit operator LoomArgument(LoomValue value) => new(value);

        public static LoomArgument List(params LoomArgument[]? items) => new(default, items: items ?? []);

        public static LoomArgument Record(params (string Name, LoomArgument Value)[]? fields)
        {
            fields ??= [];
            var names = new string[fields.Length];
            var values = new LoomArgument[fields.Length];
            for (int i = 0; i < fields.Length; i++)
            {
                names[i] = fields[i].Name;
                values[i] = fields[i].Value;
            }

            return new(default, items: values, names: names);
        }

        internal unsafe LoomValue Write(LoomArena arena)
        {
            if (_text != null)
            {
                return LoomValue.From(arena.String(_text));
            }

            if (_items != null && _names != null)
            {
                var fields = arena.Fields(_items.Length);
                for (int i = 0; i < _items.Length; i++)
                {
                    fields[i] = new LoomField(arena.String(_names[i]), _items[i].Write(arena));
                }

                return LoomValue.Fields(fields, _items.Length);
            }

            if (_items != null)
            {
                var values = arena.Values(_items.Length);
                for (int i = 0; i < _items.Length; i++)
                {
                    values[i] = _items[i].Write(arena);
                }

                return LoomValue.List(values, _items.Length);
            }

            return _value;
        }
    }
}
