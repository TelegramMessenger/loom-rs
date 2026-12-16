using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

namespace Loom
{
    public sealed unsafe class LoomPage
    {
        private LoomPage(nint handle)
        {
            Handle = handle;
        }

        internal nint Handle { get; }

        public static LoomPage Compile(string path, string prelude = null)
        {
            var source = Read(path);
            var common = prelude == null ? [] : Read(prelude);
            var name = Encoding.UTF8.GetBytes(Path.GetFileName(path));

            fixed (byte* text = source, title = name, shared = common)
            {
                var compile = new LoomCompile
                {
                    Source = new LoomString { Data = text, Size = (nuint)source.Length },
                    Name = new LoomString { Data = title, Size = (nuint)name.Length },
                    Prelude = new LoomString { Data = shared, Size = (nuint)common.Length }
                };

                nint page;
                var status = LoomNative.loom_page_compile(&compile, &page);
                return status == LoomStatus.Ok ? new LoomPage(page) : throw new InvalidDataException(LoomNative.loom_error().ToString());
            }
        }

        private static byte[] Read(string path) => File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, path));
    }

    public static class LoomPages
    {
        private static readonly Dictionary<string, LoomPage> _pages = new();

        public static LoomPage Get(string name)
        {
            if (!_pages.TryGetValue(name, out var page))
            {
                _pages[name] = page = LoomPage.Compile($"Views/{name}.loom", "Pages/unigram.prelude.loom");
            }

            return page;
        }
    }
}
