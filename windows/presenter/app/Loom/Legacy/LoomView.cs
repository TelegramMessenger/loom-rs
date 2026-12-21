#nullable enable

using System.Runtime.InteropServices;

namespace Loom
{
    public abstract unsafe partial class LoomView
    {
        private static readonly EventCallback _event = Event;
        private static readonly RowsCallback _readRows = ReadRows;
        private static readonly StringCallback _string = String;
        private static readonly FormatCallback _format = Format;
        private static readonly CallCallback _call = Call;
        private static readonly SubscribeCallback _subscribe = Subscribe;
        private static readonly UnsubscribeCallback _unsubscribe = Unsubscribe;
        private static readonly MakeCallback _make = Make;
        private static readonly ChangeCallback _change = Change;
        private static readonly DropCallback _drop = Drop;
        private static readonly PlayableCallback _playable = Playable;
        private static readonly MeasureCallback _measure = Measure;
        private static readonly GlyphCallback _glyph = GlyphOf;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void EventCallback(void* context, void* e);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void RowsCallback(void* context, ulong list, ulong first, ulong count, void* answer);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void StringCallback(void* context, LoomString key, void* arguments, nuint count, void* answer);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void CallCallback(void* context, uint function, void* arguments, nuint count, void* answer);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void SubscribeCallback(void* context, ulong subscription, uint function, void* arguments, nuint count, void* answer);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void UnsubscribeCallback(void* context, ulong subscription);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void FormatCallback(void* context, uint format, void* arguments, nuint count, void* answer);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate nint MakeCallback(void* context, void* item);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate byte ChangeCallback(void* context, void* item);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void DropCallback(void* context, ulong item);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void PlayableCallback(void* context, ulong item, byte playable);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate byte MeasureCallback(void* context, void* what, void* size);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate byte GlyphCallback(void* context, LoomString name, void* glyph);

        static partial void Connect(LoomApp* app, LoomPresenterApp* host, bool hasContents)
        {
            app->ReadRows = (void*)Marshal.GetFunctionPointerForDelegate(_readRows);
            app->String = (void*)Marshal.GetFunctionPointerForDelegate(_string);
            app->Format = (void*)Marshal.GetFunctionPointerForDelegate(_format);
            app->Call = (void*)Marshal.GetFunctionPointerForDelegate(_call);
            app->Subscribe = (void*)Marshal.GetFunctionPointerForDelegate(_subscribe);
            app->Unsubscribe = (void*)Marshal.GetFunctionPointerForDelegate(_unsubscribe);
            host->Event = (void*)Marshal.GetFunctionPointerForDelegate(_event);
            host->Glyph = (void*)Marshal.GetFunctionPointerForDelegate(_glyph);

            if (hasContents)
            {
                app->Measure = (void*)Marshal.GetFunctionPointerForDelegate(_measure);
                host->Make = (void*)Marshal.GetFunctionPointerForDelegate(_make);
                host->Change = (void*)Marshal.GetFunctionPointerForDelegate(_change);
                host->Drop = (void*)Marshal.GetFunctionPointerForDelegate(_drop);
                host->Playable = (void*)Marshal.GetFunctionPointerForDelegate(_playable);
            }
        }

        public static nint ToNative(object? value) => value == null ? 0 : Marshal.GetIUnknownForObject(value);

        private static void Event(void* context, void* e) => Of(context).Hear((LoomEvent*)e);

        private static void ReadRows(void* context, ulong list, ulong first, ulong count, void* answer) => Of(context).AnswerRows(list, first, count, (LoomAnswer*)answer);

        private static void String(void* context, LoomString key, void* arguments, nuint count, void* answer) => Of(context).AnswerString(key, (LoomValue*)arguments, count, (LoomAnswer*)answer);

        private static void Format(void* context, uint format, void* arguments, nuint count, void* answer) => Of(context).AnswerFormat(format, (LoomValue*)arguments, count, (LoomAnswer*)answer);

        private static void Call(void* context, uint function, void* arguments, nuint count, void* answer) => Of(context).AnswerCall(function, (LoomValue*)arguments, count, (LoomAnswer*)answer);

        private static void Subscribe(void* context, ulong subscription, uint function, void* arguments, nuint count, void* answer) => Of(context).Subscribe(subscription, function, (LoomValue*)arguments, count, (LoomAnswer*)answer);

        private static void Unsubscribe(void* context, ulong subscription) => Of(context).Unsubscribe(subscription);

        private static nint Make(void* context, void* item)
        {
            var view = Of(context);
            return view.Contents!.Make(view, (LoomItem*)item);
        }

        private static byte Change(void* context, void* item)
        {
            var view = Of(context);
            return view.Contents!.Change(view, (LoomItem*)item) ? (byte)1 : (byte)0;
        }

        private static void Drop(void* context, ulong item)
        {
            var view = Of(context);
            view.Contents!.Drop(view, item);
        }

        private static void Playable(void* context, ulong item, byte playable)
        {
            var view = Of(context);
            view.Contents!.Playable(view, item, playable != 0);
        }

        private static byte Measure(void* context, void* what, void* size) => Of(context).Contents!.Measure((LoomMeasure*)what, out *(LoomPoint*)size) ? (byte)1 : (byte)0;

        private static byte GlyphOf(void* context, LoomString name, void* glyph) => Of(context).AnswerGlyph(name, (LoomNativeGlyph*)glyph) ? (byte)1 : (byte)0;
    }
}
