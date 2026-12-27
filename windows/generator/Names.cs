using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;

namespace Loom.Generator
{
    internal static class Names
    {
        private static readonly HashSet<string> _ofObject = [nameof(ToString), nameof(Equals), nameof(GetHashCode), nameof(GetType), nameof(MemberwiseClone), nameof(ReferenceEquals), "Finalize"];

        public static bool IsOfObject(string name) => _ofObject.Contains(name);

        public static bool HidesObject(string name, int parameters) => parameters == 0 && _ofObject.Contains(name) && name is not (nameof(Equals) or nameof(ReferenceEquals));

        public static IEnumerable<(T One, T First)> Twins<T>(IEnumerable<T> all, Func<T, string> name)
        {
            return all.GroupBy(name).SelectMany(x => x.Skip(1).Select(y => (y, x.First())));
        }

        public static string Free(string name, IEnumerable<string> taken)
        {
            var names = new HashSet<string>(taken);
            while (names.Contains(name))
            {
                name += "_";
            }

            return name;
        }

        public static ISymbol Taken(INamedTypeSymbol page, string name, IReadOnlyList<string> parameters)
        {
            for (var type = page; type != null; type = type.BaseType)
            {
                foreach (var member in type.GetMembers(name))
                {
                    var isHidden = member.DeclaredAccessibility == Accessibility.Private && !SymbolEqualityComparer.Default.Equals(type, page);
                    if (!isHidden && (parameters == null || member is not IMethodSymbol method || IsSame(method, parameters)))
                    {
                        return member;
                    }
                }
            }

            return null;
        }

        private static bool IsSame(IMethodSymbol method, IReadOnlyList<string> parameters)
        {
            return method.Parameters.Length == parameters.Count && method.Parameters.Zip(parameters, (x, y) => CSharp.Exact(x.Type).TrimEnd('?') == y.TrimEnd('?')).All(x => x);
        }
    }
}
