#nullable enable

using System;

namespace Loom
{
    [AttributeUsage(AttributeTargets.Class)]
    public sealed class LoomPageAttribute(string path) : Attribute
    {
        public string Path { get; } = path;
    }
}
