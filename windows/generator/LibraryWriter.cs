using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;

namespace Loom.Generator
{
    internal sealed class LibraryWriter(Maker maker, Defaults defaults, string name, string page) : Code(defaults)
    {
        private readonly string _interface = "I" + name;

        public List<Mistake> Mistakes { get; } = new();

        public string Write(IReadOnlyList<Function> functions)
        {
            var calls = functions.Select(CallOf).Where(x => x != null).ToList();

            foreach (var (one, first) in Names.Twins(calls, x => $"{x.Name}({string.Join(", ", x.Types)})"))
            {
                Clash(one.Function, one.Function.Name, one.Name, $"the page's '{first.Function.Name}'");
            }

            var word = calls.All(x => x.IsPublic) ? "public" : "internal";
            Start(maker.Self.Space);
            Line($"{word} interface {_interface}");
            Open();
            for (int i = 0; i < calls.Count; i++)
            {
                if (i > 0)
                {
                    Line();
                }

                Line($"{calls[i].Result} {CSharp.Escape(calls[i].Name)}({string.Join(", ", calls[i].Takes)});");
            }
            Close();
            Line();

            Line($"{word} static class {name}Library");
            Open();
            Line($"public static void Implement(this global::Loom.LoomLibraries libraries, {_interface} app)");
            Open();
            foreach (var call in calls)
            {
                Line(call.Says);
            }
            Close();

            foreach (var call in calls.Where(x => Names.HidesObject(x.Name, x.Takes.Count)))
            {
                Clash(call.Function, call.Function.Name, call.Name, $"'object.{call.Name}'");
            }

            foreach (var fit in maker.Fits)
            {
                if (fit.Kind == FitKind.Enum)
                {
                    WriteEnum(fit);
                    WriteEnumRead(fit);
                }
                else if (fit.IsRead)
                {
                    WriteRead(fit);
                }
                else
                {
                    WriteFit(fit);
                }
            }

            return Finish();
        }

        private Call CallOf(Function function)
        {
            var result = function.Result == null ? null : maker.FitOf(function.Result, false);
            var fits = function.Parameters.Select(x => maker.FitOf(x.Type, true)).ToList();
            if (result == null && function.Result != null || fits.Contains(null))
            {
                Mistakes.Add(new Mistake(Mistake.StrangeFunction, page, function.Place, [function.Name]));
                return null;
            }

            foreach (var (one, first) in Names.Twins(function.Parameters, x => CSharp.Camel(CSharp.Pascal(x.Name))))
            {
                Clash(function, $"{function.Name}({one.Name})", CSharp.Camel(CSharp.Pascal(one.Name)), $"the page's '{first.Name}'");
            }

            var name = CSharp.Pascal(function.Name);
            var isPublic = fits.All(x => x.IsPublic) && (result?.IsPublic ?? true);
            Call New(string result, List<string> takes, string says) => new(function, isPublic, name, result, takes, says);
            var names = function.Parameters.Select(x => CSharp.Escape(CSharp.Camel(CSharp.Pascal(x.Name)))).ToList();
            var takes = fits.Select((x, i) => $"{x.Full} {names[i]}").ToList();
            var given = fits.Select((x, i) => x.HoldsList ? $"arguments.Whole({i}, static x => {Take(x, "x")})" : Take(x, $"arguments[{i}]")).ToList();
            var path = CSharp.Literal(function.Path);
            var called = $"app.{CSharp.Escape(name)}";

            switch (function.Kind)
            {
                case FunctionKind.Value:
                    return New(result.Full, takes, $"libraries.Implement({path}, arguments => {Give(result, $"{called}({string.Join(", ", given)})", "found")}{(Defaults.Empty(function.Result) is { } empty ? $", {empty}" : string.Empty)});");
                case FunctionKind.Action:
                    return New("void", takes, $"libraries.ImplementAction({path}, (arguments, call) => {called}({string.Join(", ", given)}));");
                case FunctionKind.Source:
                    takes.Add($"global::System.Action<{result.Full}> {Names.Free("push", names)}");
                    given.Add($"value => push({Give(result, "value", "found")})");
                    return New("global::System.Action?", takes, $"libraries.ImplementSource({path}, (arguments, call, push) => {called}({string.Join(", ", given)}));");
                case FunctionKind.Async:
                    takes.Add($"global::System.Threading.CancellationToken {Names.Free("token", names)}");
                    var before = given.Select((x, i) => $"var given{i} = {x}; ");
                    var after = string.Concat(given.Select((_, i) => $"given{i}, "));
                    var write = result == null ? string.Empty : $", value => {Give(result, "value", "found")}";
                    var task = result == null ? "global::System.Threading.Tasks.Task" : $"global::System.Threading.Tasks.Task<{result.Full}>";
                    return New(task, takes, $"libraries.ImplementAsync({path}, (arguments, call) => {{ {string.Concat(before)}call.Answer(token => {called}({after}token){write}); }});");
                default:
                    return null;
            }
        }

        private void Clash(Function function, string name, string member, string taken) => Mistakes.Add(new Mistake(Mistake.Clash, page, function.Place, [name, member, taken]));

        private void WriteEnum(Fit fit)
        {
            Line();
            Line($"private static global::Loom.LoomArgument Write{fit.Writer}({fit.Full} value) => value switch");
            Open();
            foreach (var (name, member) in fit.Cases)
            {
                Line($"{fit.Full}.{CSharp.Escape(member)} => {CSharp.Literal(name)},");
            }
            Line("_ => default(global::Loom.LoomArgument)");
            Close(";");
        }

        private void WriteFit(Fit fit)
        {
            Line();
            Line($"private static global::Loom.LoomArgument Write{fit.Writer}({fit.Full}? given)");
            Open();
            switch (fit.Kind)
            {
                case FitKind.List:
                    Line("var values = new global::Loom.LoomArgument[given?.Count ?? 0];");
                    Line("for (int i = 0; i < values.Length; i++)");
                    Open();
                    Line("var item = given![i];");
                    Line($"values[i] = {Give(fit.Inner, "item", "found")};");
                    Close();
                    Line();
                    Line("return global::Loom.LoomArgument.List(values);");
                    break;
                case FitKind.Dictionary:
                    Line("var count = 0;");
                    Line("var fields = new (string, global::Loom.LoomArgument)[given?.Count ?? 0];");
                    Line("foreach (var pair in given ?? new global::System.Collections.Generic.Dictionary<string, " + fit.Inner.Full + ">())");
                    Open();
                    Line("var item = pair.Value;");
                    Line($"fields[count++] = (pair.Key, {Give(fit.Inner, "item", "found")});");
                    Close();
                    Line();
                    Line("return global::Loom.LoomArgument.Record(fields);");
                    break;
                case FitKind.Union:
                    Line("switch (given)");
                    Open();
                    for (int i = 0; i < fit.Fields.Count; i++)
                    {
                        var one = fit.Fields[i];
                        Line($"case {fit.Full}.{CSharp.Escape(one.Member)}{(one.Fit == null ? string.Empty : " one")}:");
                        Line($"    return {(one.Fit == null ? CSharp.Literal(one.Name) : $"global::Loom.LoomArgument.Case({CSharp.Literal(fit.Shape.Name)}, {CSharp.Literal(one.Name)}, {Give(one.Fit, $"one.{fit.Holds}", $"found{i}")})")};");
                    }
                    Line("default:");
                    Line("    return default;");
                    Close();
                    break;
                case FitKind.Record:
                    Line("if (given is not { } item)");
                    Open();
                    Line("return default;");
                    Close();
                    Line();
                    Line("return global::Loom.LoomArgument.Record(");
                    for (int i = 0; i < fit.Fields.Count; i++)
                    {
                        var field = fit.Fields[i];
                        Line($"    ({CSharp.Literal(field.Name)}, {Give(field.Fit, field.Value, $"found{i}")}){(i + 1 < fit.Fields.Count ? "," : ");")}");
                    }
                    break;
            }
            Close();
        }

        private static string Give(Fit fit, string value, string local) => fit.Kind switch
        {
            FitKind.Nullable => $"({value} is {{ }} {local} ? {Give(fit.Inner, local, local + "_")} : default(global::Loom.LoomArgument))",
            FitKind.Maybe when fit.Inner.Kind is FitKind.List or FitKind.Dictionary => $"({value} is {{ }} {local} ? {Give(fit.Inner, local, local + "_")} : default(global::Loom.LoomArgument))",
            FitKind.Maybe => Give(fit.Inner, value, local),
            FitKind.Argument => value,
            FitKind.String when fit.IsColor => $"({value} is {fit.Some} {local} ? (global::Loom.LoomArgument){local} : default(global::Loom.LoomArgument))",
            FitKind.List or FitKind.Dictionary or FitKind.Record or FitKind.Union or FitKind.Enum => $"Write{fit.Writer}({value})",
            _ => $"(global::Loom.LoomArgument){value}"
        };

        private sealed class Call(Function function, bool isPublic, string name, string result, List<string> takes, string says)
        {
            public Function Function { get; } = function;

            public bool IsPublic { get; } = isPublic;

            public IEnumerable<string> Types { get; } = takes.Select(x => x.Substring(0, x.LastIndexOf(' ')));

            public string Name { get; } = name;

            public string Result { get; } = result;

            public List<string> Takes { get; } = takes;

            public string Says { get; } = says;
        }
    }
}
