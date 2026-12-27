using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;

namespace Loom.Generator
{
    internal sealed class Host(string space, string name, bool isPage, bool isPublic = true, string file = null, bool hasTypes = true)
    {
        public string Space { get; } = space;

        public string Name { get; } = name;

        public bool IsPage { get; } = isPage;

        public bool IsPublic { get; } = isPublic;

        public string File { get; } = file;

        public string Given => System.IO.Path.GetFileName(File);

        public string Folder => Space.Replace("@", string.Empty);

        public string Plain => Space.Length == 0 ? Name : $"{Folder}.{Name}";

        public bool HasTypes { get; } = hasTypes;

        public string Holder => HasTypes ? "Types" : Name;

        public string Types => HasTypes ? $"{Full}.Types" : Full;

        public string Full => $"global::{(Space.Length == 0 ? string.Empty : Space + ".")}{CSharp.Escape(Name)}";
    }

    internal sealed class Hosts(string root, string space, IReadOnlyDictionary<string, Host> pages)
    {
        public static Host OfLanguage { get; } = new("Loom", "Types", false, hasTypes: false);

        public Host OfApp { get; } = new(space, string.Empty, false, hasTypes: false);

        public Hosts With(string path, Host page) => new(root, space, pages.Where(x => x.Key != Plain(path)).Append(new(Plain(path), page)).ToDictionary(x => x.Key, x => x.Value));

        public static string Plain(string path) => path.Replace('\\', '/').ToLowerInvariant();

        public Host Of(string file)
        {
            if (file == null)
            {
                return null;
            }

            if (pages.TryGetValue(Plain(file), out var page))
            {
                return page;
            }

            var path = file.Replace('\\', '/');
            path = root.Length > 0 && path.StartsWith(root, StringComparison.OrdinalIgnoreCase) ? path.Substring(root.Length) : path.Substring(path.LastIndexOf('/') + 1);

            var parts = path.Split(['/'], StringSplitOptions.RemoveEmptyEntries);
            var last = parts[parts.Length - 1];
            var folders = parts.Take(parts.Length - 1).Select(Folder);
            var dot = last.LastIndexOf('.');
            var name = CSharp.Pascal(dot > 0 ? last.Substring(0, dot) : last);
            return new Host(string.Join(".", new[] { space }.Concat(folders).Where(x => x.Length > 0)), name, false, file: path, hasTypes: name != OfLanguage.Name);
        }

        private static string Folder(string name)
        {
            var text = new StringBuilder(name.Length);
            foreach (var c in name)
            {
                text.Append(char.IsLetterOrDigit(c) || c == '_' ? c : '_');
            }

            return char.IsDigit(text[0]) ? $"_{text}" : CSharp.Escape(text.ToString());
        }
    }
}
