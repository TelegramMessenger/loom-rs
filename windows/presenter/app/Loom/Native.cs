using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace Loom
{
    public enum LoomStatus : uint
    {
        Ok,
        BadCall,
        BadPage,
        PageFailed
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomString
    {
        public byte* Data;
        public nuint Size;

        public readonly ReadOnlySpan<byte> Span => new(Data, (int)Size);

        public readonly bool Is(ReadOnlySpan<byte> text) => Span.SequenceEqual(text);

        public override readonly string ToString() => Encoding.UTF8.GetString(Span);
    }

    public enum LoomValueKind : uint
    {
        None,
        Bool,
        Int,
        Number,
        String,
        Items,
        Record,
        LongList
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomValues
    {
        public LoomValue* Data;
        public nuint Size;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomFields
    {
        public LoomField* Data;
        public nuint Size;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomLongList
    {
        public ulong Id;
        public ulong Size;
    }

    [StructLayout(LayoutKind.Explicit)]
    public unsafe struct LoomValue
    {
        [FieldOffset(0)] public LoomValueKind Kind;
        [FieldOffset(8)] public byte Boolean;
        [FieldOffset(8)] public long Integer;
        [FieldOffset(8)] public double Number;
        [FieldOffset(8)] public LoomString String;
        [FieldOffset(8)] public LoomValues Items;
        [FieldOffset(8)] public LoomFields Record;
        [FieldOffset(8)] public LoomLongList LongList;

        public static LoomValue From(bool value) => new() { Kind = LoomValueKind.Bool, Boolean = value ? (byte)1 : (byte)0 };

        public static LoomValue From(long value) => new() { Kind = LoomValueKind.Int, Integer = value };

        public static LoomValue From(double value) => new() { Kind = LoomValueKind.Number, Number = value };

        public static LoomValue From(LoomString value) => new() { Kind = LoomValueKind.String, String = value };

        public override readonly string ToString() => Kind switch
        {
            LoomValueKind.Bool => Boolean != 0 ? "true" : "false",
            LoomValueKind.Int => Integer.ToString(),
            LoomValueKind.Number => Number.ToString("0.###"),
            LoomValueKind.String => String.ToString(),
            _ => Kind.ToString()
        };
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomField
    {
        public LoomString Name;
        public LoomValue Value;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomCurve
    {
        public uint Kind;
        public fixed double Values[4];
    }

    public enum LoomEventKind : uint
    {
        Call,
        Named,
        Scroll,
        Focus,
        Cancel,
        Failed
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomEvent
    {
        public LoomEventKind Kind;
        public uint Function;
        public ulong Call;
        public LoomString Name;
        public LoomValue* Arguments;
        public nuint ArgumentCount;
        public ulong Item;
        public double To;
        public double Duration;
        public LoomCurve Curve;
    }

    public struct LoomAnswer
    {
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomApp
    {
        public void* Context;
        public void* MeasureText;
        public void* TextAt;
        public void* ForgetText;
        public void* Measure;
        public delegate* unmanaged[Cdecl]<void*, uint, LoomValue*, nuint, LoomAnswer*, void> Call;
        public delegate* unmanaged[Cdecl]<void*, ulong, uint, LoomValue*, nuint, LoomAnswer*, void> Subscribe;
        public delegate* unmanaged[Cdecl]<void*, ulong, void> Unsubscribe;
        public delegate* unmanaged[Cdecl]<void*, ulong, ulong, ulong, LoomAnswer*, void> ReadRows;
        public delegate* unmanaged[Cdecl]<void*, LoomString, LoomValue*, nuint, LoomAnswer*, void> String;
        public delegate* unmanaged[Cdecl]<void*, uint, LoomValue*, nuint, LoomAnswer*, void> Format;
        public void* Wake;
        public LoomString* Functions;
        public nuint FunctionCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomPixels
    {
        public void* Pixels;
        public uint Width;
        public uint Height;
        public uint Stride;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomPresenterApp
    {
        public void* Context;
        public delegate* unmanaged[Cdecl]<void*, LoomEvent*, void> Event;
        public delegate* unmanaged[Cdecl]<void*, LoomString, LoomPixels*, byte> Image;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomNamedColor
    {
        public LoomString Name;
        public uint Color;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomFont
    {
        public LoomString Family;
        public double Size;
        public uint Weight;
        public uint Flags;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomNamedFont
    {
        public LoomString Name;
        public LoomFont Font;
        public double LineHeight;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomTheme
    {
        public LoomNamedColor* Colors;
        public nuint ColorCount;
        public LoomNamedFont* Fonts;
        public nuint FontCount;
        public byte Dark;
        public byte RightToLeft;
        public byte LessMotion;
        public byte ScreenReader;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomCompile
    {
        public LoomString Source;
        public LoomString Name;
        public LoomString Prelude;
        public LoomString* Libraries;
        public nuint LibraryCount;
        public void* Context;
        public void* Module;
    }

    internal static unsafe partial class LoomNative
    {
        private const string Library = "loom_presenter";

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_page_compile(LoomCompile* compile, nint* page);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_page_free(nint page);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomStatus loom_view_set(nint view, double now, LoomString name, LoomValue* value);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial LoomString loom_error();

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
        public static partial void loom_presenter_refresh(nint presenter);

        [LibraryImport(Library)]
        [UnmanagedCallConv(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static partial void loom_presenter_close(nint presenter);
    }
}
