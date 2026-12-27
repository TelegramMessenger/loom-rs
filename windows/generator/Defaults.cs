using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Loom.Generator
{
    internal sealed class Defaults(IReadOnlyDictionary<string, Shape> types)
    {
        private const string None = "default(global::Loom.LoomArgument)";

        public string Argument(LoomType loom, object value)
        {
            var shape = loom.Kind == LoomKind.Declared && types.TryGetValue(loom.Key, out var found) ? found : null;
            switch (value)
            {
                case null:
                    return None;
                case bool or long or double:
                    return $"(global::Loom.LoomArgument){Number(value)}";
                case string when loom.Kind == LoomKind.Double:
                    return null;
                case string text:
                    return $"(global::Loom.LoomArgument){CSharp.Literal(text)}";
                case List<object> or Dictionary<string, object> when loom.Kind == LoomKind.Any:
                    return loom.Options.Select(x => Argument(x, value)).FirstOrDefault(x => x != null);
                case List<object> items when loom.Kind == LoomKind.List:
                    return Join("global::Loom.LoomArgument.List(", items.Select(x => Argument(loom.Inner, x)));
                case Dictionary<string, object> pairs when loom.Kind == LoomKind.Optional:
                    return Argument(loom.Inner, pairs);
                case List<object> when loom.Kind == LoomKind.Optional:
                    return Argument(loom.Inner, value);
                case Dictionary<string, object> pairs when loom.Kind == LoomKind.Dictionary:
                    return Record(pairs.Select(x => (x.Key, Argument(loom.Inner, x.Value))));
                case Dictionary<string, object> pairs when pairs.TryGetValue("app", out var name) && shape == null:
                    return $"(global::Loom.LoomArgument){CSharp.Literal((string)name)}";
                case Dictionary<string, object> pairs when shape?.Cases != null:
                    return Case(shape, (string)pairs["case"], pairs.TryGetValue("holds", out var holds) ? holds : null);
                case Dictionary<string, object> pairs when shape != null:
                    return Record(shape.Fields.Select(x => (x.Name, pairs.TryGetValue(x.Name, out var given) ? Argument(x.Type, given) : x.HasDefault ? Argument(x.Type, x.Default) : null)));
                default:
                    return null;
            }
        }

        public string Empty(LoomType loom) => Empty(loom, []);

        public string Code(Fit fit, object value) => (fit.Kind, value) switch
        {
            (FitKind.Nullable or FitKind.Maybe, null) => "null",
            (FitKind.Argument, null) => "default",
            (FitKind.Argument, _) => Argument(fit.Of, value),
            (FitKind.String, null) => fit.IsOptional ? "null" : null,
            (FitKind.Nullable or FitKind.Maybe, _) => Code(fit.Inner, value),
            (FitKind.Bool, bool) or (FitKind.Int, long) or (FitKind.Double, double) => Number(value),
            (FitKind.Double, long whole) => Number((double)whole),
            (FitKind.String, string text) => CSharp.Literal(text),
            (FitKind.String, Dictionary<string, object> app) => app.TryGetValue("app", out var name) ? CSharp.Literal((string)name) : null,
            (FitKind.Enum, Dictionary<string, object> one) => fit.Cases.Where(x => x.Case == (string)one["case"]).Select(x => $"{fit.Full}.{CSharp.Escape(x.Member)}").FirstOrDefault(),
            (FitKind.List, List<object> items) => Listed(items.Select(x => Code(fit.Inner, x))),
            (FitKind.Dictionary, Dictionary<string, object> { Count: 0 }) => $"new global::System.Collections.Generic.Dictionary<string, {fit.Inner.Full}>()",
            (FitKind.Union, Dictionary<string, object> one) => Union(fit, one),
            _ => null
        };

        public static bool IsConstant(Fit fit) => fit.Kind is FitKind.Bool or FitKind.Int or FitKind.Double or FitKind.String or FitKind.Enum || fit.Kind == FitKind.Nullable && IsConstant(fit.Inner);

        private string Empty(LoomType loom, HashSet<string> within)
        {
            switch (loom.Kind)
            {
                case LoomKind.Bool:
                    return Argument(loom, false);
                case LoomKind.Int:
                    return Argument(loom, 0L);
                case LoomKind.Double:
                    return Argument(loom, 0d);
                case LoomKind.Date:
                    return "(global::Loom.LoomArgument)global::System.DateTimeOffset.UnixEpoch";
                case LoomKind.String when loom.Name == "string":
                    return Argument(loom, string.Empty);
                case LoomKind.List:
                    return "global::Loom.LoomArgument.List()";
                case LoomKind.Dictionary:
                    return "global::Loom.LoomArgument.Record()";
                case LoomKind.Declared when types.TryGetValue(loom.Key, out var shape) && within.Add(loom.Key):
                    var empty = shape.Cases == null ? Record(shape.Fields.Select(x => (x.Name, Empty(x.Type, within) ?? None))) : EmptyCase(shape, within);
                    within.Remove(loom.Key);
                    return empty;
                default:
                    return null;
            }
        }

        private string EmptyCase(Shape shape, HashSet<string> within)
        {
            var one = shape.Cases.FirstOrDefault(x => x.Type == null) ?? shape.Cases.FirstOrDefault(x => HasEmpty(x.Type, within)) ?? shape.Cases[0];
            return one.Type == null
                ? $"(global::Loom.LoomArgument){CSharp.Literal(one.Name)}"
                : $"global::Loom.LoomArgument.Case({CSharp.Literal(shape.Name)}, {CSharp.Literal(one.Name)}, {Empty(one.Type, within) ?? None})";
        }

        private bool HasEmpty(LoomType loom, HashSet<string> within)
        {
            if (loom.Kind != LoomKind.Declared || !types.TryGetValue(loom.Key, out var shape))
            {
                return true;
            }

            if (!within.Add(loom.Key))
            {
                return false;
            }

            var has = shape.Cases?.Any(x => x.Type == null || HasEmpty(x.Type, within)) ?? shape.Fields.All(x => HasEmpty(x.Type, within));
            within.Remove(loom.Key);
            return has;
        }

        private string Case(Shape shape, string name, object holds)
        {
            var one = shape.Cases.FirstOrDefault(x => x.Name == name);
            if (one?.Type == null)
            {
                return $"(global::Loom.LoomArgument){CSharp.Literal(name)}";
            }

            return Argument(one.Type, holds) is { } held ? $"global::Loom.LoomArgument.Case({CSharp.Literal(shape.Name)}, {CSharp.Literal(name)}, {held})" : null;
        }

        private string Union(Fit fit, Dictionary<string, object> one)
        {
            var made = fit.Fields.FirstOrDefault(x => x.Name == (string)one["case"]);
            var held = made?.Fit == null ? string.Empty : Code(made.Fit, one["holds"]);
            return made == null || held == null ? null : $"new {fit.Full}.{CSharp.Escape(made.Member)}({held})";
        }

        private static string Record(IEnumerable<(string Name, string Value)> fields)
        {
            return Join("global::Loom.LoomArgument.Record(", fields.Select(x => x.Value == null ? null : $"({CSharp.Literal(x.Name)}, {x.Value})"));
        }

        private static string Join(string start, IEnumerable<string> parts)
        {
            var all = parts.ToList();
            return all.Contains(null) ? null : $"{start}{string.Join(", ", all)})";
        }

        private static string Listed(IEnumerable<string> parts)
        {
            var all = parts.ToList();
            return all.Contains(null) ? null : $"[{string.Join(", ", all)}]";
        }

        private static string Number(object value) => value switch
        {
            bool flag => flag ? "true" : "false",
            long.MinValue => "long.MinValue",
            long whole => whole < 0 ? $"({whole.ToString(CultureInfo.InvariantCulture)}L)" : whole.ToString(CultureInfo.InvariantCulture) + "L",
            double number => number < 0 ? $"({number.ToString("R", CultureInfo.InvariantCulture)}d)" : number.ToString("R", CultureInfo.InvariantCulture) + "d",
            _ => null
        };
    }
}
