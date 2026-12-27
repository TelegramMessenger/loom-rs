using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;

namespace Loom.Generator
{
    internal enum FitKind
    {
        Bool,
        Int,
        Double,
        Date,
        String,
        Raw,
        Argument,
        Enum,
        Nullable,
        Maybe,
        List,
        Dictionary,
        Record,
        Union
    }

    internal sealed class Fit(FitKind kind, ITypeSymbol type)
    {
        public FitKind Kind { get; } = kind;

        public ITypeSymbol Type { get; } = type;

        public string Writer { get; set; }

        public string Loom { get; set; }

        public string Named { get; set; }

        public string Row { get; set; }

        public bool IsWritten { get; set; }

        public bool IsRead { get; set; }

        public Shape Shape { get; set; }

        public Host Host { get; set; }

        public LoomType Of { get; set; }

        public Fit Same { get; set; }

        public Fit Inner { get; set; }

        public string Count { get; set; }

        public string Made { get; set; }

        public int Given { get; set; }

        public bool IsOptional { get; set; }

        public bool IsColor { get; set; }

        public string Some => IsColor ? "{ Length: > 0 }" : "{ }";

        public bool IsSure { get; set; }

        public List<(string Case, string Member)> Cases { get; set; }

        public List<FieldFit> Fields { get; set; }

        public string Holds => Names.Free("Value", Fields.Select(x => x.Member));

        public bool IsValue => Type?.IsValueType ?? Kind is FitKind.Bool or FitKind.Int or FitKind.Double or FitKind.Date or FitKind.Enum or FitKind.Nullable or FitKind.Argument;

        public bool IsPublic => Reaches([], x => x.Host?.IsPublic ?? x.Type == null || CSharp.IsPublic(x.Type));

        public bool HoldsList => !Reaches([], x => x.Kind != FitKind.List && x.Of?.MayHoldList != true);

        public string Full => Kind switch
        {
            FitKind.Bool => "bool",
            FitKind.Int => Type == null ? "long" : CSharp.Exact(Type),
            FitKind.Double => Type == null ? "double" : CSharp.Exact(Type),
            FitKind.Date => "global::System.DateTimeOffset",
            FitKind.Argument => "global::Loom.LoomArgument",
            FitKind.String => IsOptional ? "string?" : "string",
            FitKind.Nullable or FitKind.Maybe => Inner.Full + "?",
            FitKind.List when Named == null => $"global::System.Collections.Generic.IReadOnlyList<{Inner.Full}>",
            FitKind.Dictionary when Named == null => $"global::System.Collections.Generic.IReadOnlyDictionary<string, {Inner.Full}>",
            _ => Named
        };

        private bool Reaches(HashSet<Fit> seen, Func<Fit, bool> isRight)
        {
            return !seen.Add(this) || isRight(this) && (Same?.Reaches(seen, isRight) ?? true) && (Inner?.Reaches(seen, isRight) ?? true)
                && (Type != null && Host == null && !IsRead || (Fields?.All(x => x.Fit?.Reaches(seen, isRight) ?? true) ?? true));
        }
    }

    internal sealed class FieldFit(string name, string value, Fit fit, string member = null, Member declared = null)
    {
        public string Name { get; } = name;

        public string Value { get; } = value;

        public Fit Fit { get; } = fit;

        public string Member { get; } = member;

        public Member Declared { get; } = declared;
    }
}
