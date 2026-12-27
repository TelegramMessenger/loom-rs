#nullable enable

using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Text;

namespace Loom
{
    public sealed unsafe partial class LoomPage
    {
        private LoomPage(nint handle)
        {
            Handle = handle;
        }

        internal nint Handle { get; private set; }

        public static LoomPage Compile(string path, string? prelude = null)
        {
            var page = new LoomPage(Build(path, prelude));
            page.OnCompiled(path, prelude);
            return page;
        }

        public static LoomPage Load(string path)
        {
            var file = Read(path);
            var name = Encoding.UTF8.GetBytes(Path.GetFileName(path));

            fixed (byte* data = file, title = name)
            {
                nint page;
                var status = LoomNative.loom_page_load(data, (nuint)file.Length, new LoomString { Data = title, Size = (nuint)name.Length }, &page);
                return status == LoomStatus.Ok ? new LoomPage(page) : throw new InvalidDataException(LoomNative.loom_error().ToString());
            }
        }

        private static nint Build(string path, string? prelude)
        {
            var source = Read(path);
            var common = prelude == null ? [] : Read(prelude);
            var name = Encoding.UTF8.GetBytes(Path.GetFileName(path));
            var manifests = LoomPages.Libraries ?? [];

            using var arena = new LoomArena();
            var libraries = (LoomString*)arena.Alloc((nuint)(manifests.Length * sizeof(LoomString)));
            for (int i = 0; i < manifests.Length; i++)
            {
                var file = File.Exists(manifests[i]) ? manifests[i] : Path.Combine(LoomPages.Folder, Path.GetFileName(manifests[i]));
                libraries[i] = arena.String(File.ReadAllBytes(file));
            }

            fixed (byte* text = source, title = name, shared = common)
            {
                var compile = new LoomCompile
                {
                    Source = new LoomString { Data = text, Size = (nuint)source.Length },
                    Name = new LoomString { Data = title, Size = (nuint)name.Length },
                    Prelude = new LoomString { Data = shared, Size = (nuint)common.Length },
                    Libraries = libraries,
                    LibraryCount = (nuint)manifests.Length
                };

                nint page;
                var status = LoomNative.loom_page_compile(&compile, &page);
                return status == LoomStatus.Ok ? page : throw new InvalidDataException(LoomNative.loom_error().ToString());
            }
        }

        partial void OnCompiled(string path, string? prelude);

        private static byte[] Read(string path) => File.ReadAllBytes(Path.Combine(LoomPages.Folder, path));
    }

    public static class LoomPages
    {
        private static readonly Dictionary<string, LoomPage> _pages = new();

        public static string Folder { get; set; } = AppContext.BaseDirectory;

        public static string[]? Libraries { get; set; } = Declared();

        public static unsafe void UseFonts(params string[] files)
        {
            using var arena = new LoomArena();
            var paths = (LoomString*)arena.Alloc((nuint)(files.Length * sizeof(LoomString)));

            for (int i = 0; i < files.Length; i++)
            {
                paths[i] = arena.String(files[i]);
            }

            if (LoomNative.loom_presenter_fonts(arena.String(Folder), paths, (nuint)files.Length) != LoomStatus.Ok)
            {
                throw new FileNotFoundException($"A font is missing or can't be read: {string.Join(", ", files)}");
            }
        }

        private static string[] Declared()
        {
            var paths = new List<string>();
            foreach (var data in typeof(LoomPages).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>())
            {
                if (data.Key == "LoomLibrary")
                {
                    paths.Add(data.Value!);
                }
            }

            return paths.ToArray();
        }

        public static LoomPage Get(string path, string? prelude = null)
        {
            if (!_pages.TryGetValue(path, out var page))
            {
#if DEBUG
                _pages[path] = page = LoomPage.Compile(path, prelude);
#else
                _pages[path] = page = LoomPage.Load(Path.ChangeExtension(path, ".loomp"));
#endif
            }

            return page;
        }
    }
}
