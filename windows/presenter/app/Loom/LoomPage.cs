using System;
using System.IO;
using System.Text;

namespace Loom
{
    public sealed unsafe class LoomPage : IDisposable
    {
        internal nint Handle { get; private set; }

        private LoomPage(nint handle)
        {
            Handle = handle;
        }

        public static LoomPage Compile(string path)
        {
            var source = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, path));
            var name = Encoding.UTF8.GetBytes(Path.GetFileName(path));

            fixed (byte* text = source, title = name)
            {
                var compile = new LoomCompile
                {
                    Source = new LoomString { Data = text, Size = (nuint)source.Length },
                    Name = new LoomString { Data = title, Size = (nuint)name.Length }
                };

                nint page;
                var status = LoomNative.loom_page_compile(&compile, &page);
                return status == LoomStatus.Ok ? new LoomPage(page) : throw new InvalidDataException(LoomNative.loom_error().ToString());
            }
        }

        public void Dispose()
        {
            if (Handle != 0)
            {
                LoomNative.loom_page_free(Handle);
                Handle = 0;
            }
        }
    }
}
