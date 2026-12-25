using System;
using System.Collections.Generic;
using System.Collections.Immutable;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Diagnostics;
using Microsoft.CodeAnalysis.Text;

namespace Loom.Generator.Tests
{
    internal sealed class Case(string name, string page, string code, params string[] expected)
    {
        private const string Base = """
            using System;
            using System.Collections.Generic;
            using System.Collections.ObjectModel;

            """;

        private const string Xaml = """
            namespace Microsoft.UI.Dispatching
            {
                public delegate void DispatcherQueueHandler();

                public sealed class DispatcherQueue
                {
                    public static DispatcherQueue? GetForCurrentThread() => null;

                    public bool TryEnqueue(DispatcherQueueHandler callback) => false;
                }
            }

            namespace WinRT
            {
                public static class MarshalInspectable<T>
                {
                    public static T? FromAbi(nint value) => default;

                    public static nint FromManaged(T value) => 0;
                }
            }

            namespace Loom
            {
                public enum LoomEdge : uint { Top }

                public sealed class LoomPresenter
                {
                    internal nint Handle => 0;

                    internal bool IsUpdating { get; set; }
                }
            }
            """;

        private static readonly string[] _drawn = ["LoomPresenter.cs", "LoomThemeColor.cs"];

        private static readonly CSharpParseOptions _parsing = new(LanguageVersion.CSharp14);

        private static readonly MetadataReference[] _references = ((string)AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES"))
            .Split(Path.PathSeparator).Where(x => Path.GetFileName(x).StartsWith("System.")).Select(x => MetadataReference.CreateFromFile(x)).ToArray();

        public string Name { get; } = name;

        public string[] Writes { get; init; } = [];

        public string[] Lacks { get; init; } = [];

        public string Library { get; init; }

        public string Run(string compiler, string runtime)
        {
            var folder = Directory.CreateTempSubdirectory("loom").FullName;
            try
            {
                var found = Generate(compiler, runtime, folder, out var text).ToList();
                var missing = Writes.Where(x => !text.Contains(x)).ToList();
                if (missing.Count > 0)
                {
                    return $"  the page's code has none of\n    {string.Join("\n    ", missing)}\n  it is\n{text}";
                }

                var extra = Lacks.Where(text.Contains).ToList();
                if (extra.Count > 0)
                {
                    return $"  the page's code has\n    {string.Join("\n    ", extra)}\n  it is\n{text}";
                }

                return found.SequenceEqual(expected) ? null : $"  expected\n    {string.Join("\n    ", expected)}\n  found\n    {string.Join("\n    ", found)}";
            }
            finally
            {
                Directory.Delete(folder, true);
            }
        }

        private IEnumerable<string> Generate(string compiler, string runtime, string folder, out string text)
        {
            text = string.Empty;
            var path = Path.Combine(folder, "Page.loom");
            File.WriteAllText(path, page);

            using var process = Process.Start(new ProcessStartInfo(compiler, ["--contract", "--root", folder, "--out", folder, path]) { RedirectStandardError = true });
            var said = process.StandardError.ReadToEnd();
            process.WaitForExit();
            if (process.ExitCode != 0)
            {
                return [said];
            }

            const string strings = "<resources><string name=\"Known\">Known</string><string name=\"Chats_one\">1</string><string name=\"Chats_other\">n</string></resources>";
            var files = new Dictionary<AdditionalText, (string, string)>
            {
                [new TextFile("Page.contract", File.ReadAllText(Path.Combine(folder, "Page.contract")))] = ("build_metadata.AdditionalFiles.LoomPage", "Page.loom"),
                [new TextFile("Strings.xml", strings)] = ("build_metadata.AdditionalFiles.LoomStrings", "true")
            };

            var tree = CSharpSyntaxTree.ParseText(Base + code, _parsing, Path.Combine(folder, "Page.loom.cs"));
            var options = new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, allowUnsafe: true, nullableContextOptions: NullableContextOptions.Enable);
            var compilation = CSharpCompilation.Create("Page", [tree, .. Runtime(runtime)], _references.Concat(Built()), options);
            var driver = CSharpGeneratorDriver.Create([new PageGenerator().AsSourceGenerator()], files.Keys, _parsing, new Options(files));

            var result = driver.RunGeneratorsAndUpdateCompilation(compilation, out var compiled, out _).GetRunResult();
            text = string.Concat(result.GeneratedTrees.Select(x => x.ToString()));
            var generated = result.GeneratedTrees.ToHashSet();
            var warned = compiled.GetDiagnostics().Where(x => x.Severity >= DiagnosticSeverity.Warning && generated.Contains(x.Location.SourceTree));
            return result.Diagnostics.OrderBy(x => x.Location.GetLineSpan().StartLinePosition).Concat(warned.OrderBy(x => x.Location.GetLineSpan().StartLinePosition)).Select(Said);
        }

        private static string Said(Diagnostic diagnostic)
        {
            var at = diagnostic.Location.GetLineSpan();
            var said = $"{Path.GetFileName(at.Path)}({at.StartLinePosition.Line + 1},{at.StartLinePosition.Character + 1}) {diagnostic.Id}: {diagnostic.GetMessage()}";
            return diagnostic.Location.SourceTree is { } tree && tree.FilePath.EndsWith(".g.cs") ? $"{said}\n      {tree.GetText().Lines[at.StartLinePosition.Line].ToString().Trim()}" : said;
        }

        private static IEnumerable<SyntaxTree> Runtime(string folder)
        {
            yield return CSharpSyntaxTree.ParseText(Xaml, _parsing, "Xaml.cs");
            foreach (var file in Directory.GetFiles(folder, "*.cs").Concat(Directory.GetFiles(Path.Combine(folder, "Modern"), "*.cs")).Where(x => !_drawn.Contains(Path.GetFileName(x))))
            {
                yield return CSharpSyntaxTree.ParseText(File.ReadAllText(file), _parsing, file);
            }
        }

        private IEnumerable<MetadataReference> Built()
        {
            if (Library == null)
            {
                yield break;
            }

            var library = CSharpCompilation.Create("Library", [CSharpSyntaxTree.ParseText(Library)], _references, new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary));
            using var image = new MemoryStream();
            var built = library.Emit(image);
            if (!built.Success)
            {
                throw new InvalidOperationException(string.Join("\n", built.Diagnostics));
            }

            yield return MetadataReference.CreateFromImage(image.ToArray());
        }

        private sealed class TextFile(string path, string text) : AdditionalText
        {
            public override string Path => path;

            public override SourceText GetText(CancellationToken token) => SourceText.From(text);
        }

        private sealed class Options(Dictionary<AdditionalText, (string Name, string Value)> files) : AnalyzerConfigOptionsProvider
        {
            public override AnalyzerConfigOptions GlobalOptions => new Values(default);

            public override AnalyzerConfigOptions GetOptions(SyntaxTree tree) => new Values(default);

            public override AnalyzerConfigOptions GetOptions(AdditionalText file) => new Values(files[file]);
        }

        private sealed class Values((string Name, string Value) pair) : AnalyzerConfigOptions
        {
            public override bool TryGetValue(string key, out string value)
            {
                value = key == pair.Name ? pair.Value : null;
                return value != null;
            }
        }
    }
}
