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
        public static partial LoomStatus loom_port_rows_changed(nint context, ulong port, double now, ulong list, LoomRowChange* changes, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial byte loom_port_rows_held(nint context, ulong port, ulong list, ulong from, ulong* first, ulong* count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_port_size_changed(nint context, ulong port, ulong item);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_answer(LoomAnswer* answer, LoomValue* value);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_port_set(nint context, ulong port, double now, LoomString name, LoomValue* value);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial ulong loom_port_find(nint context, ulong port, LoomString name);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial byte loom_port_corners(nint context, ulong port, double now, ulong item, LoomPoint* corners);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_port_watch(nint context, ulong port, LoomString* names, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_port_send(nint context, ulong port, double now, LoomString name, LoomValue* arguments, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_context_locale(nint context);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_context_answer(nint context, double now, ulong call, LoomValue* value, byte failed);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_context_deliver(nint context, double now, ulong subscription, LoomValue* value);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_root_reload(nint context, ulong root, LoomPageSwap* pages, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_port_changed(nint context, ulong port, double now, ulong item, LoomValue* value, byte done);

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
        public static partial LoomStatus loom_presenter_open(nint presenter, nint page, LoomApp* app, LoomPresenterApp* host, nint* context, ulong* root, ulong* port);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_environment(nint presenter, LoomEnvironment* environment, LoomRootSettings* settings);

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
