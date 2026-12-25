using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;

namespace Loom
{
    internal sealed class Fingers : IDisposable
    {
        public const int Touch = 2, Pen = 3;

        private const uint Starts = 0x10006, Stays = 0x20006, Lifts = 0x40000, Leaves = 0x20000, Hovers = 0x20002, Near = 2;
        private const int Every = 12;

        private readonly Input _input;
        private readonly int _type;
        private readonly nint _device;
        private readonly SortedDictionary<uint, (double X, double Y)> _down = new();
        private bool _hovers;

        public Fingers(Input input, int type)
        {
            if (!Allowed)
            {
                throw new InvalidOperationException("fake touches are for Windows Sandbox only");
            }

            _input = input;
            _type = type;
            _device = CreateSyntheticPointerDevice(type, type == Pen ? 1u : 2u, 3);
            if (_device == 0)
            {
                throw new System.ComponentModel.Win32Exception();
            }
        }

        public static bool Allowed => Environment.UserName == "WDAGUtilityAccount";

        public void Down(double x, double y, uint finger = 0)
        {
            _hovers = false;
            _down[finger] = (x, y);
            Send(finger, Starts);
            Thread.Sleep(Every);
        }

        public void Hold(int milliseconds)
        {
            var until = Environment.TickCount64 + milliseconds;
            while (Environment.TickCount64 < until)
            {
                Send(null, Stays);
                Thread.Sleep(Every);
            }
        }

        public void Move(double x, double y, int milliseconds, uint finger = 0)
        {
            var from = _down[finger];
            var steps = Math.Max(1, milliseconds / Every);
            for (int i = 1; i <= steps; i++)
            {
                _down[finger] = (from.X + (x - from.X) * i / steps, from.Y + (y - from.Y) * i / steps);
                Send(null, Stays);
                Thread.Sleep(Every);
            }
        }

        public void Up(uint finger = 0) => End(finger, Lifts);

        public void Rise()
        {
            Send(0, Lifts | Near);
            _hovers = true;
            Thread.Sleep(Every);
        }

        public void Leave()
        {
            Send(0, Leaves);
            _hovers = false;
            _down.Clear();
        }

        public void Dispose() => DestroySyntheticPointerDevice(_device);

        private void End(uint finger, uint how)
        {
            Send(finger, _type == Pen ? how | Near : how);
            if (_type == Pen)
            {
                Send(finger, Leaves);
            }

            _down.Remove(finger);
        }

        private void Send(uint? changed, uint how)
        {
            var contacts = _down.Select(x => Contact(x.Key, x.Value.X, x.Value.Y, x.Key == changed ? how : _hovers ? Hovers : Stays)).ToArray();
            if (!InjectSyntheticPointerInput(_device, contacts, (uint)contacts.Length))
            {
                throw new System.ComponentModel.Win32Exception();
            }
        }

        private Any Contact(uint finger, double x, double y, uint flags)
        {
            var (across, down) = _input.Screen(x, y);
            var info = new Info { Type = _type, Id = finger, Flags = flags, At = new Spot { X = across, Y = down } };
            return _type == Pen
                ? new Any { Type = _type, Pen = new PenInfo { Info = info, Mask = 1, Pressure = flags == Hovers ? 0u : 512 } }
                : new Any
                {
                    Type = _type,
                    Touch = new TouchInfo
                    {
                        Info = info,
                        Mask = 7,
                        Contact = new Edges { Left = across - 4, Top = down - 4, Right = across + 4, Bottom = down + 4 },
                        Orientation = 90,
                        Pressure = 512
                    }
                };
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Spot
        {
            public int X, Y;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Edges
        {
            public int Left, Top, Right, Bottom;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Info
        {
            public int Type;
            public uint Id, Frame, Flags;
            public nint Device, Window;
            public Spot At, Himetric, Raw, HimetricRaw;
            public uint Time, History;
            public int Data;
            public uint Keys;
            public ulong Count;
            public int Change;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct TouchInfo
        {
            public Info Info;
            public uint Flags, Mask;
            public Edges Contact, ContactRaw;
            public uint Orientation, Pressure;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct PenInfo
        {
            public Info Info;
            public uint Flags, Mask, Pressure, Rotation;
            public int TiltX, TiltY;
        }

        [StructLayout(LayoutKind.Explicit, Size = 152)]
        private struct Any
        {
            [FieldOffset(0)]
            public int Type;

            [FieldOffset(8)]
            public TouchInfo Touch;

            [FieldOffset(8)]
            public PenInfo Pen;
        }

        [DllImport("user32", SetLastError = true)]
        private static extern nint CreateSyntheticPointerDevice(int type, uint count, int feedback);

        [DllImport("user32")]
        private static extern void DestroySyntheticPointerDevice(nint device);

        [DllImport("user32", SetLastError = true)]
        private static extern bool InjectSyntheticPointerInput(nint device, [In] Any[] contacts, uint count);
    }
}
