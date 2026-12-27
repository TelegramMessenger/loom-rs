#nullable enable

namespace Loom
{
    public struct LoomRows(uint list)
    {
        private const ulong Largest = ulong.MaxValue >> 1;

        private ulong _asked;
        private ulong _version;
        private ulong? _drawn;

        public ulong List { get; private set; } = list;

        public ulong Size { get; internal set; }

        public void Empty() => Size = 0;

        internal readonly bool IsDrawn => _drawn == _version;

        internal void Asked(ulong asked)
        {
            if (_asked != asked)
            {
                _asked = asked;
                _drawn = _version;
            }
        }

        internal void Renew()
        {
            List = (List + (1UL << 32)) & Largest;
            _drawn = null;
        }

        internal void Given() => _version = 0;

        internal void Edited() => _version++;
    }
}
