#nullable enable

using System;

namespace Loom
{
    public readonly struct LoomArgument : IEquatable<LoomArgument>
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

        public static implicit operator LoomArgument(DateTimeOffset value) => new(LoomValue.From(value));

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

        public static LoomArgument Case(string of, string name, LoomArgument holds) => Record(("$enum", of), ("$case", name), ("$payload", holds));

        public static LoomArgument Copy(LoomValue value)
        {
            switch (value.Kind)
            {
                case LoomValueKind.String:
                    return value.String.ToString();
                case LoomValueKind.Items:
                    var items = value.Room<LoomArgument>();
                    for (int i = 0; i < items.Length; i++)
                    {
                        items[i] = Copy(value[i]);
                    }

                    return List(items);
                case LoomValueKind.Record:
                    var names = value.Room<string>();
                    var held = value.Room<LoomArgument>();
                    for (int i = 0; i < held.Length; i++)
                    {
                        held[i] = Copy(value.At(i, out names[i]));
                    }

                    return new(default, items: held, names: names);
                default:
                    return new(value);
            }
        }

        internal LoomArgument Kept()
        {
            if (_items == null)
            {
                return _text == null ? Copy(_value) : this;
            }

            var items = new LoomArgument[_items.Length];
            for (int i = 0; i < items.Length; i++)
            {
                items[i] = _items[i].Kept();
            }

            return new(default, items: items, names: _names);
        }

        public bool Equals(LoomArgument other) => _text == other._text && _items.AsSpan().SequenceEqual(other._items) && _names.AsSpan().SequenceEqual(other._names)
            && (_items == null) == (other._items == null) && (_names == null) == (other._names == null) && _value.Kind == other._value.Kind && _value.Kind switch
            {
                LoomValueKind.None => true,
                LoomValueKind.Bool => _value.Boolean == other._value.Boolean,
                LoomValueKind.Int => _value.Integer == other._value.Integer,
                LoomValueKind.Number => _value.Number.Equals(other._value.Number),
                _ => false
            };

        public override bool Equals(object? other) => other is LoomArgument argument && Equals(argument);

        public override int GetHashCode()
        {
            var hash = new HashCode();
            hash.Add(_text);
            hash.Add(_value.Kind);
            hash.Add(_value.ToDouble());
            foreach (var item in _items.AsSpan())
            {
                hash.Add(item);
            }

            return hash.ToHashCode();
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
