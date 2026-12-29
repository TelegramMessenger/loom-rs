using System;
using System.Collections.Generic;
using System.Collections.Immutable;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.Loader;
using System.Text.RegularExpressions;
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
            namespace Microsoft.UI.Composition
            {
                public sealed class CompositionGraphicsDevice;
            }

            namespace Microsoft.UI.Dispatching
            {
                public delegate void DispatcherQueueHandler();

                public sealed class DispatcherQueue
                {
                    public static DispatcherQueue? GetForCurrentThread() => null;

                    public bool HasThreadAccess => true;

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

                public enum LoomMaterialKind : uint { Acrylic }

                public struct LoomThemeColor;

                public struct LoomTextStyle;

                internal readonly unsafe ref struct LoomWrittenTheme(bool dark, global::System.ReadOnlySpan<LoomThemeColor> colors, global::System.ReadOnlySpan<LoomTextStyle> fonts, bool rightToLeft)
                {
                    public LoomEnvironment Environment => default;

                    public LoomPresenterMaterial* Materials => null;

                    public nuint MaterialCount => 0;

                    public void Dispose()
                    {
                    }
                }

                public sealed class LoomPresenter
                {
                    internal LoomWindow Window => null!;

                    internal nint Handle => 0;

                    internal bool IsClosing { get; set; }
                }
            }
            """;

        private static readonly string[] _drawn = ["LoomPresenter.cs", "LoomThemeColor.cs", "LoomWrittenTheme.cs"];

        private static readonly CSharpParseOptions _parsing = new(LanguageVersion.CSharp14);

        private static readonly MetadataReference[] _references = ((string)AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES"))
            .Split(Path.PathSeparator).Where(x => Path.GetFileName(x).StartsWith("System.")).Select(x => MetadataReference.CreateFromFile(x)).ToArray();

        public string Name { get; } = name;

        public string[] Writes { get; init; } = [];

        public string[] Lacks { get; init; } = [];

        public string Library { get; init; }

        public string Component { get; init; }

        public string Parts { get; init; }

        public string Second { get; init; }

        public (string Path, string Text)[] Others { get; init; } = [];

        public string Says { get; init; }

        public bool IsCached { get; init; }

        public bool IsWrong { get; init; }

        public string Run(string compiler, string runtime)
        {
            var folder = Directory.CreateTempSubdirectory("loom").FullName;
            try
            {
                var found = Generate(compiler, runtime, folder, out var text).ToList();
                var missing = Writes.Where(x => !text.Contains(x)).ToList();
                if (missing.Count > 0)
                {
                    return $"  the page's code has none of\n    {string.Join("\n    ", missing)}\n  it is\n{text}\n  found\n    {string.Join("\n    ", found)}";
                }

                var extra = Lacks.Where(text.Contains).ToList();
                if (extra.Count > 0)
                {
                    return $"  the page's code has\n    {string.Join("\n    ", extra)}\n  it is\n{text}";
                }

                if (found.SequenceEqual(expected) && Says != null && Says != Ran)
                {
                    return $"  expected\n    {Says}\n  and the code says\n    {Ran}\n  it is\n{text}";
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
            var isConverted = Component != null;
            File.WriteAllText(path, isConverted ? $"// converted\n{page}" : page);
            if (Parts != null)
            {
                Directory.CreateDirectory(Path.Combine(folder, "Shared"));
                File.WriteAllText(Path.Combine(folder, "Shared", "Parts.loom"), $"// converted\n{Parts}");
            }

            foreach (var (file, written) in Others)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Combine(folder, file)));
                File.WriteAllText(Path.Combine(folder, file), $"// converted\n{written}");
            }

            if (Compile(compiler, folder, path, Component) is { } said)
            {
                return [said];
            }

            if (Second != null)
            {
                var other = Path.Combine(folder, "Second.loom");
                File.WriteAllText(other, $"// converted\n{Second}");
                if (Compile(compiler, folder, other, "Second") is { } wrong)
                {
                    return [wrong];
                }
            }

            const string strings = "<resources><string name=\"Known\">Known</string><string name=\"Chats_one\">1</string><string name=\"Chats_other\">n</string></resources>";
            var files = new Dictionary<AdditionalText, (string, string)>
            {
                [new TextFile("Page.contract", File.ReadAllText(Path.Combine(folder, "Page.contract")))] = ("build_metadata.AdditionalFiles.LoomPage", "Page.loom"),
                [new TextFile("Strings.xml", strings)] = ("build_metadata.AdditionalFiles.LoomStrings", "true")
            };

            if (Second != null)
            {
                files[new TextFile("Second.contract", File.ReadAllText(Path.Combine(folder, "Second.contract")))] = ("build_metadata.AdditionalFiles.LoomPage", "Second.loom");
            }

            var tree = CSharpSyntaxTree.ParseText(Base + code, _parsing, Path.Combine(folder, "Page.loom.cs"));
            var options = new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, allowUnsafe: true, nullableContextOptions: NullableContextOptions.Enable);
            var compilation = CSharpCompilation.Create("Page", [tree, .. Runtime(runtime)], _references.Concat(Built()), options);
            var driver = CSharpGeneratorDriver.Create([new PageGenerator().AsSourceGenerator()], files.Keys, _parsing, new Options(files), new GeneratorDriverOptions(default, trackIncrementalGeneratorSteps: true));

            var ran = driver.RunGeneratorsAndUpdateCompilation(compilation, out var compiled, out _);
            var result = ran.GetRunResult();
            if (IsCached)
            {
                var typed = compilation.AddSyntaxTrees(CSharpSyntaxTree.ParseText("internal sealed class Typed;", _parsing, "Typed.cs"));
                var steps = ran.RunGenerators(typed).GetRunResult().Results[0].TrackedOutputSteps.SelectMany(x => x.Value).SelectMany(x => x.Outputs);
                if (steps.Any(x => x.Reason is not (IncrementalStepRunReason.Cached or IncrementalStepRunReason.Unchanged)))
                {
                    return ["the page is written again"];
                }
            }

            text = string.Concat(result.GeneratedTrees.Select(x => x.ToString()));
            var generated = result.GeneratedTrees.ToHashSet();
            var warned = compiled.GetDiagnostics().Where(x => !IsWrong && x.Severity >= DiagnosticSeverity.Warning && generated.Contains(x.Location.SourceTree));
            Ran = Says == null ? null : Run(compiled);
            return result.Diagnostics.Where(x => !x.IsSuppressed).OrderBy(x => x.Location.GetLineSpan().StartLinePosition).Concat(warned.OrderBy(x => x.Location.GetLineSpan().StartLinePosition)).Select(Said);
        }

        private string Ran { get; set; }

        private static string Compile(string compiler, string folder, string path, string component)
        {
            using var process = Process.Start(new ProcessStartInfo(compiler, ["--contract", .. component == null ? Array.Empty<string>() : ["--component", component], "--root", folder, "--out", folder, path]) { RedirectStandardError = true });
            var said = process.StandardError.ReadToEnd();
            process.WaitForExit();
            return process.ExitCode == 0 ? null : said;
        }

        private static string Run(Compilation compiled)
        {
            using var image = new MemoryStream();
            var built = compiled.Emit(image);
            if (!built.Success)
            {
                return string.Join("\n    ", built.Diagnostics.Where(x => x.Severity == DiagnosticSeverity.Error).Select(Said));
            }

            var context = new AssemblyLoadContext(null, true);
            try
            {
                image.Position = 0;
                return (string)context.LoadFromStream(image).GetType("Test").GetMethod("Run").Invoke(null, null);
            }
            catch (TargetInvocationException error)
            {
                return error.InnerException.ToString();
            }
            finally
            {
                context.Unload();
            }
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
                yield return CSharpSyntaxTree.ParseText(Regex.Replace(File.ReadAllText(file).Replace("[LibraryImport(", "[DllImport("), @"static partial (\w+) loom_", "static extern $1 loom_"), _parsing, file);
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
            public override AnalyzerConfigOptions GlobalOptions => new Values(("build_property.RootNamespace", "App"));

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
