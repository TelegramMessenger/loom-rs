using System.Globalization;
using System.Linq;
using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

namespace Loom.Generator
{
    internal static class CSharp
    {
        public static readonly SymbolDisplayFormat Full = SymbolDisplayFormat.FullyQualifiedFormat.AddMiscellaneousOptions(SymbolDisplayMiscellaneousOptions.IncludeNullableReferenceTypeModifier);

        public static readonly SymbolDisplayFormat Bare = Full.WithGenericsOptions(SymbolDisplayGenericsOptions.None);

        public static string Exact(ITypeSymbol type) => (type.IsValueType ? type : type.WithNullableAnnotation(NullableAnnotation.NotAnnotated)).ToDisplayString(Full);

        public static string Pascal(string name)
        {
            var text = new StringBuilder(name.Length);
            var starts = true;

            foreach (var c in name)
            {
                if (text.Length > 0 && !starts && IsMark(c))
                {
                    text.Append(c);
                    continue;
                }

                if (!char.IsLetterOrDigit(c))
                {
                    starts = true;
                    continue;
                }

                if (text.Length == 0 && char.IsDigit(c))
                {
                    text.Append('_');
                }

                text.Append(starts ? char.ToUpperInvariant(c) : c);
                starts = false;
            }

            return text.Length == 0 ? "_" : text.ToString();
        }

        private static bool IsMark(char c) => char.GetUnicodeCategory(c) is UnicodeCategory.NonSpacingMark or UnicodeCategory.SpacingCombiningMark;

        public static bool IsPublic(ITypeSymbol type)
        {
            if (type is IArrayTypeSymbol array)
            {
                return IsPublic(array.ElementType);
            }

            if (type is not INamedTypeSymbol named || type.TypeKind == TypeKind.Error)
            {
                return true;
            }

            return named.DeclaredAccessibility == Accessibility.Public && (named.ContainingType == null || IsPublic(named.ContainingType)) && named.TypeArguments.All(IsPublic);
        }

        public static string Camel(string name) => char.ToLowerInvariant(name[0]) + name.Substring(1);

        public static string Escape(string name) => SyntaxFacts.GetKeywordKind(name) == SyntaxKind.None ? name : "@" + name;

        public static string Literal(string text) => SymbolDisplay.FormatLiteral(text, true);

        public static string Utf8(string text) => Literal(text) + "u8";

        public static bool IsInteger(ITypeSymbol type) => type.SpecialType is SpecialType.System_SByte or SpecialType.System_Byte
            or SpecialType.System_Int16 or SpecialType.System_UInt16 or SpecialType.System_Int32 or SpecialType.System_UInt32 or SpecialType.System_Int64;

        public static bool IsReal(ITypeSymbol type) => type.SpecialType is SpecialType.System_Single or SpecialType.System_Double;
    }
}
