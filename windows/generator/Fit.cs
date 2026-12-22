using System.Collections.Generic;
using Microsoft.CodeAnalysis;

namespace Loom.Generator
{
    internal enum FitKind
    {
        Bool,
        Int,
        Double,
        String,
        Raw,
        Enum,
        Nullable,
        List,
        Dictionary,
        Record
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

        public Fit Inner { get; set; }

        public string Count { get; set; }

        public bool IsOptional { get; set; }

        public bool IsSure { get; set; }

        public List<(string Case, string Member)> Cases { get; set; }

        public List<FieldFit> Fields { get; set; }
    }

    internal sealed class FieldFit(string name, string value, Fit fit)
    {
        public string Name { get; } = name;

        public string Value { get; } = value;

        public Fit Fit { get; } = fit;
    }
}
