#nullable enable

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
        Failed,
        NotReady,
        Gone
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomString
    {
        public byte* Data;
        public nuint Size;

        public readonly ReadOnlySpan<byte> Span => new(Data, (int)Size);

        public readonly bool Is(ReadOnlySpan<byte> text) => Span.SequenceEqual(text);

        public static LoomString Constant(ReadOnlySpan<byte> text) => new() { Data = (byte*)Unsafe.AsPointer(ref MemoryMarshal.GetReference(text)), Size = (nuint)text.Length };

        public override readonly string ToString() => Size == 0 ? string.Empty : Encoding.UTF8.GetString(Data, (int)Size);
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

        public static LoomValue From(DateTimeOffset value) => From(value.ToUnixTimeMilliseconds() / 1000.0);

        public static LoomValue From(LoomString value) => new() { Kind = LoomValueKind.String, String = value };

        public static LoomValue List(LoomValue* items, int count) => new() { Kind = LoomValueKind.Items, Items = new LoomValues { Data = items, Size = (nuint)count } };

        public static LoomValue Fields(LoomField* fields, int count) => new() { Kind = LoomValueKind.Record, Record = new LoomFields { Data = fields, Size = (nuint)count } };

        public static LoomValue Long(ulong id, ulong size) => new() { Kind = LoomValueKind.LongList, LongList = new LoomLongList { Id = id, Size = size } };

        public readonly bool ToBoolean() => Kind == LoomValueKind.Bool && Boolean != 0;

        public readonly long ToInt64() => Kind switch
        {
            LoomValueKind.Int => Integer,
            LoomValueKind.Number => (long)Number,
            _ => 0
        };

        public readonly double ToDouble() => Kind switch
        {
            LoomValueKind.Int => Integer,
            LoomValueKind.Number => Number,
            _ => 0
        };

        public readonly string? ToText() => Kind == LoomValueKind.String ? String.ToString() : null;

        public readonly DateTimeOffset ToMoment()
        {
            var milliseconds = Math.Round(ToDouble() * 1000);
            return !(milliseconds > DateTimeOffset.MinValue.ToUnixTimeMilliseconds()) ? DateTimeOffset.MinValue
                : milliseconds >= DateTimeOffset.MaxValue.ToUnixTimeMilliseconds() ? DateTimeOffset.MaxValue
                : DateTimeOffset.FromUnixTimeMilliseconds((long)milliseconds);
        }

        public readonly int Count => Kind switch
        {
            LoomValueKind.Items => (int)Items.Size,
            LoomValueKind.Record => (int)Record.Size,
            _ => 0
        };

        public readonly LoomValue this[int index] => Kind == LoomValueKind.Items && (uint)index < Items.Size ? Items.Data[index] : default;

        public readonly LoomValue this[ReadOnlySpan<byte> name]
        {
            get
            {
                for (int i = 0; Kind == LoomValueKind.Record && i < Count; i++)
                {
                    if (Record.Data[i].Name.Is(name))
                    {
                        return Record.Data[i].Value;
                    }
                }

                return default;
            }
        }

        public readonly LoomValue At(int index, out string name)
        {
            var field = Record.Data[index];
            name = field.Name.ToString();
            return field.Value;
        }

        public readonly T[] Room<T>() => new T[Count];

        public readonly bool IsText(ReadOnlySpan<byte> text) => Kind == LoomValueKind.String && String.Is(text);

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

        public LoomField(LoomString name, LoomValue value)
        {
            Name = name;
            Value = value;
        }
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
        Failed,
        State
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomEvent
    {
        public LoomEventKind Kind;
        public uint Function;
        public ulong Root;
        public ulong Port;
        public ulong Tag;
        public ulong Call;
        public LoomString Name;
        public LoomValue* Arguments;
        public nuint ArgumentCount;
        public ulong Item;
        public double To;
        public double Duration;
        public LoomCurve Curve;
        public double Until;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomPoint
    {
        public double X;
        public double Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomRect
    {
        public double X;
        public double Y;
        public double Width;
        public double Height;
    }

    public enum LoomItemKind : uint
    {
        Group,
        Text,
        Image,
        Path,
        Control,
        Field,
        Content,
        Scroll,
        Scene
    }

    [Flags]
    public enum LoomItemFlags : uint
    {
        Leaving = 1,
        Disabled = 2,
        Hovered = 4,
        Pressed = 8,
        Focused = 16,
        TakesFocus = 32,
        OnModel = 64,
        RightToLeft = 128
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomContent
    {
        public LoomString Name;
        public uint Tint;
        public LoomRect Bounds;
        public double TextScale;
        public LoomString Language;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomFieldItem
    {
        public LoomString Text;
        public LoomString Placeholder;
        public LoomString Look;
        public LoomFont Font;
        public uint Color;
        public uint MaxLines;
        public uint MaxLength;
        public byte Secret;
        public LoomRect Bounds;
        public double TextScale;
        public LoomString Language;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomItem
    {
        public ulong Id;
        public LoomItemKind Kind;
        public LoomItemFlags Flags;
        public LoomRect Frame;
        public LoomString Name;
        public void* Style;
        public void* Sticky;
        public void* Lift;
        public void* Swipe;
        public void* Animations;
        public nuint AnimationCount;
        public LoomValue* Modifiers;
        public void* As;

        public readonly LoomContent* Content => Kind == LoomItemKind.Content ? (LoomContent*)As : null;

        public readonly LoomFieldItem* Field => Kind == LoomItemKind.Field ? (LoomFieldItem*)As : null;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomMeasure
    {
        public LoomItemKind Kind;
        public void* As;
        public double MaxWidth;
        public double MaxHeight;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomTextSize
    {
        public double Width;
        public double Height;
        public double Baseline;
        public double LastBaseline;
        public uint Lines;
        public double LineEnd;

        public LoomTextSize(double width, double height) : this()
        {
            Width = width;
            Height = height;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomCaller
    {
        public ulong Root;
        public ulong Port;
        public ulong Tag;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomRowChange
    {
        public ulong First;
        public ulong Removed;
        public ulong Added;
    }

    public struct LoomAnswer
    {
    }

    public enum LoomRowPlace : uint
    {
        Unknown,
        Found,
        Nowhere
    }

    public enum LoomFaultKind : uint
    {
        Index,
        Number,
        Recursion,
        Steps,
        App,
        Engine
    }

    public enum LoomFaultStops : uint
    {
        Action,
        Boundary,
        Port,
        Root
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomSource
    {
        public LoomString File;
        public uint Line;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomFault
    {
        public LoomFaultKind Kind;
        public LoomFaultStops Stops;
        public ulong Root;
        public ulong Port;
        public ulong Tag;
        public LoomString Page;
        public LoomString Component;
        public LoomSource At;
        public LoomSource Used;
        public LoomSource Engine;
        public LoomString Message;
        public LoomString Details;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomApp
    {
        public void* Context;
        public void* MeasureText;
        public void* TextAt;
        public void* ForgetText;
        public void* Measure;
        public void* Call;
        public void* Subscribe;
        public void* Unsubscribe;
        public void* ReadRows;
        public void* RowWithKey;
        public void* String;
        public void* Format;
        public void* PortAt;
        public void* Fault;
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
    public unsafe struct LoomPresenterAssets
    {
        public void* Context;
        public void* Image;
        public void* Glyph;
    }

    public enum LoomPresenterChoice : uint
    {
        Follows,
        On,
        Off
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomPresenterSurroundings
    {
        public ulong Assets;
        public LoomPresenterChoice PowerSaving;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomPresenterOwner
    {
        public void* Context;
        public void* Ended;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomPresenterApp
    {
        public void* Context;
        public void* Event;
        public void* Make;
        public void* Change;
        public void* Drop;
        public void* Playable;
        public void* UpdateFailed;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomPresenterMaterial
    {
        public LoomString Name;
        public uint Tint;
        public double TintOpacity;
        public double LuminosityOpacity;
        public uint Fallback;
        public LoomMaterialKind Kind;
        public double Saturation;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomNamedColor
    {
        public LoomString Name;
        public uint Color;
        public LoomNativeGradient* Gradient;
        public LoomString Material;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomStop
    {
        public double At;
        public uint Color;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomNativeGlyph
    {
        public LoomString Text;
        public LoomString Family;
        public double Size;
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomNativeGradient
    {
        public LoomEdge From;
        public byte Share;
        public double Length;
        public LoomStop* Stops;
        public nuint StopCount;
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

    [Flags]
    public enum LoomEnvironmentParts : uint
    {
        Dark = 1,
        HighContrast = 2,
        RightToLeft = 4,
        ReducedMotion = 8,
        PowerSaving = 16,
        TextScale = 32,
        Language = 64
    }

    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct LoomEnvironment
    {
        public LoomNamedColor* Colors;
        public nuint ColorCount;
        public LoomNamedFont* Fonts;
        public nuint FontCount;
        public LoomField* Values;
        public nuint ValueCount;
        public LoomEnvironmentParts Parts;
        public byte Dark;
        public byte HighContrast;
        public byte RightToLeft;
        public byte ReducedMotion;
        public byte PowerSaving;
        public double TextScale;
        public LoomString Language;
        public ulong Assets;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomRootSettings
    {
        public double Scale;
        public byte HalvesUp;
        public double HoldTime;
        public double DragDistance;
        public byte HoverKeepsPress;
        public byte HoverIncludesParents;
        public byte ScreenReader;
        public byte Active;
        public LoomPoint Largest;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LoomPageSwap
    {
        public nint From;
        public nint To;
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
        public uint Flags;
    }
}
