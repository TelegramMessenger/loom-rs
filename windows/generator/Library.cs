using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Loom.Generator
{
    internal sealed class Library
    {
        private readonly Host _host;
        private readonly Hosts _hosts;
        private readonly string _name;
        private readonly string _page;
        private readonly List<Function> _functions;
        private readonly IReadOnlyDictionary<string, Shape> _types;

        public Library(string name, Host host, Hosts hosts, IEnumerable<Function> functions, IReadOnlyDictionary<string, Shape> types, string page)
        {
            _name = name;
            _host = host;
            _hosts = hosts;
            _page = page;
            _functions = functions.OrderBy(x => x.Place.File).ThenBy(x => x.Place.Line).ThenBy(x => x.Place.Column).ToList();
            _types = types;

            var defaults = new Defaults(types);
            var maker = new Maker(types, hosts, host);
            var writer = new LibraryWriter(maker, defaults, name, page);
            var once = _functions.GroupBy(x => x.Path).Select(x => x.First()).ToList();
            Text = writer.Write(once);
            Made = maker.Made.Select(x => new SharedType(x, defaults)).ToList();
            Mistakes = _functions.GroupBy(x => x.Path).SelectMany(Different).Concat(writer.Mistakes).Concat(maker.Mistakes(page)).ToList();
        }

        public string Name => $"{Space}I{_name}";

        public string[] Names => [Name, $"{Space}{_name}Library"];

        public string Given => First.Library ?? Path.GetFileName(First.Place.File);

        public string From => $"the {(First.Library == null ? "file" : "library")} '{Given}'";

        public Function First => _functions[0];

        public IEnumerable<Place> Places => _functions.Select(x => x.Place);

        public string Folder => _host.Folder;

        public string Text { get; }

        public List<SharedType> Made { get; }

        public List<Mistake> Mistakes { get; }

        private string Space => _host.Space.Length == 0 ? string.Empty : _host.Space.Replace("@", string.Empty) + ".";

        public static IEnumerable<Library> Of(Contract contract, Hosts hosts)
        {
            foreach (var library in contract.Functions.Where(x => x.Kind != FunctionKind.Other).GroupBy(x => (File: x.Library == null ? x.Place.File : null, x.Library)))
            {
                var host = library.Key.Library == null ? hosts.Of(library.Key.File) : hosts.OfApp;
                yield return new Library(library.Key.Library == null ? host.Name : CSharp.Pascal(library.Key.Library), host, hosts, library, contract.Types, contract.Page);
            }
        }

        public static Library Join(IReadOnlyList<Library> same)
        {
            var first = same[0];
            if (same.All(x => x.Text == first.Text))
            {
                return first;
            }

            var types = same.SelectMany(x => x._types).GroupBy(x => x.Key).ToDictionary(x => x.Key, x => x.First().Value);
            return new Library(first._name, first._host, first._hosts, same.SelectMany(x => x._functions), types, first._page);
        }

        private IEnumerable<Mistake> Different(IEnumerable<Function> same)
        {
            var first = same.First();
            foreach (var other in same.Skip(1).Where(x => x.Signature != first.Signature).GroupBy(x => x.Signature).Select(x => x.First()))
            {
                var shown = first.Shapes.Zip(other.Shapes, (x, y) => (One: x, Other: y)).First(x => x.One != x.Other);
                yield return new Mistake(Mistake.OtherFunction, _page, other.Place, [first.Path, shown.One, shown.Other]);
            }
        }
    }

    internal sealed class SharedType(Fit fit, Defaults defaults)
    {
        public Host Host { get; } = fit.Host;

        public Shape Shape { get; } = fit.Shape;

        public string Name { get; } = fit.Named.Substring("global::".Length).Replace("@", string.Empty);

        public string Text { get; } = new TypesWriter(defaults).Write(fit.Host, [fit]);
    }
}
