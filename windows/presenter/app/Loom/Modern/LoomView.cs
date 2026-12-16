using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Loom
{
    public abstract unsafe partial class LoomView
    {
        static partial void Connect(LoomApp* app, LoomPresenterApp* host, bool hasContents)
        {
            app->ReadRows = (delegate* unmanaged[Cdecl]<void*, ulong, ulong, ulong, LoomAnswer*, void>)&ReadRows;
            app->String = (delegate* unmanaged[Cdecl]<void*, LoomString, LoomValue*, nuint, LoomAnswer*, void>)&String;
            host->Event = (delegate* unmanaged[Cdecl]<void*, LoomEvent*, void>)&Event;

            if (hasContents)
            {
                app->Measure = (delegate* unmanaged[Cdecl]<void*, LoomMeasure*, LoomPoint*, byte>)&Measure;
                host->Make = (delegate* unmanaged[Cdecl]<void*, LoomItem*, nint>)&Make;
                host->Change = (delegate* unmanaged[Cdecl]<void*, LoomItem*, void>)&Change;
                host->Drop = (delegate* unmanaged[Cdecl]<void*, ulong, void>)&Drop;
            }
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Event(void* context, LoomEvent* e) => Of(context).Hear(e);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void ReadRows(void* context, ulong list, ulong first, ulong count, LoomAnswer* answer) => Of(context).AnswerRows(list, first, count, answer);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void String(void* context, LoomString key, LoomValue* arguments, nuint count, LoomAnswer* answer) => Of(context).AnswerString(key, arguments, count, answer);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static nint Make(void* context, LoomItem* item)
        {
            var view = Of(context);
            var made = view.Contents.Make(view, item);
            return made == null ? 0 : WinRT.MarshalInspectable<object>.FromManaged(made);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Change(void* context, LoomItem* item)
        {
            var view = Of(context);
            view.Contents.Change(view, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Drop(void* context, ulong item)
        {
            var view = Of(context);
            view.Contents.Drop(view, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte Measure(void* context, LoomMeasure* what, LoomPoint* size) => Of(context).Contents.Measure(what, out *size) ? (byte)1 : (byte)0;
    }
}
