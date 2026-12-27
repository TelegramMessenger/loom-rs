using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace Loom.Generator
{
    internal sealed class Clashes(Compilation compilation, string page, string root)
    {
        public IEnumerable<Mistake> WithApp(IReadOnlyList<SharedType> types, IReadOnlyList<Library> libraries)
        {
            var hosts = types.Where(x => x.Host != Hosts.OfLanguage).GroupBy(x => x.Host.Types).Select(x => x.ToList()).ToList();
            var folders = hosts.Where(x => !x[0].Host.IsPage).Select(x => (x[0].Host.Folder, x[0].Shape.Place)).Concat(libraries.Select(x => (x.Folder, x.First.Place)));
            return hosts.SelectMany(x => OfHost(x[0].Host, x))
                .Concat(folders.SelectMany(x => Prefixes(x.Folder).Select(y => (Name: y, x.Place))).GroupBy(x => x.Name).SelectMany(x => OfFolder(x.Key, x.First().Place)))
                .Concat(libraries.SelectMany(OfLibrary));
        }

        public static IEnumerable<Mistake> OfWritten(List<Library> libraries, IReadOnlyList<SharedType> types)
        {
            var files = types.Where(x => x.Host.File != null).GroupBy(x => Hosts.Plain(x.Host.File)).Select(x => x.First()).ToList();
            var all = libraries.SelectMany(x => x.Names.Select(y => (Name: y, x.Given, x.From, x.First.Place, Library: x)))
                .Concat(files.Select(x => (Name: x.Host.Plain, x.Host.Given, From: $"the file '{x.Host.Given}'", x.Shape.Place, Library: (Library)null))).ToList();
            foreach (var (one, first) in Names.Twins(all, x => x.Name))
            {
                yield return Clash(null, one.Place, one.Given, Last(one.Name), first.From);
                libraries.Remove(one.Library);
            }

            var folders = new HashSet<string>(files.Select(x => x.Host.Folder).Concat(libraries.Select(x => x.Folder)).SelectMany(Prefixes));
            foreach (var one in all.Where(x => folders.Contains(x.Name)))
            {
                yield return Clash(null, one.Place, one.Given, Last(one.Name), $"the namespace '{one.Name}'");
            }
        }

        private IEnumerable<Mistake> OfHost(Host host, IReadOnlyList<SharedType> types)
        {
            var outer = compilation.Assembly.GetTypeByMetadataName(host.Plain);
            var place = types[0].Shape.Place;
            if (!host.IsPage && (outer != null && !IsJoined(outer) || IsNamespace(host.Plain)))
            {
                yield return Clash(page, place, host.Given, host.Name, outer == null ? $"the namespace '{host.Plain}'" : $"the app's own '{host.Name}'");
                yield break;
            }

            if (host.IsPage && host.Name == host.Holder)
            {
                yield return new Mistake(Mistake.NoTypes, page, place, [$"{host.Name}.{host.Holder}", host.Plain, host.Name]);
                yield break;
            }

            if (host.HasTypes && outer != null && Names.Taken(outer, host.Holder, null) is { } taken && !IsJoined(taken))
            {
                yield return new Mistake(Mistake.NoTypes, page, place, [$"{host.Name}.{host.Holder}", taken.ToDisplayString(), host.Given ?? host.Name]);
                yield break;
            }

            var holder = host.HasTypes ? compilation.Assembly.GetTypeByMetadataName($"{host.Plain}+{host.Holder}") : outer;
            foreach (var type in types.GroupBy(x => x.Name).Select(x => x.First()))
            {
                var name = CSharp.Pascal(type.Shape.Name);
                if (holder?.GetMembers(name).Length > 0)
                {
                    yield return Clash(page, type.Shape.Place, type.Shape.Name, name, $"the app's own '{holder.Name}.{name}'");
                }
            }
        }

        private IEnumerable<Mistake> OfLibrary(Library library)
        {
            foreach (var name in library.Names)
            {
                if (compilation.Assembly.GetTypeByMetadataName(name) != null || IsNamespace(name))
                {
                    yield return Clash(page, library.First.Place, library.Given, name, IsNamespace(name) ? "a namespace" : "a type of the app's own");
                }
            }
        }

        private IEnumerable<Mistake> OfFolder(string name, Place place)
        {
            return name.Length > root.Length && compilation.Assembly.GetTypeByMetadataName(name) != null ? [Clash(page, place, $"{Last(name)}/", name, $"the app's own '{name}'")] : [];
        }

        private bool IsNamespace(string name)
        {
            INamespaceSymbol space = compilation.Assembly.GlobalNamespace;
            foreach (var part in name.Split('.'))
            {
                space = space?.GetNamespaceMembers().FirstOrDefault(x => x.Name == part);
            }

            return space != null;
        }

        private static bool IsJoined(ISymbol symbol) => symbol is INamedTypeSymbol { IsStatic: true, IsGenericType: false } type
            && type.DeclaringSyntaxReferences.All(x => x.GetSyntax() is ClassDeclarationSyntax one && one.Modifiers.Any(y => y.ValueText == "partial"));

        private static IEnumerable<string> Prefixes(string space)
        {
            var parts = space.Split('.');
            return space.Length == 0 ? [] : parts.Select((_, i) => string.Join(".", parts.Take(i + 1)));
        }

        private static string Last(string name) => name.Substring(name.LastIndexOf('.') + 1);

        private static Mistake Clash(string page, Place place, params object[] arguments) => new(Mistake.Clash, page, place, arguments);
    }
}
