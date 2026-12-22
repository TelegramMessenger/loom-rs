using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

namespace Loom.Generator
{
    internal static class CSharp
    {
        public static readonly SymbolDisplayFormat Full = SymbolDisplayFormat.FullyQualifiedFormat.AddMiscellaneousOptions(SymbolDisplayMiscellaneousOptions.IncludeNullableReferenceTypeModifier);

        public static string Exact(ITypeSymbol type) => (type.IsValueType ? type : type.WithNullableAnnotation(NullableAnnotation.NotAnnotated)).ToDisplayString(Full);

        public static string Absent(ITypeSymbol type) => type.IsValueType ? Exact(type) : Exact(type) + "?";

        public static string Pascal(string name)
        {
            var text = new StringBuilder(name.Length);
            var starts = true;

            foreach (var c in name)
            {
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

            return text.ToString();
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
