using System.Collections.Generic;

namespace Loom.Generator
{
    internal sealed class TypesWriter(Defaults defaults) : Code(defaults)
    {
        public string Write(Host host, IEnumerable<Fit> made)
        {
            Start(host.Space);
            Line($"{(host.IsPage ? "partial class" : "public static partial class")} {CSharp.Escape(host.Name)}");
            Open();
            if (host.HasTypes)
            {
                WriteTypes(made);
            }
            else
            {
                WriteAll(made);
            }

            return Finish();
        }
    }
}
