#nullable enable

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;

namespace Loom
{
    public sealed class LoomUnhandledExceptionEventArgs(Exception exception) : EventArgs
    {
        public Exception Exception { get; } = exception;

        public bool Handled { get; set; }
    }

    public sealed class LoomPageFaultEventArgs(in LoomFault fault) : EventArgs
    {
        public LoomFaultKind Kind { get; } = fault.Kind;

        public LoomFaultStops Stops { get; } = fault.Stops;

        public string Page { get; } = fault.Page.ToString();

        public string Component { get; } = fault.Component.ToString();

        public string File { get; } = fault.At.File.ToString();

        public int Line { get; } = (int)fault.At.Line;

        public string Message { get; } = fault.Message.ToString();

        public string Details { get; } = fault.Details.ToString();

        public override string ToString() => $"{File}:{Line}: {Message}";
    }

    public abstract unsafe partial class LoomView
    {
        public static event EventHandler<LoomUnhandledExceptionEventArgs>? UnhandledException;

        public static event EventHandler<LoomPageFaultEventArgs>? PageFault;

        internal static partial void Answer(LoomApp* app, LoomPresenterAssets* assets)
        {
            app->ReadRows = (delegate* unmanaged[Cdecl]<void*, LoomCaller*, ulong, ulong, ulong, LoomAnswer*, void>)&ReadRows;
            app->RowWithKey = (delegate* unmanaged[Cdecl]<void*, LoomCaller*, ulong, LoomValue*, ulong*, LoomRowPlace>)&RowWithKey;
            app->String = (delegate* unmanaged[Cdecl]<void*, LoomString, LoomString, LoomValue*, nuint, LoomAnswer*, void>)&String;
            app->Format = (delegate* unmanaged[Cdecl]<void*, LoomString, uint, LoomValue*, nuint, LoomAnswer*, void>)&Format;
            app->Call = (delegate* unmanaged[Cdecl]<void*, LoomCaller*, uint, LoomValue*, nuint, LoomAnswer*, void>)&Call;
            app->Subscribe = (delegate* unmanaged[Cdecl]<void*, LoomCaller*, ulong, uint, LoomValue*, nuint, LoomAnswer*, void>)&Subscribe;
            app->Unsubscribe = (delegate* unmanaged[Cdecl]<void*, ulong, void>)&Unsubscribe;
            app->Fault = (delegate* unmanaged[Cdecl]<void*, LoomFault*, void>)&Fault;
            app->Measure = (delegate* unmanaged[Cdecl]<void*, LoomCaller*, LoomMeasure*, LoomTextSize*, byte>)&Measure;
            assets->Glyph = (delegate* unmanaged[Cdecl]<void*, LoomString, LoomNativeGlyph*, byte>)&GlyphOf;
        }

        private static partial void Connect(LoomPresenterApp* host, bool hasContents)
        {
            host->Event = (delegate* unmanaged[Cdecl]<void*, LoomEvent*, void>)&Event;
            host->UpdateFailed = (delegate* unmanaged[Cdecl]<void*, LoomStatus, LoomString, void>)&UpdateFailed;

            if (hasContents)
            {
                host->Make = (delegate* unmanaged[Cdecl]<void*, LoomItem*, nint>)&Make;
                host->Change = (delegate* unmanaged[Cdecl]<void*, LoomItem*, byte>)&Change;
                host->Drop = (delegate* unmanaged[Cdecl]<void*, ulong, void>)&Drop;
                host->Playable = (delegate* unmanaged[Cdecl]<void*, ulong, byte, void>)&Playable;
            }
        }

        public static nint ToNative(object? value) => LoomNative.ToNative(value);

        internal static nint GraphicsNow()
        {
            Exception fault;
            try
            {
                return ToNative(GraphicsDevice?.Invoke());
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(null, fault);
            return 0;
        }

        private static void Report(LoomView? view, Exception error)
        {
            var args = new LoomUnhandledExceptionEventArgs(error);
            UnhandledException?.Invoke(view, args);
            if (!args.Handled)
            {
                ExceptionDispatchInfo.Throw(error);
            }
        }

        private void Refuse(LoomAnswer* answer, Exception error)
        {
            var mark = _arena.Mark();
            LoomNative.loom_answer_failed(answer, _arena.String(Words(error)));
            _arena.Rewind(mark);
        }

        private static string Words(Exception error)
        {
            try
            {
                return error.Message ?? "";
            }
            catch (Exception)
            {
                return error.GetType().Name;
            }
        }

        private static void Tell(LoomView? view, LoomPageFaultEventArgs fault)
        {
            if (PageFault == null)
            {
                Debug.WriteLine($"{fault} ({fault.Details})");
                return;
            }

            try
            {
                PageFault.Invoke(view, fault);
            }
            catch (Exception error)
            {
                TellUnhandled(view, error);
            }
        }

        private static void TellUnhandled(LoomView? view, Exception error)
        {
            if (UnhandledException == null)
            {
                Debug.WriteLine(error);
                return;
            }

            try
            {
                UnhandledException.Invoke(view, new LoomUnhandledExceptionEventArgs(error));
            }
            catch (Exception again)
            {
                Debug.WriteLine(again);
            }
        }

        private void AnswerEachRow(ulong list, ulong first, ulong count, LoomAnswer* answer, Exception error)
        {
            var errors = new List<Exception>();
            var mark = _arena.Mark();
            try
            {
                count = Rows(list, first, count);
            }
            catch (Exception)
            {
                Refuse(answer, error);
                Report(this, error);
                return;
            }

            var rows = _arena.Values((int)count);
            for (ulong i = 0; i < count; i++)
            {
                rows[i] = default;
                try
                {
                    var row = OnRows(list, first + i, 1);
                    if (row.Kind == LoomValueKind.Items && row.Items.Size == 1)
                    {
                        rows[i] = row.Items.Data[0];
                    }
                }
                catch (Exception again)
                {
                    LoomNative.loom_answer_row_failed(answer, i, _arena.String(Words(again)));
                    errors.Add(again);
                }
            }

            var value = LoomValue.List(rows, (int)count);
            LoomNative.loom_answer(answer, &value);
            _arena.Rewind(mark);

            if (errors.Count == 0)
            {
                errors.Add(error);
            }

            foreach (var each in errors)
            {
                Report(this, each);
            }
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Fault(void* context, LoomFault* fault) => Tell(fault->Tag != 0 ? Of((void*)fault->Tag) : null, new LoomPageFaultEventArgs(*fault));

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Event(void* context, LoomEvent* e)
        {
            var view = Of(context);
            if (view.IsClosing)
            {
                return;
            }

            Exception fault;
            try
            {
                view.Hear(e);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void UpdateFailed(void* context, LoomStatus status, LoomString message)
        {
            var view = Of(context);
            if (view.IsClosing)
            {
                return;
            }

            Exception fault;
            try
            {
                view.OnUpdateFailed(status, message.ToString());
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte GlyphOf(void* context, LoomString name, LoomNativeGlyph* glyph)
        {
            var asked = LoomContext.Of(context);
            Exception fault;
            try
            {
                return AnswerGlyph(asked.Glyphs, name, glyph) ? (byte)1 : (byte)0;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(null, fault);
            return 0;
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void ReadRows(void* context, LoomCaller* caller, ulong list, ulong first, ulong count, LoomAnswer* answer)
        {
            var view = Of(caller);
            if (view.IsClosing)
            {
                return;
            }

            Exception fault;
            try
            {
                view.AnswerRows(list, first, count, answer);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            view.AnswerEachRow(list, first, count, answer, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static LoomRowPlace RowWithKey(void* context, LoomCaller* caller, ulong list, LoomValue* key, ulong* row)
        {
            var view = Of(caller);
            if (view.IsClosing)
            {
                return LoomRowPlace.Unknown;
            }

            Exception fault;
            try
            {
                return view.OnRowWithKey(view.RowCount(list) < 0 ? list : (uint)list, in *key, out *row);
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
            return LoomRowPlace.Unknown;
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void String(void* context, LoomString language, LoomString key, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var asked = LoomContext.Of(context);
            Exception fault;
            try
            {
                AnswerString(asked.Texts, key, arguments, count, answer);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(null, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Call(void* context, LoomCaller* caller, uint function, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var view = Of(caller);
            if (view.IsClosing)
            {
                return;
            }

            Exception fault;
            try
            {
                view.AnswerCall(function, arguments, count, answer);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            view.Refuse(answer, fault);
            Report(view, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Subscribe(void* context, LoomCaller* caller, ulong subscription, uint function, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var view = Of(caller);
            if (view.IsClosing)
            {
                return;
            }

            Exception fault;
            try
            {
                view.Subscribe(subscription, function, arguments, count, answer);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            view.Refuse(answer, fault);
            Report(view, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Unsubscribe(void* context, ulong subscription)
        {
            var view = LoomContext.Of(context).Unfollow(subscription);
            Exception fault;
            try
            {
                view?.Unsubscribe(subscription);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Format(void* context, LoomString language, uint format, LoomValue* arguments, nuint count, LoomAnswer* answer)
        {
            var asked = LoomContext.Of(context);
            Exception fault;
            try
            {
                AnswerFormat(asked.Texts, format, arguments, count, answer);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(null, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static nint Make(void* context, LoomItem* item)
        {
            var view = Of(context);
            if (view.IsClosing)
            {
                return 0;
            }

            Exception fault;
            try
            {
                return view.Contents!.Make(view, item);
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
            return 0;
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte Change(void* context, LoomItem* item)
        {
            var view = Of(context);
            if (view.IsClosing)
            {
                return 1;
            }

            Exception fault;
            try
            {
                return view.Contents!.Change(view, item) ? (byte)1 : (byte)0;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
            return 0;
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Drop(void* context, ulong item)
        {
            var view = Of(context);
            Exception fault;
            try
            {
                view.Contents!.Drop(view, item);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Playable(void* context, ulong item, byte playable)
        {
            var view = Of(context);
            if (view.IsClosing)
            {
                return;
            }

            Exception fault;
            try
            {
                view.Contents!.Playable(view, item, playable != 0);
                return;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }

            Report(view, fault);
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte Measure(void* context, LoomCaller* caller, LoomMeasure* what, LoomTextSize* size)
        {
            var view = Of(caller);
            if (view.IsClosing)
            {
                return 0;
            }

            Exception fault;
            view._context.Measure(view);
            try
            {
                return view.Contents!.Measure(what, out *size) ? (byte)1 : (byte)0;
            }
            catch (Exception error) when (UnhandledException != null)
            {
                fault = error;
            }
            finally
            {
                view._context.Measured();
            }

            Report(view, fault);
            return 0;
        }
    }
}
