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

        public static LoomStatus Create(nint window, out nint presenter, out object? element)
        {
            nint made, shown;
            var status = loom_presenter_create(window, &made, &shown);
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
        public static partial void loom_answer_failed(LoomAnswer* answer, LoomString message);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_answer_row_failed(LoomAnswer* answer, ulong index, LoomString message);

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
        public static partial LoomString loom_presenter_error();

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_fonts(LoomString folder, LoomString* files, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_window_create(nint with, LoomPresenterOwner* owner, LoomRootSettings* settings, nint* context, nint* window);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_presenter_window_free(nint window);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_graphics(nint context, void* graphics);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_window_theme(nint window, LoomEnvironment* environment, LoomPresenterMaterial* materials, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_window_values(nint window, LoomField* values, nuint count);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_begin(nint context, LoomApp* app, LoomPresenterAssets* assets, nint* engine);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_surroundings(nint context, LoomPresenterSurroundings* surroundings);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial byte loom_presenter_ready(nint context, ulong port);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomPresenterState loom_presenter_state(nint context, ulong port);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_presenter_later(nint context, ulong port, void* run, void* state);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_create(nint window, nint* presenter, nint* element);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_open(nint presenter, nint page, ulong tag, LoomPresenterApp* host, ulong* root, ulong* port);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_presenter_environment(nint presenter, LoomEnvironment* environment);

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
        public static partial LoomStatus loom_presenter_largest(nint presenter, double width, double height);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_presenter_close(nint presenter);
    }
}
