using System;
using System.Runtime.InteropServices;
using System.Threading;

namespace Loom
{
    internal sealed class Input
    {
        private readonly nint _window;
        private readonly double _scale;

        public Input(nint window)
        {
            _window = window;
            _scale = ScaleOf(window);
            SetForegroundWindow(window);
            InitializeTouchInjection(1, 1);
        }

        public double Scale => _scale;

        public static double ScaleOf(nint window) => GetDpiForWindow(window) / 96.0;

        public (int X, int Y) Screen(double x, double y)
        {
            var point = new Point { X = (int)Math.Round(x * _scale), Y = (int)Math.Round(y * _scale) };
            ClientToScreen(_window, ref point);
            return (point.X, point.Y);
        }

        public void Move(double x, double y)
        {
            var (a, b) = Screen(x, y);
            SetCursorPos(a, b);
            mouse_event(1, 1, 0, 0, 0);
            Thread.Sleep(60);
        }

        public void Button(bool down, bool right = false)
        {
            mouse_event(right ? (down ? 8u : 16u) : (down ? 2u : 4u), 0, 0, 0, 0);
            Thread.Sleep(30);
        }

        public void Click(double x, double y, bool right = false)
        {
            Move(x, y);
            Button(true, right);
            Button(false, right);
            Thread.Sleep(250);
        }

        public void Wheel(int notches)
        {
            for (int i = 0; i < Math.Abs(notches); i++)
            {
                mouse_event(0x800, 0, 0, Math.Sign(notches) * 120, 0);
                Thread.Sleep(30);
            }

            Thread.Sleep(700);
        }

        public void Spin(int notches, int pause = 120)
        {
            mouse_event(0x800, 0, 0, notches * 120, 0);
            Thread.Sleep(pause);
        }

        public void Type(string text)
        {
            foreach (var one in text)
            {
                var inputs = new[] { new Typed { Type = 1, Scan = one, Flags = 4 }, new Typed { Type = 1, Scan = one, Flags = 6 } };
                SendInput(2, inputs, Marshal.SizeOf<Typed>());
                Thread.Sleep(40);
            }

            Thread.Sleep(200);
        }

        public void Key(params int[] keys)
        {
            foreach (var key in keys)
            {
                keybd_event((byte)key, (byte)MapVirtualKey((uint)key, 0), 0, 0);
            }

            for (int i = keys.Length - 1; i >= 0; i--)
            {
                keybd_event((byte)keys[i], (byte)MapVirtualKey((uint)keys[i], 0), 2, 0);
            }

            Thread.Sleep(150);
        }

        public void Drag(double x0, double y0, double x1, double y1)
        {
            Finger(x0, y0, 0x10006);
            for (int i = 1; i <= 20; i++)
            {
                Thread.Sleep(10);
                Finger(x0 + (x1 - x0) * i / 20, y0 + (y1 - y0) * i / 20, 0x20006);
            }

            Finger(x1, y1, 0x40000);
            Thread.Sleep(1500);
        }

        public void Tap(double x, double y)
        {
            Finger(x, y, 0x10006);
            Thread.Sleep(50);
            Finger(x, y, 0x40000);
            Thread.Sleep(400);
        }

        private void Finger(double x, double y, int flags)
        {
            var (a, b) = Screen(x, y);
            var touch = new Touch { Type = 2, Flags = flags, Pixel = new Point { X = a, Y = b }, Mask = 7, Orientation = 90, Pressure = 32000 };
            touch.Contact = new Rect { Left = a - 2, Top = b - 2, Right = a + 2, Bottom = b + 2 };
            if (!InjectTouchInput(1, ref touch))
            {
                Check.Log("touch failed " + Marshal.GetLastWin32Error());
            }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Point
        {
            public int X, Y;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Rect
        {
            public int Left, Top, Right, Bottom;
        }

        [StructLayout(LayoutKind.Explicit, Size = 40)]
        private struct Typed
        {
            [FieldOffset(0)]
            public int Type;

            [FieldOffset(8)]
            public ushort Key;

            [FieldOffset(10)]
            public ushort Scan;

            [FieldOffset(12)]
            public int Flags;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Touch
        {
            public int Type;
            public uint Id, Frame;
            public int Flags;
            public nint Source, Target;
            public Point Pixel, Himetric, PixelRaw, HimetricRaw;
            public uint Time, History;
            public int InputData;
            public uint Keys;
            public ulong Counter;
            public int Change, Padding;
            public int TouchFlags, Mask;
            public Rect Contact, Raw;
            public uint Orientation, Pressure;
        }

        [DllImport("user32")]
        private static extern uint GetDpiForWindow(nint window);

        [DllImport("user32")]
        private static extern bool SetForegroundWindow(nint window);

        [DllImport("user32")]
        private static extern bool ClientToScreen(nint window, ref Point point);

        [DllImport("user32")]
        private static extern bool SetCursorPos(int x, int y);

        [DllImport("user32")]
        private static extern void mouse_event(uint flags, int x, int y, int data, nint extra);

        [DllImport("user32")]
        private static extern void keybd_event(byte key, byte scan, uint flags, nint extra);

        [DllImport("user32", SetLastError = true)]
        private static extern uint SendInput(uint count, Typed[] inputs, int size);

        [DllImport("user32")]
        private static extern uint MapVirtualKey(uint code, uint type);

        [DllImport("user32")]
        private static extern bool InitializeTouchInjection(uint count, uint mode);

        [DllImport("user32", SetLastError = true)]
        private static extern bool InjectTouchInput(uint count, ref Touch touch);
    }
}
