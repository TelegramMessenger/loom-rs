namespace Loom
{
    public readonly struct LoomArgument
    {
        private readonly LoomValue _value;
        private readonly string _text;

        private LoomArgument(LoomValue value, string text = null)
        {
            _value = value;
            _text = text;
        }

        public static implicit operator LoomArgument(bool value) => new(LoomValue.From(value));

        public static implicit operator LoomArgument(long value) => new(LoomValue.From(value));

        public static implicit operator LoomArgument(double value) => new(LoomValue.From(value));

        public static implicit operator LoomArgument(string value) => new(default, value);

        public static implicit operator LoomArgument(LoomValue value) => new(value);

        internal LoomValue Write(LoomArena arena) => _text == null ? _value : LoomValue.From(arena.String(_text));
    }
}
