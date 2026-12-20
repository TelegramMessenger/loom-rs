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

            var pages = context.SyntaxProvider
                .ForAttributeWithMetadataName("Loom.LoomPageAttribute", (node, _) => node is ClassDeclarationSyntax, (x, _) => (Class: (ClassDeclarationSyntax)x.TargetNode, Name: x.Attributes[0].ConstructorArguments[0].Value as string))
                .Combine(context.CompilationProvider)
                .Combine(contracts)
                .Combine(strings)
                .Combine(prelude)
                .Select((x, token) => Generate(x.Left.Left.Left.Left.Class, x.Left.Left.Left.Left.Name, x.Left.Left.Left.Right, x.Left.Left.Right, x.Left.Right, x.Right, token))
                .WithComparer(PageComparer.Instance);

            context.RegisterSourceOutput(pages, Report);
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

        private static Output Generate(ClassDeclarationSyntax node, string name, Compilation compilation, ImmutableArray<PageFile> files, ImmutableArray<HashSet<string>> strings, string prelude, CancellationToken token)
        {
            var type = (INamedTypeSymbol)compilation.GetSemanticModel(node.SyntaxTree).GetDeclaredSymbol(node, token);
            var at = node.Identifier.GetLocation();
            var model = ModelOf(type);

            if (model == null || type.ContainingType != null || type.IsGenericType || type.DeclaringSyntaxReferences.Any(x => !((ClassDeclarationSyntax)x.GetSyntax(token)).Modifiers.Any(y => y.ValueText == "partial")))
            {
                return new Output(type.Name, null, [Diagnostic.Create(Mistake.WrongClass, at, type.Name)]);
            }

            var path = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(node.SyntaxTree.FilePath), name ?? string.Empty));
            var file = files.FirstOrDefault(x => x.Is(path));
            if (file == null)
            {
                return new Output(type.Name, null, [Diagnostic.Create(Mistake.NoPage, at, name)]);
            }

            if (file.Contract == null)
            {
                return new Output(type.Name, null, [Diagnostic.Create(Mistake.WrongContract, at, name, file.Error)]);
            }

            var keys = strings.IsEmpty ? null : new HashSet<string>(strings.SelectMany(x => x));
            var matcher = new Matcher(compilation, type, model, file.Contract, keys);
            matcher.Match();

            var text = new Writer(matcher, file.Path, prelude?.Replace('\\', '/')).Write();
            return new Output(type.ToDisplayString(), text, matcher.Mistakes.Select(x => x.ToDiagnostic()).ToImmutableArray());
        }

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
                context.ReportDiagnostic(mistake);
            }

            if (page.Text != null)
            {
                context.AddSource($"{page.Name}.loom.g.cs", page.Text);
            }
        }

        private sealed class PageFile(string path, Contract contract, string error)
        {
            public string Path { get; } = path;

            public Contract Contract { get; } = contract;

            public string Error { get; } = error;

            public bool Is(string path) => string.Equals(Contract?.Page, path, StringComparison.OrdinalIgnoreCase) || Contract == null && path.Replace('\\', '/').EndsWith("/" + Path, StringComparison.OrdinalIgnoreCase);
        }

        private sealed class Output(string name, string text, ImmutableArray<Diagnostic> mistakes)
        {
            public string Name { get; } = name;

            public string Text { get; } = text;

            public ImmutableArray<Diagnostic> Mistakes { get; } = mistakes;
        }

        private sealed class PageComparer : IEqualityComparer<Output>
        {
            public static readonly PageComparer Instance = new();

            public bool Equals(Output x, Output y) => x.Name == y.Name && x.Text == y.Text && x.Mistakes.SequenceEqual(y.Mistakes);

            public int GetHashCode(Output page) => page.Name.GetHashCode();
        }
    }
}
