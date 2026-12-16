using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Xml.Linq;

namespace Loom.Views
{
    internal static class Strings
    {
        private static readonly Dictionary<string, string> _strings = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "Views", "Strings.xml"))
            .Root.Elements("string").ToDictionary(x => (string)x.Attribute("name"), x => x.Value);

        public static string Get(string key, long? count)
        {
            if (count is long number)
            {
                key += number switch { 0 => "_zero", 1 => "_one", _ => "_other" };
            }

            return _strings.TryGetValue(key, out var text) ? text.Replace("%1$d", count?.ToString()) : null;
        }
    }
}
