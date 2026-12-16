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
            if (count is not long number)
            {
                return _strings.GetValueOrDefault(key);
            }

            var form = _strings.GetValueOrDefault(number switch { 0 => key + "_zero", 1 => key + "_one", _ => key + "_other" });
            return form?.Replace("%1$d", number.ToString());
        }
    }
}
