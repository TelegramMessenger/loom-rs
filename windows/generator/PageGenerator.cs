using System;
using System.Collections.Generic;
using System.Collections.Immutable;
using System.IO;
using System.Linq;
using System.Threading;
using System.Xml.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace Loom.Generator
{
    [Generator]
    public sealed class PageGenerator : IIncrementalGenerator
    {
        public void Initialize(IncrementalGeneratorInitializationContext context)
        {
            var files = context.AdditionalTextsProvider.Combine(context.AnalyzerConfigOptionsProvider);
            var contracts = files.Select(ReadContract).Where(x => x != null).Collect();
            var strings = files.Select(ReadStrings).Where(x => x != null).Collect();
            var prelude = context.AnalyzerConfigOptionsProvider.Select((x, _) => x.GlobalOptions.TryGetValue("build_property.LoomPrelude", out var path) && path.Length > 0 ? path : null);

            var classes = context.SyntaxProvider
                .ForAttributeWithMetadataName("Loom.LoomPageAttribute", (node, _) => node is ClassDeclarationSyntax, (x, _) => (Class: (ClassDeclarationSyntax)x.TargetNode, Name: x.Attributes[0].ConstructorArguments[0].Value as string, Space: x.TargetSymbol.ContainingNamespace is { IsGlobalNamespace: false } space ? space.ToDisplayString() : string.Empty, IsPublic: x.TargetSymbol.DeclaredAccessibility == Accessibility.Public));

            var hosts = classes.Select((x, _) => (Path: PathOf(x.Class, x.Name), Host: new Host(x.Space, x.Class.Identifier.ValueText, true, x.IsPublic))).Collect();
            var space = context.AnalyzerConfigOptionsProvider.Select((x, _) => x.GlobalOptions.TryGetValue("build_property.RootNamespace", out var name) ? name : string.Empty);

            var pages = classes
                .Combine(context.CompilationProvider)
                .Combine(contracts)
                .Combine(strings)
                .Combine(prelude)
                .Combine(hosts.Combine(space))
                .Select((x, token) => GenerateOrTell(x.Left.Left.Left.Left.Left.Class, x.Left.Left.Left.Left.Left.Name, x.Left.Left.Left.Left.Right, x.Left.Left.Left.Right, x.Left.Left.Right, x.Left.Right, x.Right.Left, x.Right.Right, token))
                .WithComparer(PageComparer.Instance);

            context.RegisterSourceOutput(pages, Report);
            context.RegisterSourceOutput(pages.Collect(), ReportShared);
        }

        private static PageFile ReadContract((AdditionalText File, AnalyzerConfigOptionsProvider Options) pair, CancellationToken token)
        {
            if (!pair.Options.GetOptions(pair.File).TryGetValue("build_metadata.AdditionalFiles.LoomPage", out var path) || path.Length == 0)
            {
                return null;
            }

            try
            {
                return new PageFile(path.Replace('\\', '/'), Contract.Read(pair.File.GetText(token)?.ToString() ?? string.Empty), null);
            }
            catch (Exception e) when (e is FormatException or InvalidCastException or KeyNotFoundException or IndexOutOfRangeException)
            {
                return new PageFile(path.Replace('\\', '/'), null, e.Message);
            }
        }

        private static HashSet<string> ReadStrings((AdditionalText File, AnalyzerConfigOptionsProvider Options) pair, CancellationToken token)
        {
            if (!pair.Options.GetOptions(pair.File).TryGetValue("build_metadata.AdditionalFiles.LoomStrings", out var value) || value.Length == 0)
            {
                return null;
            }

            var names = XDocument.Parse(pair.File.GetText(token)?.ToString() ?? "<resources />").Root.Elements("string").Select(x => (string)x.Attribute("name"));
            return new HashSet<string>(names);
        }

        private static Output GenerateOrTell(ClassDeclarationSyntax node, string name, Compilation compilation, ImmutableArray<PageFile> files, ImmutableArray<HashSet<string>> strings, string prelude, ImmutableArray<(string Path, Host Host)> hosts, string space, CancellationToken token)
        {
            try
            {
                return Generate(node, name, compilation, files, strings, prelude, hosts, space, token);
            }
            catch (Exception e) when (e is not OperationCanceledException)
            {
                return Output.Of(node.Identifier.ValueText, Mistake.Failed, node.Identifier.GetLocation(), name, $"{e.GetType().Name}: {e.Message}");
            }
        }

        private static Output Generate(ClassDeclarationSyntax node, string name, Compilation compilation, ImmutableArray<PageFile> files, ImmutableArray<HashSet<string>> strings, string prelude, ImmutableArray<(string Path, Host Host)> hosts, string space, CancellationToken token)
        {
            var type = (INamedTypeSymbol)compilation.GetSemanticModel(node.SyntaxTree).GetDeclaredSymbol(node, token);
            var at = node.Identifier.GetLocation();
            var model = ModelOf(type);

            if (model == null || type.ContainingType != null || type.IsGenericType || type.DeclaringSyntaxReferences.Any(x => !((ClassDeclarationSyntax)x.GetSyntax(token)).Modifiers.Any(y => y.ValueText == "partial")))
            {
                return Output.Of(type.Name, Mistake.WrongClass, at, type.Name);
            }

            var path = PathOf(node, name);
            var file = files.FirstOrDefault(x => x.Is(path));
            if (file == null)
            {
                return Output.Of(type.Name, Mistake.NoPage, at, name);
            }

            if (file.Contract == null)
            {
                return Output.Of(type.Name, Mistake.WrongContract, at, name, file.Error);
            }

            var keys = strings.IsEmpty ? null : new HashSet<string>(strings.SelectMany(x => x));
            var defaults = new Defaults(file.Contract.Types);
            var full = path.Replace('\\', '/');
            var root = full.EndsWith("/" + file.Path, StringComparison.OrdinalIgnoreCase) ? full.Substring(0, full.Length - file.Path.Length) : string.Empty;
            var all = hosts.GroupBy(x => Hosts.Plain(x.Path)).ToDictionary(x => x.Key, x => x.First().Host);
            var found = new Hosts(root, space, all);
            var self = new Host(type.ContainingNamespace.IsGlobalNamespace ? string.Empty : type.ContainingNamespace.ToDisplayString(), type.Name, true, CSharp.IsPublic(type), hasTypes: file.Contract.IsTyped);
            var taken = !file.Contract.IsTyped ? [] : file.Contract.Handlers.Select(x => CSharp.Pascal(x.Name)).Where(x => x.StartsWith("Write") || x.StartsWith("Read")).Select(x => x.Substring(x[0] == 'W' ? 5 : 4));
            var maker = new Maker(file.Contract.Types, found.With(path, self), self, taken);
            var matcher = new Matcher(compilation, type, model, file.Contract, maker, defaults, keys);
            matcher.Match();

            var text = new Writer(matcher, defaults, file.Path, prelude?.Replace('\\', '/')).Write();
            var libraries = Library.Of(file.Contract, found).ToList();
            if (file.Contract.IsTyped && (matcher.Made.Any() || libraries.SelectMany(x => x.Made).Any(x => x.Host.Full == self.Full)))
            {
                matcher.KeepHolder();
            }

            var made = maker.Made.ToLookup(x => x.Host.Full == maker.Self.Full, x => new SharedType(x, defaults));
            var clashes = new Clashes(compilation, file.Contract.Page, space).WithApp(maker.Made.Select(x => new SharedType(x, defaults)).Concat(libraries.SelectMany(x => x.Made)).ToList(), libraries);
            var twins = hosts.Select(x => x.Host.Plain).Where(x => string.Equals(x, self.Plain, StringComparison.OrdinalIgnoreCase)).Distinct().ToList();
            return new Output(type.ToDisplayString(), text, matcher.Mistakes)
            {
                File = twins.IndexOf(self.Plain) is > 0 and var twin ? $"{self.Plain}.{twin}" : type.ToDisplayString(),
                Own = made[true].Select(x => x.Name).ToList(),
                Shared = made[false].ToList(),
                Common = matcher.Common.Concat(maker.Mistakes(file.Contract.Page)).Concat(file.Contract.IsTyped ? clashes : []).ToList(),
                Libraries = libraries
            };
        }

        private static string PathOf(ClassDeclarationSyntax node, string name) => Path.GetFullPath(Path.Combine(Path.GetDirectoryName(node.SyntaxTree.FilePath), name ?? string.Empty));

        private static INamedTypeSymbol ModelOf(INamedTypeSymbol type)
        {
            for (var t = type?.BaseType; t != null; t = t.BaseType)
            {
                if (t.Name == "LoomView" && t.ContainingNamespace.ToDisplayString() == "Loom")
                {
                    return t.TypeArguments.Length == 1 ? t.TypeArguments[0] as INamedTypeSymbol : type;
                }
            }

            return null;
        }

        private static void Report(SourceProductionContext context, Output page)
        {
            foreach (var mistake in page.Mistakes)
            {
                context.ReportDiagnostic(mistake.ToDiagnostic());
            }

            if (page.Text != null)
            {
                context.AddSource($"{page.File}.loom.g.cs", page.Text);
            }
        }

        private static void ReportShared(SourceProductionContext context, ImmutableArray<Output> pages)
        {
            try
            {
                var (mistakes, texts) = Shared(pages);
                foreach (var mistake in mistakes)
                {
                    context.ReportDiagnostic(mistake.ToDiagnostic());
                }

                foreach (var (name, text) in texts)
                {
                    context.AddSource($"{name}.loom.g.cs", text);
                }
            }
            catch (Exception e) when (e is not OperationCanceledException)
            {
                context.ReportDiagnostic(new Mistake(Mistake.Failed, null, default, ["the functions and types of all pages", $"{e.GetType().Name}: {e.Message}"], Location.None).ToDiagnostic());
            }
        }

        private static (List<Mistake> Mistakes, List<(string Name, string Text)> Texts) Shared(ImmutableArray<Output> pages)
        {
            var libraries = pages.SelectMany(x => x.Libraries).GroupBy(x => (x.Name, x.From)).Select(x => Library.Join(x.ToList())).ToList();
            var mistakes = new List<Mistake>();
            foreach (var mistake in pages.SelectMany(x => x.Common).Concat(libraries.SelectMany(x => x.Mistakes)).Where(x => !mistakes.Any(x.IsLike)))
            {
                mistakes.Add(mistake);
            }

            var types = pages.SelectMany(x => x.Shared).Concat(libraries.SelectMany(x => x.Made)).ToList();
            mistakes.AddRange(Clashes.OfWritten(libraries, types).ToList().Where(x => !mistakes.Any(x.IsLike)));

            var written = new HashSet<string>(pages.SelectMany(x => x.Own));
            var texts = libraries.Select(x => (Name: $"{x.Name}.library", x.Text)).Concat(types.Where(x => written.Add(x.Name)).Select(x => (Name: $"{x.Name}.type", x.Text)));
            return (mistakes, texts.GroupBy(x => x.Name, StringComparer.OrdinalIgnoreCase).SelectMany(x => x.Select((y, i) => (i == 0 ? y.Name : $"{y.Name}.{i}", y.Text))).ToList());
        }

        private sealed class PageFile(string path, Contract contract, string error)
        {
            public string Path { get; } = path;

            public Contract Contract { get; } = contract;

            public string Error { get; } = error;

            public bool Is(string path) => string.Equals(Contract?.Page, path, StringComparison.OrdinalIgnoreCase) || Contract == null && path.Replace('\\', '/').EndsWith("/" + Path, StringComparison.OrdinalIgnoreCase);
        }

        private sealed class Output(string name, string text, List<Mistake> mistakes)
        {
            public string Name { get; } = name;

            public string File { get; set; } = name;

            public string Text { get; } = text;

            public List<Mistake> Mistakes { get; } = mistakes;

            public List<Mistake> Common { get; set; } = [];

            public IEnumerable<Mistake> Told => Mistakes.Concat(Common).Concat(Libraries.SelectMany(x => x.Mistakes));

            public static Output Of(string name, DiagnosticDescriptor what, Location at, params object[] arguments) => new(name, null, [new Mistake(what, null, default, arguments, at)]);

            public List<string> Own { get; set; } = [];

            public List<SharedType> Shared { get; set; } = [];

            public List<Library> Libraries { get; set; } = [];

            public IEnumerable<Place> Places => Shared.Concat(Libraries.SelectMany(x => x.Made)).Select(x => x.Shape.Place).Concat(Libraries.SelectMany(x => x.Places));

            public IEnumerable<string> Texts => Own.Concat(Shared.Select(x => x.Text)).Concat(Libraries.SelectMany(x => x.Made.Select(y => y.Text).Prepend(x.Text)));
        }

        private sealed class PageComparer : IEqualityComparer<Output>
        {
            public static readonly PageComparer Instance = new();

            public bool Equals(Output x, Output y) => x.Name == y.Name && x.File == y.File && x.Text == y.Text && x.Places.SequenceEqual(y.Places) && IsSame(x.Told.ToList(), y.Told.ToList()) && x.Texts.SequenceEqual(y.Texts);

            private static bool IsSame(List<Mistake> x, List<Mistake> y) => x.Count == y.Count && x.Zip(y, (one, other) => one.Is(other)).All(same => same);

            public int GetHashCode(Output page) => page.Name.GetHashCode();
        }
    }
}
