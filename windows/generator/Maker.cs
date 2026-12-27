using System;
using System.Collections.Generic;
using System.Linq;

namespace Loom.Generator
{
    internal sealed class Maker(IReadOnlyDictionary<string, Shape> types, Hosts hosts, Host self, IEnumerable<string> taken = null)
    {
        public Host Self { get; } = self;

        private readonly Dictionary<string, Fit> _fits = new();
        private readonly HashSet<string> _writers = new(taken ?? []);

        public IEnumerable<Fit> Fits => _fits.Values;

        public List<Fit> Made { get; } = new();

        public List<(Shape Shape, Member Field)> Unknown { get; } = new();

        public IEnumerable<Mistake> Mistakes(string page)
        {
            foreach (var (shape, field) in Unknown)
            {
                yield return new Mistake(Mistake.StrangeType, page, shape.Place, [$"{shape.Name}.{field.Name}", field.Type.Name]);
            }

            foreach (var (one, first) in Names.Twins(Made, x => x.Named))
            {
                yield return new Mistake(Mistake.Clash, page, one.Shape.Place, [one.Shape.Name, CSharp.Pascal(one.Shape.Name), $"the page's '{first.Shape.Name}'"]);
            }

            foreach (var fit in Made)
            {
                var name = CSharp.Pascal(fit.Shape.Name);
                if (name == fit.Host.Holder)
                {
                    yield return new Mistake(Mistake.Clash, page, fit.Shape.Place, [fit.Shape.Name, name, $"the class '{fit.Host.Holder}' that it is in"]);
                }

                if (Names.IsOfObject(name))
                {
                    yield return new Mistake(Mistake.Clash, page, fit.Shape.Place, [fit.Shape.Name, name, $"'object.{name}'"]);
                }

                var members = fit.Kind == FitKind.Enum ? fit.Cases.Select(x => (Name: x.Case, x.Member)).ToList() : fit.Fields.Select(x => (x.Name, x.Member)).ToList();
                foreach (var (one, first) in Names.Twins(members, x => x.Member))
                {
                    yield return new Mistake(Mistake.Clash, page, fit.Shape.Place, [$"{fit.Shape.Name}.{one.Name}", one.Member, $"'{fit.Shape.Name}.{first.Name}'"]);
                }

                foreach (var one in members.Where(x => fit.Kind != FitKind.Enum && Names.IsOfObject(x.Member)))
                {
                    yield return new Mistake(Mistake.Clash, page, fit.Shape.Place, [$"{fit.Shape.Name}.{one.Name}", one.Member, $"'object.{one.Member}'"]);
                }
            }
        }

        public bool Has(string key, out Fit fit) => _fits.TryGetValue(key, out fit);

        public void Keep(string key, Fit fit, LoomType loom)
        {
            var name = NameOf(loom);
            var writer = name;
            for (int i = 2; !_writers.Add(writer); i++)
            {
                writer = name + i;
            }

            fit.Writer = writer;
            fit.Loom = loom.Key;
            _fits[key] = fit;
        }

        public Fit FitOf(LoomType loom, bool isRead, Func<LoomType, Fit> known = null)
        {
            switch (loom.Kind)
            {
                case LoomKind.Bool:
                    return new Fit(FitKind.Bool, null);
                case LoomKind.Int:
                    return new Fit(FitKind.Int, null);
                case LoomKind.Double:
                    return new Fit(FitKind.Double, null);
                case LoomKind.Date:
                    return new Fit(FitKind.Date, null);
                case LoomKind.String:
                    return new Fit(FitKind.String, null);
                case LoomKind.Optional when loom.Inner.Kind == LoomKind.String:
                    return new Fit(FitKind.String, null) { IsOptional = true, IsColor = loom.Inner.IsColor };
                case LoomKind.Optional:
                    return FitOf(loom.Inner, isRead, known) is { } some ? some.Kind == FitKind.Argument ? some : Maybe(some) : null;
                case LoomKind.List:
                case LoomKind.Dictionary:
                    return Many(loom, isRead, known);
                case LoomKind.Declared when types.TryGetValue(loom.Key, out var shape):
                    return known?.Invoke(loom) ?? Declared(loom, shape, isRead);
                default:
                    return loom.IsCarried ? new Fit(FitKind.Argument, null) { Of = loom } : null;
            }
        }

        public static Fit Maybe(Fit inner) => new(inner.IsValue ? FitKind.Nullable : FitKind.Maybe, null) { Inner = inner };

        private Fit Many(LoomType loom, bool isRead, Func<LoomType, Fit> known)
        {
            var key = $"{loom.Key} made{(known == null ? string.Empty : " known")}{(isRead ? " read" : string.Empty)}";
            if (_fits.TryGetValue(key, out var fit))
            {
                return fit;
            }

            if (FitOf(loom.Inner, isRead, known) is not { } inner)
            {
                return null;
            }

            if (_fits.TryGetValue(key, out fit))
            {
                return fit;
            }

            fit = new Fit(loom.Kind == LoomKind.List ? FitKind.List : FitKind.Dictionary, null) { Inner = inner, Count = "Count", IsRead = isRead };
            Keep(key, fit, loom);
            return fit;
        }

        private Fit Declared(LoomType loom, Shape shape, bool isRead)
        {
            var isEnum = shape.Cases != null && !shape.HoldsValues;
            var key = $"{loom.Key} made{(isRead && !isEnum ? " read" : string.Empty)}";
            if (_fits.TryGetValue(key, out var fit))
            {
                return fit;
            }

            var host = shape.IsOfLanguage ? Hosts.OfLanguage : hosts.Of(shape.File) ?? Self;
            fit = new Fit(isEnum ? FitKind.Enum : shape.Cases != null ? FitKind.Union : FitKind.Record, null)
            {
                Named = $"{host.Types}.{CSharp.Escape(CSharp.Pascal(shape.Name))}",
                Shape = shape,
                Host = host,
                IsRead = isRead
            };
            Keep(key, fit, loom);
            if (Made.All(x => x.Loom != fit.Loom))
            {
                Made.Add(fit);
            }

            var name = CSharp.Pascal(shape.Name);
            if (isEnum)
            {
                fit.Cases = shape.Cases.Select(x => (x.Name, CSharp.Pascal(x.Name))).ToList();
            }
            else if (shape.Cases != null)
            {
                fit.Fields = shape.Cases.Select(x => new FieldFit(x.Name, null, Inner(shape, x, isRead), Apart(x.Name, name, "Case"), x)).ToList();
            }
            else
            {
                var fields = shape.Fields.Select(x => (Field: x, Member: Apart(x.Name, name, "Value"), Fit: Inner(shape, x, isRead)));
                fit.Fields = fields.Where(x => x.Fit != null).Select(x => new FieldFit(x.Field.Name, $"item.{CSharp.Escape(x.Member)}", x.Fit, x.Member, x.Field)).ToList();
            }

            return fit;
        }

        private Fit Inner(Shape shape, Member member, bool isRead)
        {
            if (member.Type == null)
            {
                return null;
            }

            var fit = FitOf(member.Type, isRead);
            if (fit == null && !Unknown.Contains((shape, member)))
            {
                Unknown.Add((shape, member));
            }

            return fit;
        }

        private static string Apart(string name, string from, string end)
        {
            var member = CSharp.Pascal(name);
            return member == from ? member + end : member;
        }

        private static string NameOf(LoomType loom) => loom.Kind switch
        {
            LoomKind.List => NameOf(loom.Inner) + "List",
            LoomKind.Dictionary => NameOf(loom.Inner) + "Dictionary",
            LoomKind.Optional => NameOf(loom.Inner),
            _ => CSharp.Pascal(loom.Name)
        };
    }
}
