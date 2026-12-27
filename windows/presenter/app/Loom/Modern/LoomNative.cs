#nullable enable

using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Loom
{
    internal static unsafe partial class LoomNative
    {
        private const string Library = "loom_presenter";

        public static void* Alloc(nuint size) => NativeMemory.Alloc(size);

        public static void Free(void* block) => NativeMemory.Free(block);

        public static LoomStatus Create(out nint presenter, out object? element)
        {
            nint made, shown;
            var status = loom_presenter_create(&made, &shown);
            presenter = made;
            element = null;
            if (status != LoomStatus.Ok)
            {
                return status;
            }

            element = ToManaged(shown);
            Marshal.Release(shown);
            return status;
        }

        public static LoomStatus Scroll(nint presenter, out object? properties)
        {
            nint made;
            var status = loom_presenter_scroll(presenter, &made);
            properties = null;
            if (status == LoomStatus.Ok)
            {
                properties = ToManaged(made);
                Marshal.Release(made);
            }

            return status;
        }

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_page_compile(LoomCompile* compile, nint* page);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_page_load(void* data, nuint size, LoomString name, nint* page);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_rows_changed(nint view, double now, ulong list, LoomRowChange* changes, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial byte loom_view_rows_held(nint view, ulong list, ulong from, ulong* first, ulong* count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_size_changed(nint view, ulong item);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_answer(LoomAnswer* answer, LoomValue* value);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_set(nint view, double now, LoomString name, LoomValue* value);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial ulong loom_view_find(nint view, LoomString name);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial byte loom_view_corners(nint view, double now, ulong item, LoomPoint* corners);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_watch(nint view, LoomString* names, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_send(nint view, double now, LoomString name, LoomValue* arguments, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_locale(nint view);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_answer(nint view, double now, ulong call, LoomValue* value, byte failed);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_deliver(nint view, double now, ulong subscription, LoomValue* value);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_reload(nint view, nint page);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_changed(nint view, double now, ulong item, LoomValue* value, byte done);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomString loom_error();

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_fonts(LoomString folder, LoomString* files, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_create(nint* presenter, nint* element);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_open(nint presenter, nint page, LoomApp* app, LoomPresenterApp* host, nint* view);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_theme(nint presenter, LoomTheme* theme);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_materials(nint presenter, LoomPresenterMaterial* materials, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_presenter_refresh(nint presenter);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_scroll(nint presenter, nint* properties);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial double loom_presenter_scrolled(nint presenter);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_presenter_scroll_to(nint presenter, double position);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_presenter_close(nint presenter);
    }
}
