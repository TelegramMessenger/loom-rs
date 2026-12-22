using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Text;

namespace Loom.Generator
{
    internal sealed class Matcher
    {
        private static readonly SymbolDisplayFormat _short = SymbolDisplayFormat.MinimallyQualifiedFormat;

        private readonly Compilation _compilation;
        private readonly INamedTypeSymbol _page;
        private readonly INamedTypeSymbol _model;
        private readonly INamedTypeSymbol[] _owners;
        private readonly Contract _contract;
        private readonly HashSet<string> _strings;
        private readonly Dictionary<string, Fit> _fits = new();
        private readonly HashSet<string> _writers = new();
        private readonly List<(Fit Fit, Shape Shape)> _rowEnums = new();

        public Matcher(Compilation compilation, INamedTypeSymbol page, INamedTypeSymbol model, Contract contract, HashSet<string> strings)
        {
            _compilation = compilation;
            _page = page;
            _model = model;
            _owners = SymbolEqualityComparer.Default.Equals(page, model) ? [page] : [page, model];
            _contract = contract;
            _strings = strings;
        }

        public List<Mistake> Mistakes { get; } = new();

        public List<StateMatch> States { get; } = new();

        public List<EventMatch> Events { get; } = new();

        public List<Handler> Handlers => _contract.Handlers;

        public IEnumerable<Fit> Fits => _fits.Values;

        public INamedTypeSymbol Page => _page;

        public INamedTypeSymbol Model => _model;

        public bool IsOwnModel => _owners.Length == 1;

        public void Match()
        {
            foreach (var state in _contract.States)
            {
                MatchState(state);
            }

            foreach (var e in _contract.Events)
            {
                MatchEvent(e);
            }

            foreach (var (fit, shape) in _rowEnums)
            {
                var mapped = _fits.Values.FirstOrDefault(x => x.Kind == FitKind.Enum && x.Loom == shape.Name && x.Type != null) ?? MadeEnum(shape);
                fit.Writer = mapped.Writer;
                fit.Named = mapped.Named ?? CSharp.Exact(mapped.Type);
            }

            if (_strings != null)
            {
                foreach (var text in _contract.Strings)
                {
                    if (!_strings.Contains(text.Key) && !_strings.Contains(text.Key + "_other"))
                    {
                        Tell(Mistake.NoString, text.Place, text.Key);
                    }
                }
            }
        }

        private void MatchState(State state)
        {
            var name = CSharp.Pascal(state.Name);
            var property = Property(name, out var owner);
            if (property == null)
            {
                if (!state.ChangedByPage)
                {
                    Tell(Mistake.NoProperty, state.Place, _model.Name, name, state.Name);
                }

                return;
            }

            if (IsUnknown(state.Type) && !IsRaw(property.Type))
            {
                Tell(Mistake.UnknownType, state.Place, state.Name, Example(property.Type));
                return;
            }

            var fit = FitOf(state.Type, property.Type);
            if (fit == null)
            {
                Tell(Mistake.WrongType, state.Place, $"{owner.Name}.{name}", property.Type.ToDisplayString(_short), state.Name, state.Type.Name);
                return;
            }

            if (state.ChangedByPage && (property.SetMethod == null || property.SetMethod.IsInitOnly || !_compilation.IsSymbolAccessibleWithin(property.SetMethod, _page)))
            {
                Tell(Mistake.NoSetter, state.Place, $"{owner.Name}.{name}", state.Name);
                return;
            }

            if (state.ChangedByPage && !CanRead(fit))
            {
                Tell(Mistake.OnlyGiven, state.Place, state.Name, state.Type.Name);
                return;
            }

            if (state.ChangedByPage && CanBeAbsent(fit) && TakesNoNone(property, property.Type))
            {
                Warn(property, state.Place, $"{owner.Name}.{name}", property.Type);
                fit.IsSure = true;
            }

            States.Add(new StateMatch(state.Name, name, Reach(owner, name), fit, state.ChangedByPage, !state.ChangedByPage && fit.Kind == FitKind.List && Reports(property.Type)));
        }

        private void MatchEvent(Event e)
        {
            var name = CSharp.Pascal(e.Name);
            var sent = string.Join(", ", e.Arguments.Select(x => x.Name));
            var named = false;

            foreach (var owner in _owners)
            {
                foreach (var method in Members<IMethodSymbol>(owner, name))
                {
                    if (method.IsGenericMethod || method.MethodKind != MethodKind.Ordinary)
                    {
                        continue;
                    }

                    named = true;

                    if (method.Parameters.Length < e.Arguments.Count || method.Parameters.Skip(e.Arguments.Count).Any(x => !x.IsOptional))
                    {
                        continue;
                    }

                    var fits = e.Arguments.Select((x, i) => FitOf(x, method.Parameters[i].Type, true)).ToList();
                    if (fits.All(x => x != null && CanRead(x)))
                    {
                        for (int i = 0; i < fits.Count; i++)
                        {
                            var parameter = method.Parameters[i];
                            if (CanBeAbsent(fits[i]) && TakesNoNone(parameter, parameter.Type))
                            {
                                Warn(parameter, e.Place, $"{owner.Name}.{name}({parameter.Name})", parameter.Type);
                                fits[i].IsSure = true;
                            }
                        }

                        Events.Add(new EventMatch(e.Name, Reach(owner, name), fits, !method.ReturnsVoid));
                        return;
                    }
                }
            }

            if (named && e.Arguments.Any(IsUnknown))
            {
                Tell(Mistake.UnknownArgument, e.Place, e.Name);
            }
            else if (named)
            {
                Tell(Mistake.WrongArguments, e.Place, name, e.Name, sent);
            }
            else
            {
                Tell(Mistake.NoMethod, e.Place, _model.Name, $"{name}({sent})", e.Name);
            }
        }

        private Fit FitOf(LoomType loom, ITypeSymbol type, bool isRead = false)
        {
            if (IsRaw(type))
            {
                return new Fit(FitKind.Raw, type);
            }

            var isOptional = loom.Kind == LoomKind.Optional;
            if (isOptional)
            {
                loom = loom.Inner;
            }

            if (type is INamedTypeSymbol { OriginalDefinition.SpecialType: SpecialType.System_Nullable_T } nullable)
            {
                if (!isOptional)
                {
                    return null;
                }

                var inner = FitOf(loom, nullable.TypeArguments[0], isRead);
                return inner == null ? null : new Fit(FitKind.Nullable, type) { Inner = inner };
            }

            switch (loom.Kind)
            {
                case LoomKind.Bool:
                    return type.SpecialType == SpecialType.System_Boolean ? new Fit(FitKind.Bool, type) : null;
                case LoomKind.Int:
                    return CSharp.IsInteger(type) ? new Fit(FitKind.Int, type) : isRead && CSharp.IsReal(type) ? new Fit(FitKind.Double, type) : null;
                case LoomKind.Double:
                    return CSharp.IsReal(type) ? new Fit(FitKind.Double, type) : !isRead && CSharp.IsInteger(type) ? new Fit(FitKind.Int, type) : null;
                case LoomKind.String:
                    return type.SpecialType == SpecialType.System_String ? new Fit(FitKind.String, type) { IsOptional = isOptional } : null;
                case LoomKind.List:
                case LoomKind.Dictionary:
                case LoomKind.Declared:
                    return Compound(loom, type, isRead);
                default:
                    return null;
            }
        }

        private Fit Compound(LoomType loom, ITypeSymbol type, bool isRead)
        {
            var key = $"{loom.Name} {CSharp.Exact(type)}";
            if (_fits.TryGetValue(key, out var fit))
            {
                return fit;
            }

            if (loom.Kind == LoomKind.List)
            {
                fit = ListOf(loom, type, isRead);
            }
            else if (loom.Kind == LoomKind.Dictionary)
            {
                fit = DictionaryOf(loom, type, isRead);
            }
            else if (!_contract.Types.TryGetValue(loom.Name, out var shape))
            {
                return null;
            }
            else if (shape.Cases != null)
            {
                fit = EnumOf(shape, type);
            }
            else if (!isRead && type.TypeKind is TypeKind.Class or TypeKind.Struct or TypeKind.Interface && type.SpecialType == SpecialType.None)
            {
                return RecordOf(shape, type, key);
            }

            if (fit != null)
            {
                Keep(key, fit, loom);
            }

            return fit;
        }

        private void Keep(string key, Fit fit, LoomType loom)
        {
            var name = NameOf(loom);
            var writer = name;
            for (int i = 2; !_writers.Add(writer); i++)
            {
                writer = name + i;
            }

            fit.Writer = writer;
            fit.Loom = loom.Name;
            _fits[key] = fit;
        }

        private static string NameOf(LoomType loom) => loom.Kind switch
        {
            LoomKind.List => NameOf(loom.Inner) + "List",
            LoomKind.Dictionary => NameOf(loom.Inner) + "Dictionary",
            LoomKind.Optional => NameOf(loom.Inner),
            _ => CSharp.Pascal(loom.Name)
        };

        private Fit ListOf(LoomType loom, ITypeSymbol type, bool isRead)
        {
            if (isRead || ElementOf(type, out var count) is not ITypeSymbol element)
            {
                return null;
            }

            var inner = FitOf(loom.Inner, element);
            return inner == null ? null : new Fit(FitKind.List, type) { Inner = inner, Count = count };
        }

        private Fit DictionaryOf(LoomType loom, ITypeSymbol type, bool isRead)
        {
            var pairs = type.AllInterfaces.Concat(type is INamedTypeSymbol named ? [named] : [])
                .FirstOrDefault(x => x.Name is "IReadOnlyDictionary" or "IDictionary" && x.TypeArguments.Length == 2);

            if (isRead || pairs == null || pairs.TypeArguments[0].SpecialType != SpecialType.System_String)
            {
                return null;
            }

            var inner = FitOf(loom.Inner, pairs.TypeArguments[1]);
            return inner == null ? null : new Fit(FitKind.Dictionary, type) { Inner = inner };
        }

        private Fit EnumOf(Shape shape, ITypeSymbol type)
        {
            if (type.TypeKind != TypeKind.Enum || shape.Cases.Any(x => x.Type != null))
            {
                return null;
            }

            var members = type.GetMembers().OfType<IFieldSymbol>().Where(x => x.HasConstantValue).Select(x => x.Name).ToList();
            var cases = shape.Cases.Select(x => (x.Name, CSharp.Pascal(x.Name))).ToList();
            var missing = members.Except(cases.Select(x => x.Item2)).Select(x => $"'{x}' is only in C#")
                .Concat(cases.Where(x => !members.Contains(x.Item2)).Select(x => $"'{x.Name}' is only in the page")).ToList();

            if (missing.Count > 0)
            {
                Tell(Mistake.OtherCases, shape.Place, type.Name, shape.Name, string.Join(", ", missing));
                cases.RemoveAll(x => !members.Contains(x.Item2));
            }

            return cases.Count > 0 ? new Fit(FitKind.Enum, type) { Cases = cases } : null;
        }

        private Fit RecordOf(Shape shape, ITypeSymbol type, string key)
        {
            var fit = new Fit(FitKind.Record, type) { Fields = new List<FieldFit>() };
            Keep(key, fit, new LoomType(LoomKind.Declared, shape.Name));

            var row = CSharp.Pascal(shape.Name) + "Row";
            var writes = Members<IMethodSymbol>(_page, "Write").Where(x => x.Parameters.Length == 2 && x.Parameters[1].Type.Name == row).ToList();
            if (writes.Count > 0)
            {
                WrittenBy(writes, shape, type, fit, row);
                return fit;
            }

            foreach (var field in shape.Fields)
            {
                var name = CSharp.Pascal(field.Name);
                var own = Members<IMethodSymbol>(_page, name).FirstOrDefault(x => x.Parameters.Length == 1 && !x.ReturnsVoid && _compilation.HasImplicitConversion(type, x.Parameters[0].Type));
                var property = own == null ? Members<IPropertySymbol>(type, name).FirstOrDefault(x => x.GetMethod != null && x.Parameters.Length == 0) : null;
                var found = own?.ReturnType ?? property?.Type;

                if (found == null)
                {
                    Tell(Mistake.NoField, shape.Place, type.Name, name, shape.Name, field.Name);
                    continue;
                }

                var value = FitOf(field.Type, found);
                if (value == null)
                {
                    var owner = own == null ? type.Name : _page.Name;
                    Tell(IsUnknown(field.Type) ? Mistake.UnknownType : Mistake.WrongType, shape.Place, IsUnknown(field.Type)
                        ? [$"{shape.Name}.{field.Name}", Example(found)]
                        : [$"{owner}.{name}", found.ToDisplayString(_short), $"{shape.Name}.{field.Name}", field.Type.Name]);
                    continue;
                }

                fit.Fields.Add(new FieldFit(field.Name, own == null ? $"item.{CSharp.Escape(name)}" : $"{CSharp.Escape(name)}(item)", value));
            }

            return fit;
        }

        private void WrittenBy(List<IMethodSymbol> writes, Shape shape, ITypeSymbol type, Fit fit, string row)
        {
            fit.Row = row;
            var write = writes.FirstOrDefault(x => x.Parameters[0].RefKind is RefKind.None or RefKind.In && _compilation.HasImplicitConversion(type, x.Parameters[0].Type));
            fit.IsWritten = write != null && write.ReturnsVoid && !write.IsGenericMethod && write.Parameters[1].RefKind == RefKind.Ref;
            if (!fit.IsWritten)
            {
                Tell(Mistake.WrongWrite, shape.Place, (write ?? writes[0]).ToDisplayString(_short), shape.Name, $"void Write({type.ToDisplayString(_short)} item, ref {row} row)");
            }

            foreach (var field in shape.Fields)
            {
                var value = RowField(field.Type);
                if (value == null)
                {
                    Tell(Mistake.RowField, shape.Place, $"{shape.Name}.{field.Name}", field.Type.Name);
                    continue;
                }

                fit.Fields.Add(new FieldFit(field.Name, $"row.{CSharp.Escape(CSharp.Pascal(field.Name))}", value));
            }
        }

        private Fit RowField(LoomType loom)
        {
            var isOptional = loom.Kind == LoomKind.Optional;
            var inner = isOptional ? loom.Inner : loom;
            var fit = inner.Kind switch
            {
                LoomKind.Bool => new Fit(FitKind.Bool, null),
                LoomKind.Int => new Fit(FitKind.Int, null),
                LoomKind.Double => new Fit(FitKind.Double, null),
                LoomKind.String => new Fit(FitKind.String, null) { IsOptional = isOptional },
                LoomKind.Declared when _contract.Types.TryGetValue(inner.Name, out var shape) && shape.Cases != null && shape.Cases.All(x => x.Type == null) => RowEnum(shape),
                _ => null
            };

            return fit == null || !isOptional || fit.Kind == FitKind.String ? fit : new Fit(FitKind.Nullable, null) { Inner = fit };
        }

        private Fit RowEnum(Shape shape)
        {
            var fit = new Fit(FitKind.Enum, null);
            _rowEnums.Add((fit, shape));
            return fit;
        }

        private Fit MadeEnum(Shape shape)
        {
            var key = $"{shape.Name} made";
            if (_fits.TryGetValue(key, out var made))
            {
                return made;
            }

            made = new Fit(FitKind.Enum, null) { Cases = shape.Cases.Select(x => (x.Name, CSharp.Pascal(x.Name))).ToList(), Named = $"{CSharp.Exact(_page)}.{CSharp.Pascal(shape.Name)}" };
            Keep(key, made, new LoomType(LoomKind.Declared, shape.Name));
            return made;
        }

        private IPropertySymbol Property(string name, out INamedTypeSymbol owner)
        {
            foreach (var type in _owners)
            {
                var found = Members<IPropertySymbol>(type, name).FirstOrDefault(x => x.Parameters.Length == 0 && x.GetMethod != null);
                if (found != null)
                {
                    owner = type;
                    return found;
                }
            }

            owner = null;
            return null;
        }

        private IEnumerable<T> Members<T>(ITypeSymbol type, string name) where T : class, ISymbol
        {
            var types = new List<ITypeSymbol>();
            for (var t = type; t != null && t.SpecialType != SpecialType.System_Object && !IsView(t); t = t.BaseType)
            {
                types.Add(t);
            }

            if (type.TypeKind == TypeKind.Interface)
            {
                types.AddRange(type.AllInterfaces);
            }

            return types.SelectMany(x => x.GetMembers(name)).OfType<T>().Where(x => _compilation.IsSymbolAccessibleWithin(x, _page));
        }

        private ITypeSymbol ElementOf(ITypeSymbol type, out string count)
        {
            count = "Length";
            if (type is IArrayTypeSymbol { Rank: 1 } array)
            {
                return array.ElementType;
            }

            count = "Count";
            var lists = type.AllInterfaces.Concat(type is INamedTypeSymbol named ? [named] : []).Where(x => x.Name is "IReadOnlyList" or "IList" && x.TypeArguments.Length == 1).ToList();
            var indexer = Members<IPropertySymbol>(type, "this[]").FirstOrDefault(x => x.Parameters.Length == 1 && x.Parameters[0].Type.SpecialType == SpecialType.System_Int32);
            return lists.Count == 0 ? null : indexer?.Type ?? lists[0].TypeArguments[0];
        }

        private static bool CanRead(Fit fit) => fit.Kind switch
        {
            FitKind.Nullable => CanRead(fit.Inner),
            FitKind.List or FitKind.Dictionary or FitKind.Record => false,
            _ => true
        };

        private static bool CanBeAbsent(Fit fit) => fit.Kind == FitKind.String && fit.IsOptional;

        private static bool TakesNoNone(ISymbol member, ITypeSymbol type) => type.NullableAnnotation == NullableAnnotation.NotAnnotated && !type.IsValueType
            && !member.GetAttributes().Any(x => x.AttributeClass?.Name == "AllowNullAttribute" && x.AttributeClass.ContainingNamespace?.ToDisplayString() == "System.Diagnostics.CodeAnalysis");

        private static bool IsUnknown(LoomType type) => type.Kind == LoomKind.Unknown || type.Inner != null && IsUnknown(type.Inner);

        private static bool IsRaw(ITypeSymbol type) => type.Name == "LoomValue" && type.ContainingNamespace?.ToDisplayString() == "Loom";

        private static bool IsView(ITypeSymbol type) => type.Name == "LoomView" && type.ContainingNamespace?.ToDisplayString() == "Loom";

        private static bool Reports(ITypeSymbol type) => type.Name == "INotifyCollectionChanged" || type.AllInterfaces.Any(x => x.Name == "INotifyCollectionChanged");

        private string Reach(INamedTypeSymbol owner, string name) => SymbolEqualityComparer.Default.Equals(owner, _page) ? CSharp.Escape(name) : $"ViewModel.{CSharp.Escape(name)}";

        private string Example(ITypeSymbol type)
        {
            if (type is INamedTypeSymbol { OriginalDefinition.SpecialType: SpecialType.System_Nullable_T } nullable)
            {
                return Example(nullable.TypeArguments[0]) + "?";
            }

            return type.SpecialType == SpecialType.System_Boolean ? "bool"
                : type.SpecialType == SpecialType.System_String ? "string"
                : CSharp.IsInteger(type) ? "int"
                : CSharp.IsReal(type) ? "double"
                : ElementOf(type, out _) is ITypeSymbol element ? $"[{Example(element)}]"
                : type.Name;
        }

        private void Tell(DiagnosticDescriptor what, Place place, params object[] arguments) => Mistakes.Add(new Mistake(what, _contract.Page, place, arguments));

        private void Warn(ISymbol member, Place place, string name, ITypeSymbol type)
        {
            var at = member.Locations.FirstOrDefault(x => x.IsInSource);
            Mistakes.Add(new Mistake(Mistake.CanBeAbsent, _contract.Page, place, [name, type.ToDisplayString(_short)], at));
        }
    }

    internal sealed class StateMatch(string state, string name, string value, Fit fit, bool isWatched, bool isLong)
    {
        public string State { get; } = state;

        public string Name { get; } = name;

        public string Value { get; } = value;

        public Fit Fit { get; } = fit;

        public bool IsWatched { get; } = isWatched;

        public bool IsLong { get; } = isLong;
    }

    internal sealed class EventMatch(string name, string method, List<Fit> arguments, bool returns)
    {
        public string Name { get; } = name;

        public string Method { get; } = method;

        public List<Fit> Arguments { get; } = arguments;

        public bool Returns { get; } = returns;
    }

    internal sealed class Mistake(DiagnosticDescriptor what, string page, Place place, object[] arguments, Location at = null)
    {
        public static readonly DiagnosticDescriptor NoProperty = Error("LOOM0001", "'{0}' has no property '{1}', for the page's state '{2}'");
        public static readonly DiagnosticDescriptor NoMethod = Error("LOOM0002", "'{0}' has no method '{1}', for the page's event '{2}'");
        public static readonly DiagnosticDescriptor NoField = Error("LOOM0003", "'{0}' has no property '{1}', for '{2}.{3}' of the page");
        public static readonly DiagnosticDescriptor WrongType = Error("LOOM0004", "'{0}' is '{1}', and the page's '{2}' is '{3}'");
        public static readonly DiagnosticDescriptor WrongArguments = Error("LOOM0005", "No method '{0}' takes what the page's event '{1}' sends: ({2})");
        public static readonly DiagnosticDescriptor UnknownType = Error("LOOM0006", "The type of '{0}' isn't known. Write it in the page, as in '{0}: {1}'");
        public static readonly DiagnosticDescriptor UnknownArgument = Error("LOOM0007", "The type of something that the event '{0}' sends isn't known. Write the type of the state it comes from in the page, or take it as a 'LoomValue'");
        public static readonly DiagnosticDescriptor NoSetter = Error("LOOM0008", "'{0}' can't be set, and the page changes its state '{1}'");
        public static readonly DiagnosticDescriptor OnlyGiven = Error("LOOM0009", "The page changes its state '{0}', and '{1}' can't be given back to C#");
        public static readonly DiagnosticDescriptor NoString = Error("LOOM0010", "There is no string '{0}'");
        public static readonly DiagnosticDescriptor NoPage = Error("LOOM0011", "There is no page '{0}' beside this file, or it isn't a LoomPage item of the project");
        public static readonly DiagnosticDescriptor WrongClass = Error("LOOM0012", "'{0}' has to be a partial class that inherits LoomView or LoomView<T>, and not be inside another class");
        public static readonly DiagnosticDescriptor WrongContract = Error("LOOM0013", "The contract of '{0}' can't be read: {1}");
        public static readonly DiagnosticDescriptor OtherCases = Error("LOOM0014", "'{0}' and the page's '{1}' have different cases: {2}");
        public static readonly DiagnosticDescriptor WrongWrite = Error("LOOM0015", "'{0}' can't write a '{1}' of the page: it has to be '{2}'");
        public static readonly DiagnosticDescriptor RowField = Error("LOOM0016", "'{0}' is '{1}', and a row that 'Write' fills holds only bool, int, double, string and enum fields, or optional ones");
        public static readonly DiagnosticDescriptor CanBeAbsent = Warning("LOOM0017", "'{0}' can be absent: make it '{1}?'");

        public Diagnostic ToDiagnostic()
        {
            var line = new LinePosition(Math.Max(place.Line - 1, 0), Math.Max(place.Column - 1, 0));
            return Diagnostic.Create(what, at ?? Location.Create(page, default, new LinePositionSpan(line, line)), arguments);
        }

        private static DiagnosticDescriptor Error(string id, string text) => new(id, "Loom", text, "Loom", DiagnosticSeverity.Error, true);

        private static DiagnosticDescriptor Warning(string id, string text) => new(id, "Loom", text, "Loom", DiagnosticSeverity.Warning, true);
    }
}
