#nullable enable

using System.Runtime.InteropServices;

namespace Loom
{
    internal static unsafe partial class LoomNative
    {
        private const string Library = "loom_presenter";

        public static void* Alloc(nuint size) => (void*)Marshal.AllocHGlobal((nint)size);

        public static void Free(void* block) => Marshal.FreeHGlobal((nint)block);

        public static LoomStatus Create(out nint presenter, out object? element) => loom_presenter_create(out presenter, out element);

        public static LoomStatus Scroll(nint presenter, out object? properties) => loom_presenter_scroll(presenter, out properties);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_page_compile(void* compile, nint* page);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_page_load(void* data, nuint size, nint* page);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_rows_changed(nint view, double now, ulong list, void* changes, nuint count);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern byte loom_view_rows_held(nint view, ulong list, ulong from, ulong* first, ulong* count);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_size_changed(nint view, ulong item);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern void loom_answer(void* answer, void* value);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_set(nint view, double now, LoomString name, void* value);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong loom_view_find(nint view, LoomString name);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern byte loom_view_corners(nint view, double now, ulong item, LoomPoint* corners);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_watch(nint view, void* names, nuint count);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_send(nint view, double now, LoomString name, void* arguments, nuint count);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_locale(nint view);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_answer(nint view, double now, ulong call, void* value, byte failed);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_deliver(nint view, double now, ulong subscription, void* value);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_reload(nint view, nint page);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_view_changed(nint view, double now, ulong item, void* value, byte done);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomString loom_error();

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_presenter_fonts(LoomString folder, void* files, nuint count);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_presenter_create(out nint presenter, [MarshalAs(UnmanagedType.IInspectable)] out object? element);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_presenter_open(nint presenter, nint page, void* app, void* host, nint* view);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_presenter_theme(nint presenter, void* theme);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_presenter_materials(nint presenter, void* materials, nuint count);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern void loom_presenter_refresh(nint presenter);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern LoomStatus loom_presenter_scroll(nint presenter, [MarshalAs(UnmanagedType.IInspectable)] out object? properties);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern double loom_presenter_scrolled(nint presenter);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern void loom_presenter_scroll_to(nint presenter, double position);

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        public static extern void loom_presenter_close(nint presenter);
    }
}
