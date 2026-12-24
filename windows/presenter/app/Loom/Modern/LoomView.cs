#nullable enable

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
            app->Format = (delegate* unmanaged[Cdecl]<void*, uint, LoomValue*, nuint, LoomAnswer*, void>)&Format;
            app->Call = (delegate* unmanaged[Cdecl]<void*, uint, LoomValue*, nuint, LoomAnswer*, void>)&Call;
            app->Subscribe = (delegate* unmanaged[Cdecl]<void*, ulong, uint, LoomValue*, nuint, LoomAnswer*, void>)&Subscribe;
            app->Unsubscribe = (delegate* unmanaged[Cdecl]<void*, ulong, void>)&Unsubscribe;
            host->Event = (delegate* unmanaged[Cdecl]<void*, LoomEvent*, void>)&Event;
            host->Glyph = (delegate* unmanaged[Cdecl]<void*, LoomString, LoomNativeGlyph*, byte>)&GlyphOf;
            host->UpdateFailed = (delegate* unmanaged[Cdecl]<void*, LoomStatus, LoomString, void>)&UpdateFailed;

            if (hasContents)
            {
                app->Measure = (delegate* unmanaged[Cdecl]<void*, LoomMeasure*, LoomPoint*, byte>)&Measure;
                host->Make = (delegate* unmanaged[Cdecl]<void*, LoomItem*, nint>)&Make;
                host->Change = (delegate* unmanaged[Cdecl]<void*, LoomItem*, byte>)&Change;
                host->Drop = (delegate* unmanaged[Cdecl]<void*, ulong, void>)&Drop;
                host->Playable = (delegate* unmanaged[Cdecl]<void*, ulong, byte, void>)&Playable;
            }
        }

        public static nint ToNative(object? value) => LoomNative.ToNative(value);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Event(void* context, LoomEvent* e) => Of(context).Hear(e);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void UpdateFailed(void* context, LoomStatus status, LoomString error) => Of(context).OnUpdateFailed(status, error.ToString());

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte GlyphOf(void* context, LoomString name, LoomNativeGlyph* glyph) => Of(context).AnswerGlyph(name, glyph) ? (byte)1 : (byte)0;

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void ReadRows(void* context, ulong list, ulong first, ulong count, LoomAnswer* answer) => Of(context).AnswerRows(list, first, count, answer);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void String(void* context, LoomString key, LoomValue* arguments, nuint count, LoomAnswer* answer) => Of(context).AnswerString(key, arguments, count, answer);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Call(void* context, uint function, LoomValue* arguments, nuint count, LoomAnswer* answer) => Of(context).AnswerCall(function, arguments, count, answer);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Subscribe(void* context, ulong subscription, uint function, LoomValue* arguments, nuint count, LoomAnswer* answer) => Of(context).Subscribe(subscription, function, arguments, count, answer);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Unsubscribe(void* context, ulong subscription) => Of(context).Unsubscribe(subscription);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Format(void* context, uint format, LoomValue* arguments, nuint count, LoomAnswer* answer) => Of(context).AnswerFormat(format, arguments, count, answer);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static nint Make(void* context, LoomItem* item)
        {
            var view = Of(context);
            return view.Contents!.Make(view, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte Change(void* context, LoomItem* item)
        {
            var view = Of(context);
            return view.Contents!.Change(view, item) ? (byte)1 : (byte)0;
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Drop(void* context, ulong item)
        {
            var view = Of(context);
            view.Contents!.Drop(view, item);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Playable(void* context, ulong item, byte playable)
        {
            var view = Of(context);
            view.Contents!.Playable(view, item, playable != 0);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte Measure(void* context, LoomMeasure* what, LoomPoint* size) => Of(context).Contents!.Measure(what, out *size) ? (byte)1 : (byte)0;
    }
}
