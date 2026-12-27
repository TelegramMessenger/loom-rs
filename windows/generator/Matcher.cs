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
        private readonly Dictionary<string, ITypeSymbol> _known = new();
        private readonly Dictionary<string, string> _generated = new();
        private readonly Defaults _defaults;
        private readonly Maker _maker;
        private readonly List<(Fit Fit, Shape Shape)> _rowEnums = new();

        public Matcher(Compilation compilation, INamedTypeSymbol page, INamedTypeSymbol model, Contract contract, Maker maker, Defaults defaults, HashSet<string> strings)
        {
            _compilation = compilation;
            _page = page;
            _model = model;
            _owners = SymbolEqualityComparer.Default.Equals(page, model) ? [page] : [page, model];
            _contract = contract;
            _strings = strings;
            _maker = maker;
            _defaults = defaults;
        }

        public List<Mistake> Common { get; } = [];

        public List<Mistake> Mistakes { get; } = new();

        public List<StateMatch> States { get; } = new();

        public List<EventMatch> Events { get; } = new();

        public List<HandlerMatch> Handlers { get; } = new();

        public List<(string Name, string Value)> Constants { get; } = new();

        public IEnumerable<Fit> Fits => _maker.Fits;

        public IEnumerable<Fit> Made => _maker.Made.Where(x => x.Host.Full == _maker.Self.Full);

        public INamedTypeSymbol Page => _page;

        public INamedTypeSymbol Model => _model;

        public bool IsTyped => _contract.IsTyped;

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
                var mapped = _maker.Fits.FirstOrDefault(x => x.Kind == FitKind.Enum && x.Loom == shape.Key && x.Type != null) ?? _maker.FitOf(new LoomType(LoomKind.Declared, shape.Name, shape.Key), false);
                fit.Writer = mapped.Writer;
                fit.Named = mapped.Named;
                fit.Same = mapped;
            }

            foreach (var handler in _contract.Handlers)
            {
                MatchHandler(handler);
            }

            if (_contract.IsTyped)
            {
                FindClashes();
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

        private void FindClashes()
        {
            foreach (var (one, first) in Names.Twins(_contract.States, x => CSharp.Pascal(x.Name)))
            {
                Tell(Mistake.Clash, one.Place, one.Name, CSharp.Pascal(one.Name), $"the page's '{first.Name}'");
                States.RemoveAll(x => x.State == one.Name);
            }

            foreach (var (one, first) in Names.Twins(Handlers, x => $"{x.Method}({string.Join(", ", x.Types)})"))
            {
                Tell(Mistake.Clash, one.Place, one.Name, one.Method, $"the page's '{first.Name}'");
            }

            foreach (var handler in Handlers)
            {
                if (Names.Taken(_page, handler.Method, handler.Types) is { } taken)
                {
                    Tell(Mistake.Clash, handler.Place, handler.Name, handler.Method, $"'{taken.ContainingType.ToDisplayString(_short)}.{taken.Name}'");
                }

                foreach (var (one, first) in Names.Twins(handler.Parameters, x => x.Name))
                {
                    Tell(Mistake.Clash, handler.Place, $"{handler.Name}({one.Given})", one.Name, $"the page's '{first.Given}'");
                }
            }
        }

        public void KeepHolder()
        {
            foreach (var handler in Handlers.Where(x => x.Method == _maker.Self.Holder && Names.Taken(_page, x.Method, x.Types) == null))
            {
                Tell(Mistake.Clash, handler.Place, handler.Name, handler.Method, "the class for the page's types");
            }
        }

        private void MatchState(State state)
        {
            var name = CSharp.Pascal(state.Name);
            var property = Property(name, out var owner);
            if (property == null)
            {
                if (_contract.IsTyped && !state.IsNeeded && !state.ChangedByPage)
                {
                    Tell(Mistake.KeepsDefault, state.Place, _model.Name, name, state.Name);
                }
                else if (_contract.IsTyped || !state.ChangedByPage)
                {
                    Tell(Mistake.NoProperty, state.Place, _model.Name, name, What(state));
                }

                return;
            }

            if (IsUnknown(state.Type) && !IsRaw(property.Type))
            {
                Tell(Mistake.UnknownType, state.Place, state.Name, Example(property.Type));
                return;
            }

            var fit = FitOf(state.Type, property.Type);
            if (fit == null && IsStrange(state.Type))
            {
                Tell(Mistake.StrangeType, state.Place, state.Name, state.Type.Name);
                return;
            }

            if (fit == null)
            {
                Tell(Mistake.WrongType, state.Place, $"{owner.Name}.{name}", property.Type.ToDisplayString(_short), state.Name, state.Type.Name);
                return;
            }

            if (state.ChangedByPage && (property.SetMethod == null || property.SetMethod.IsInitOnly || !_compilation.IsSymbolAccessibleWithin(property.SetMethod, _page)))
            {
                Tell(Mistake.NoSetter, state.Place, $"{owner.Name}.{name}", What(state));
                return;
            }

            var taken = !state.ChangedByPage ? null : _contract.IsTyped ? FitOf(state.Type, property.Type, true) : fit;
            if (_contract.IsTyped && IsLoose(taken))
            {
                Tell(Mistake.Loose, state.Place, $"{owner.Name}.{name}");
                return;
            }

            if (state.ChangedByPage && (taken == null || !CanRead(taken)))
            {
                Tell(Mistake.OnlyGiven, state.Place, What(state), state.Type.Name);
                return;
            }

            if (state.ChangedByPage && CanBeAbsent(taken) && TakesNoNone(property, property.Type))
            {
                Warn(property, state.Place, $"{owner.Name}.{name}", property.Type);
                taken.IsSure = true;
            }

            var given = fit.Kind == FitKind.Maybe ? fit.Inner : fit;
            var isLong = !state.ChangedByPage && given.Kind == FitKind.List && Reports(property.Type);
            States.Add(new StateMatch(state.Name, name, Reach(owner, name), isLong ? given : fit, taken, state.ChangedByPage, isLong, given != fit));
        }

        private void MatchEvent(Event e)
        {
            var name = CSharp.Pascal(e.Name);
            var sent = string.Join(", ", e.Parameters.Select(x => x.Name == null ? x.Type.Name : $"{x.Name}: {x.Type.Name}"));
            var named = false;
            var loose = (string)null;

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
                        if (fits.FindIndex(KeepsLoose) is >= 0 and var at)
                        {
                            loose ??= $"{owner.Name}.{name}({method.Parameters[at].Name})";
                            continue;
                        }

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

            if (loose != null)
            {
                Tell(Mistake.Loose, e.Place, loose);
            }
            else if (named && e.Arguments.Any(IsUnknown))
            {
                Tell(Mistake.UnknownArgument, e.Place, e.Name);
            }
            else if (named && e.Parameters.FirstOrDefault(x => IsStrange(x.Type)) is { } strange)
            {
                Tell(Mistake.StrangeType, e.Place, $"{e.Name}({strange.Name})", strange.Type.Name);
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

        private void MatchHandler(Handler handler)
        {
            var given = new List<GivenMatch>();
            var isLast = true;
            for (int i = handler.Parameters.Count - 1; i >= 0; i--)
            {
                var parameter = handler.Parameters[i];
                var name = CSharp.Escape(CSharp.Camel(CSharp.Pascal(parameter.Name)));
                if (parameter.Type == null)
                {
                    given.Insert(0, new GivenMatch(parameter.Name, name, null, "global::Loom.LoomArgument", string.Empty, name));
                    continue;
                }

                var fit = _maker.FitOf(parameter.Type, false, Known);
                if (fit == null)
                {
                    Tell(Mistake.StrangeType, handler.Place, $"{handler.Name}({parameter.Name})", parameter.Type.Name);
                    return;
                }

                var first = parameter.HasDefault ? _defaults.Code(fit, parameter.Default) : null;
                if (first == null && !parameter.IsNeeded)
                {
                    Tell(Mistake.NoConstant, handler.Place, $"{handler.Name}({parameter.Name})");
                }

                isLast &= first != null;
                var isConstant = first is "null" or "default" || Defaults.IsConstant(fit);
                var type = isLast && !isConstant ? fit.Full.TrimEnd('?') + "?" : fit.Full;
                var ends = !isLast ? string.Empty : isConstant ? $" = {first}" : " = null";
                given.Insert(0, new GivenMatch(parameter.Name, name, fit, type, ends, isLast && !isConstant ? $"({name} ?? {first})" : name));
            }

            Handlers.Add(new HandlerMatch(handler.Name, given, handler.Place));
        }

        private Fit Known(LoomType loom) => _known.TryGetValue(loom.Key, out var type) ? FitOf(loom, type) : null;

        private Fit FitOf(LoomType loom, ITypeSymbol type, bool isRead = false)
        {
            if (IsRaw(type))
            {
                return new Fit(FitKind.Raw, type) { Named = CSharp.Exact(type) };
            }

            if (_contract.IsTyped && type.Name == "LoomArgument" && type.ContainingNamespace?.ToDisplayString() == "Loom")
            {
                return new Fit(FitKind.Argument, type) { Of = loom };
            }

            if (_contract.IsTyped && IsGenerated(loom, type))
            {
                var made = _maker.FitOf(loom, isRead);
                _generated[Shown(type)] = (made?.Inner ?? made)?.Full;
                return made;
            }

            if (loom.Kind == LoomKind.Any)
            {
                return isRead ? null : loom.Options.Select(x => FitOf(x, type)).FirstOrDefault(x => x != null);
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

            if (isOptional && _contract.IsTyped && !type.IsValueType && (loom.Kind == LoomKind.List || isRead && loom.Kind is LoomKind.Dictionary or LoomKind.Declared))
            {
                return FitOf(loom, type, isRead) is { } some ? new Fit(FitKind.Maybe, type) { Inner = some } : null;
            }

            switch (loom.Kind)
            {
                case LoomKind.Date:
                    return type.Name == "DateTimeOffset" && type.ContainingNamespace?.ToDisplayString() == "System" ? new Fit(FitKind.Date, type)
                        : CSharp.IsReal(type) ? new Fit(FitKind.Double, type)
                        : CSharp.IsInteger(type) ? new Fit(FitKind.Int, type) : null;
                case LoomKind.Bool:
                    return type.SpecialType == SpecialType.System_Boolean ? new Fit(FitKind.Bool, type) : null;
                case LoomKind.Int:
                    return CSharp.IsInteger(type) ? new Fit(FitKind.Int, type) : isRead && CSharp.IsReal(type) ? new Fit(FitKind.Double, type) : null;
                case LoomKind.Double:
                    return CSharp.IsReal(type) ? new Fit(FitKind.Double, type) : !isRead && CSharp.IsInteger(type) ? new Fit(FitKind.Int, type) : null;
                case LoomKind.String:
                    return type.SpecialType == SpecialType.System_String ? new Fit(FitKind.String, type) { IsOptional = isOptional, IsColor = isOptional && loom.IsColor } : null;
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
            if (isRead && !_contract.IsTyped && loom.Kind != LoomKind.Declared)
            {
                return null;
            }

            var shape = loom.Kind == LoomKind.Declared && _contract.Types.TryGetValue(loom.Key, out var found) ? found : null;
            var isTaken = isRead && shape?.Cases == null;
            var key = $"{loom.Key} {CSharp.Exact(type)}{(isTaken ? " read" : string.Empty)}";
            if (_maker.Has(key, out var fit))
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
            else if (shape == null)
            {
                return null;
            }
            else if (shape.Cases != null)
            {
                fit = EnumOf(shape, type);
            }
            else if (type.TypeKind is TypeKind.Class or TypeKind.Struct or TypeKind.Interface && type.SpecialType == SpecialType.None && (!isRead || _contract.IsTyped))
            {
                return isRead ? TakenOf(loom, shape, type, key) : RecordOf(loom, shape, type, key);
            }

            if (_maker.Has(key, out var held))
            {
                return held;
            }

            if (fit != null)
            {
                fit.IsRead = isTaken;
                Keep(key, fit, loom, type);
            }

            return fit;
        }

        private void Keep(string key, Fit fit, LoomType loom, ITypeSymbol type)
        {
            fit.Named = Exact(type);
            _maker.Keep(key, fit, loom);
            if (loom.Kind == LoomKind.Declared && !_known.ContainsKey(loom.Key))
            {
                _known[loom.Key] = type;
            }
        }

        private string Exact(ITypeSymbol type) => type switch
        {
            IErrorTypeSymbol when _generated.TryGetValue(Shown(type), out var name) => name,
            IArrayTypeSymbol array => $"{Absent(array.ElementType)}[]",
            INamedTypeSymbol { TypeArguments.Length: > 0, ContainingType: null, OriginalDefinition.SpecialType: not SpecialType.System_Nullable_T } named when named.TypeArguments.Any(IsMadeUp) => $"{named.WithNullableAnnotation(NullableAnnotation.NotAnnotated).ToDisplayString(CSharp.Bare)}<{string.Join(", ", named.TypeArguments.Select(Absent))}>",
            _ => CSharp.Exact(type)
        };

        private string Absent(ITypeSymbol type) => Exact(type) + (type is { IsValueType: false, NullableAnnotation: NullableAnnotation.Annotated } ? "?" : string.Empty);

        private static bool IsMadeUp(ITypeSymbol type) => type switch
        {
            IErrorTypeSymbol => true,
            IArrayTypeSymbol array => IsMadeUp(array.ElementType),
            INamedTypeSymbol named => named.TypeArguments.Any(IsMadeUp),
            _ => false
        };

        private static string Shown(ITypeSymbol type) => type.WithNullableAnnotation(NullableAnnotation.None).ToDisplayString();

        private Fit ListOf(LoomType loom, ITypeSymbol type, bool isRead)
        {
            if (ElementOf(type, out var count) is not ITypeSymbol element)
            {
                return null;
            }

            var isMade = isRead && type.TypeKind is TypeKind.Class or TypeKind.Struct;
            if (isMade && !Creators(type).Any(x => x.Parameters.Length == 1 && x.Parameters[0].Type.Name == "IEnumerable"))
            {
                return null;
            }

            var inner = FitOf(loom.Inner, element, isRead);
            return inner == null || isRead && !CanRead(inner) ? null : new Fit(FitKind.List, type) { Inner = inner, Count = count, Made = isMade ? Exact(type) : null };
        }

        private Fit DictionaryOf(LoomType loom, ITypeSymbol type, bool isRead)
        {
            var pairs = type.AllInterfaces.Concat(type is INamedTypeSymbol named ? [named] : [])
                .FirstOrDefault(x => x.Name is "IReadOnlyDictionary" or "IDictionary" && x.TypeArguments.Length == 2);

            if (pairs == null || pairs.TypeArguments[0].SpecialType != SpecialType.System_String || isRead && type.TypeKind != TypeKind.Interface && type.Name != "Dictionary")
            {
                return null;
            }

            var inner = FitOf(loom.Inner, pairs.TypeArguments[1], isRead);
            return inner == null || isRead && !CanRead(inner) ? null : new Fit(FitKind.Dictionary, type) { Inner = inner };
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

        private Fit RecordOf(LoomType loom, Shape shape, ITypeSymbol type, string key)
        {
            var fit = new Fit(FitKind.Record, type) { Fields = new List<FieldFit>() };
            Keep(key, fit, loom, type);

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
                var own = Own(name, type);
                var found = own?.ReturnType ?? TypeOf(Holder(shape, type, name, x => x.GetMethod != null));

                if (found == null)
                {
                    var first = field.HasDefault ? _defaults.Argument(field.Type, field.Default) : null;
                    if (first == null)
                    {
                        Tell(field.IsNeeded ? Mistake.NoField : Mistake.NoFieldOrConstant, shape.Place, type.Name, name, shape.Name, field.Name);
                        continue;
                    }

                    fit.Fields.Add(new FieldFit(field.Name, field.Default == null ? "default" : $"({ConstantOf(field, first)}).Write(Arena)", new Fit(FitKind.Raw, null)));
                    continue;
                }

                var value = FitOf(field.Type, found);
                if (value == null && IsStrange(field.Type))
                {
                    Tell(Mistake.StrangeType, shape.Place, $"{shape.Name}.{field.Name}", field.Type.Name);
                    continue;
                }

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

            if (shape.IsOfLanguage && !shape.Fields.Any(x => Own(CSharp.Pascal(x.Name), type) != null))
            {
                WarnOfLost(shape, type);
            }

            return fit;
        }

        private IMethodSymbol Own(string name, ITypeSymbol type) => Members<IMethodSymbol>(_page, name).FirstOrDefault(x => x.Parameters.Length == 1 && !x.ReturnsVoid && _compilation.HasImplicitConversion(type, x.Parameters[0].Type));

        private void WarnOfLost(Shape shape, ITypeSymbol type)
        {
            var known = shape.Fields.Select(x => CSharp.Pascal(x.Name)).ToList();
            var lost = Holders(type).SelectMany(x => x.GetMembers()).Where(x => x is IPropertySymbol { Parameters.Length: 0, GetMethod: not null } or IFieldSymbol { DeclaredAccessibility: Accessibility.Public })
                .Where(x => !x.IsStatic && !x.IsImplicitlyDeclared && _compilation.IsSymbolAccessibleWithin(x, _page) && !known.Contains(x.Name));
            foreach (var member in lost.GroupBy(x => x.Name).Select(x => x.First()))
            {
                if (member.Locations.FirstOrDefault(x => x.IsInSource) is { } at)
                {
                    Common.Add(new Mistake(Mistake.Lost, _contract.Page, default, [$"{member.ContainingType.Name}.{member.Name}", shape.Name, string.Join(", ", known)], at));
                }
            }
        }

        private string ConstantOf(Member field, string value)
        {
            if (field.Default is not (List<object> or Dictionary<string, object>) || value.StartsWith("(global::Loom.LoomArgument)"))
            {
                return value;
            }

            var known = Constants.FirstOrDefault(x => x.Value == value).Name;
            if (known == null)
            {
                known = Names.Free($"_default{Constants.Count}", _page.GetMembers().Select(x => x.Name));
                Constants.Add((known, value));
            }

            return known;
        }

        private Fit TakenOf(LoomType loom, Shape shape, ITypeSymbol type, string key)
        {
            Member FieldOf(string name) => shape.Fields.FirstOrDefault(x => CSharp.Pascal(x.Name) == CSharp.Pascal(name)) ?? shape.Fields.FirstOrDefault(x => string.Equals(CSharp.Pascal(x.Name), name, StringComparison.OrdinalIgnoreCase));
            var fit = new Fit(FitKind.Record, type) { Fields = new List<FieldFit>(), IsRead = true };
            var creator = type.TypeKind == TypeKind.Interface || type.IsAbstract ? null : Creators(type)
                .Where(x => x.Parameters.All(y => FieldOf(y.Name) != null))
                .OrderBy(x => x.Parameters.Length)
                .FirstOrDefault(x => x.Parameters.Length > 0 || shape.Fields.All(y => Settable(shape, type, y) || Holder(shape, type, CSharp.Pascal(y.Name)) == null));
            if (creator == null)
            {
                return null;
            }

            Keep(key, fit, loom, type);
            var given = creator.Parameters.Select(x => (Field: FieldOf(x.Name), x.Type, Member: x.Name)).ToList();
            var set = shape.Fields.Where(x => given.All(y => y.Field != x) && Settable(shape, type, x))
                .Select(x => (Field: x, Type: TypeOf(Holder(shape, type, CSharp.Pascal(x.Name))), Member: CSharp.Pascal(x.Name)));
            foreach (var (field, wanted, member) in given.Concat(set).ToList())
            {
                var value = FitOf(field.Type, wanted, true);
                if (IsLoose(value))
                {
                    Tell(Mistake.Loose, shape.Place, $"{type.Name}.{CSharp.Pascal(field.Name)}");
                }
                else if (value == null || !CanRead(value))
                {
                    Tell(Mistake.WrongType, shape.Place, $"{type.Name}.{CSharp.Pascal(field.Name)}", wanted.ToDisplayString(_short), $"{shape.Name}.{field.Name}", field.Type.Name);
                    value = new Fit(FitKind.Raw, wanted);
                }

                fit.Fields.Add(new FieldFit(field.Name, null, value, member, field));
            }

            fit.Given = given.Count;
            return fit;
        }

        private bool Settable(Shape shape, ITypeSymbol type, Member field) => Holder(shape, type, CSharp.Pascal(field.Name)) switch
        {
            IPropertySymbol property => property.SetMethod is { } set && _compilation.IsSymbolAccessibleWithin(set, _page),
            IFieldSymbol held => !held.IsReadOnly,
            _ => false
        };

        private ISymbol Holder(Shape shape, ITypeSymbol type, string name, Func<IPropertySymbol, bool> isRight = null)
        {
            return Members<IPropertySymbol>(type, name).FirstOrDefault(x => x.Parameters.Length == 0 && isRight?.Invoke(x) != false) as ISymbol
                ?? (shape.IsOfLanguage ? Members<IFieldSymbol>(type, name).FirstOrDefault(x => !x.IsStatic && x.DeclaredAccessibility == Accessibility.Public) : null);
        }

        private static ITypeSymbol TypeOf(ISymbol member) => (member as IPropertySymbol)?.Type ?? (member as IFieldSymbol)?.Type;

        private IEnumerable<IMethodSymbol> Creators(ITypeSymbol type) => type is INamedTypeSymbol named ? named.InstanceConstructors.Where(x => _compilation.IsSymbolAccessibleWithin(x, _page)) : [];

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
                LoomKind.String => new Fit(FitKind.String, null) { IsOptional = isOptional, IsColor = isOptional && inner.IsColor },
                LoomKind.Date => new Fit(FitKind.Date, null),
                LoomKind.Declared when _contract.Types.TryGetValue(inner.Key, out var shape) && shape.Cases != null && shape.Cases.All(x => x.Type == null) => RowEnum(shape),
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

        private IEnumerable<T> Members<T>(ITypeSymbol type, string name) where T : class, ISymbol => Holders(type).SelectMany(x => x.GetMembers(name)).OfType<T>().Where(x => _compilation.IsSymbolAccessibleWithin(x, _page));

        private static List<ITypeSymbol> Holders(ITypeSymbol type)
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

            return types;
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

        private static bool IsLoose(Fit fit) => fit != null && (fit.Kind == FitKind.Raw || IsLoose(fit.Inner));

        private static bool KeepsLoose(Fit fit) => IsLoose(fit) && (fit.Kind is FitKind.List or FitKind.Dictionary || fit.Inner != null && KeepsLoose(fit.Inner));

        private static bool CanRead(Fit fit) => fit.Kind switch
        {
            FitKind.Nullable or FitKind.Maybe => CanRead(fit.Inner),
            FitKind.List or FitKind.Dictionary or FitKind.Record or FitKind.Union => fit.IsRead,
            _ => true
        };

        private static bool CanBeAbsent(Fit fit) => fit.Kind == FitKind.Maybe || fit.Kind == FitKind.String && fit.IsOptional;

        private static bool IsGenerated(LoomType loom, ITypeSymbol type) => type.TypeKind == TypeKind.Error
            && (loom.Kind == LoomKind.Optional ? loom.Inner : loom) is { Kind: LoomKind.Declared } declared && type.Name == CSharp.Pascal(declared.Name);

        private bool IsStrange(LoomType type) => _contract.IsTyped && (type.Inner != null ? IsStrange(type.Inner) : type.Kind == LoomKind.Unknown || type.Kind == LoomKind.Declared && !_contract.Types.ContainsKey(type.Key));

        private string What(State state) => $"{(_contract.IsTyped ? "parameter" : "state")} '{state.Name}'";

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

    internal sealed class StateMatch(string state, string name, string value, Fit fit, Fit taken, bool isWatched, bool isLong, bool isOptional)
    {
        public string State { get; } = state;

        public string Name { get; } = name;

        public string Value { get; } = value;

        public Fit Fit { get; } = fit;

        public Fit Taken { get; } = taken;

        public bool IsWatched { get; } = isWatched;

        public bool IsLong { get; } = isLong;

        public bool IsOptional { get; } = isOptional;
    }

    internal sealed class EventMatch(string name, string method, List<Fit> arguments, bool returns)
    {
        public string Name { get; } = name;

        public string Method { get; } = method;

        public List<Fit> Arguments { get; } = arguments;

        public bool Returns { get; } = returns;
    }

    internal sealed class HandlerMatch(string name, List<GivenMatch> parameters, Place place)
    {
        public string Name { get; } = name;

        public string Method { get; } = CSharp.Pascal(name);

        public Place Place { get; } = place;

        public List<string> Types { get; } = parameters.Select(x => x.Type).ToList();

        public List<GivenMatch> Parameters { get; } = parameters;
    }

    internal sealed class GivenMatch(string given, string name, Fit fit, string type, string ends, string value)
    {
        public string Given { get; } = given;

        public string Name { get; } = name;

        public Fit Fit { get; } = fit;

        public string Type { get; } = type;

        public string Default { get; } = ends;

        public string Value { get; } = value;
    }

    internal sealed class Mistake(DiagnosticDescriptor what, string page, Place place, object[] arguments, Location at = null)
    {
        public static readonly DiagnosticDescriptor NoProperty = Error("LOOM0001", "'{0}' has no property '{1}', for the page's {2}");
        public static readonly DiagnosticDescriptor NoMethod = Error("LOOM0002", "'{0}' has no method '{1}', for the page's event '{2}'");
        public static readonly DiagnosticDescriptor NoField = Error("LOOM0003", "'{0}' has no property '{1}', for '{2}.{3}' of the page");
        public static readonly DiagnosticDescriptor WrongType = Error("LOOM0004", "'{0}' is '{1}', and the page's '{2}' is '{3}'");
        public static readonly DiagnosticDescriptor WrongArguments = Error("LOOM0005", "No method '{0}' takes what the page's event '{1}' sends: ({2})");
        public static readonly DiagnosticDescriptor UnknownType = Error("LOOM0006", "The type of '{0}' isn't known. Write it in the page, as in '{0}: {1}'");
        public static readonly DiagnosticDescriptor UnknownArgument = Error("LOOM0007", "The type of something that the event '{0}' sends isn't known. Write the type of the state it comes from in the page, or take it as a 'LoomValue'");
        public static readonly DiagnosticDescriptor NoSetter = Error("LOOM0008", "'{0}' can't be set, and the page changes its {1}");
        public static readonly DiagnosticDescriptor OnlyGiven = Error("LOOM0009", "The page changes its {0}, and '{1}' can't be given back to C#");
        public static readonly DiagnosticDescriptor NoString = Error("LOOM0010", "There is no string '{0}'");
        public static readonly DiagnosticDescriptor NoPage = Error("LOOM0011", "There is no page '{0}' beside this file, or it isn't a LoomPage item of the project");
        public static readonly DiagnosticDescriptor WrongClass = Error("LOOM0012", "'{0}' has to be a partial class that inherits LoomView or LoomView<T>, and not be inside another class");
        public static readonly DiagnosticDescriptor WrongContract = Error("LOOM0013", "The contract of '{0}' can't be read: {1}");
        public static readonly DiagnosticDescriptor OtherCases = Error("LOOM0014", "'{0}' and the page's '{1}' have different cases: {2}");
        public static readonly DiagnosticDescriptor WrongWrite = Error("LOOM0015", "'{0}' can't write a '{1}' of the page: it has to be '{2}'");
        public static readonly DiagnosticDescriptor RowField = Error("LOOM0016", "'{0}' is '{1}', and a row that 'Write' fills holds only bool, int, double, string and enum fields, or optional ones");
        public static readonly DiagnosticDescriptor CanBeAbsent = Warning("LOOM0017", "'{0}' can be absent: make it '{1}?'");
        public static readonly DiagnosticDescriptor KeepsDefault = Warning("LOOM0018", "'{0}' has no property '{1}', so the page's parameter '{2}' keeps its default");
        public static readonly DiagnosticDescriptor Clash = Error("LOOM0021", "'{0}' becomes '{1}' in C#, which is the name of {2}: give it another name");
        public static readonly DiagnosticDescriptor OtherFunction = Error("LOOM0022", "The app's function '{0}' is declared in two ways: '{1}' and '{2}'");
        public static readonly DiagnosticDescriptor NoFieldOrConstant = Error("LOOM0023", "'{0}' has no property '{1}', and the default of '{2}.{3}' has to be worked out, which C# can't do");
        public static readonly DiagnosticDescriptor NoConstant = Warning("LOOM0024", "The default of '{0}' has to be worked out, which C# can't do, so the app always gives it");
        public static readonly DiagnosticDescriptor Failed = Error("LOOM0025", "The C# of '{0}' can't be written: {1}");
        public static readonly DiagnosticDescriptor NoTypes = Error("LOOM0026", "The types of '{2}' go into the class '{0}', and that is the name of '{1}': give that another name");
        public static readonly DiagnosticDescriptor Loose = Error("LOOM0027", "'{0}' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'");
        public static readonly DiagnosticDescriptor Lost = Warning("LOOM0028", "The page never gets '{0}': the language's '{1}' has only {2}");
        public static readonly DiagnosticDescriptor StrangeFunction = Error("LOOM0020", "The app's function '{0}' takes or gives something that has no type in C#");
        public static readonly DiagnosticDescriptor StrangeType = Error("LOOM0019", "'{0}' is '{1}', which has no type in C#: take it as a 'LoomArgument'");

        public bool Is(Mistake other) => what.Equals(other.What) && place.Equals(other.Place) && page == other.Page && Equals(at, other.At) && arguments.Select(x => x?.ToString()).SequenceEqual(other.Arguments.Select(x => x?.ToString()));

        public bool IsLike(Mistake other) => what.Equals(other.What) && place.Equals(other.Place) && Equals(at, other.At) && arguments.SequenceEqual(other.Arguments);

        private DiagnosticDescriptor What => what;

        private string Page => page;

        private Place Place => place;

        private object[] Arguments => arguments;

        private Location At => at;

        public Diagnostic ToDiagnostic()
        {
            var line = new LinePosition(Math.Max(place.Line - 1, 0), Math.Max(place.Column - 1, 0));
            return Diagnostic.Create(what, at ?? Location.Create(place.File ?? page, default, new LinePositionSpan(line, line)), arguments);
        }

        private static DiagnosticDescriptor Error(string id, string text) => new(id, "Loom", text, "Loom", DiagnosticSeverity.Error, true);

        private static DiagnosticDescriptor Warning(string id, string text) => new(id, "Loom", text, "Loom", DiagnosticSeverity.Warning, true);
    }
}
