using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Point = Windows.Foundation.Point;

namespace Loom
{
    internal sealed class Input
    {
        private const uint Moves = 0, Downs = 1, Ups = 2, Wheels = 3, Leaves = 4, Cancels = 5;
        private const uint Mouse = 0, Touch = 1;
        private const int ShiftKey = 0x10, ControlKey = 0x11, AltKey = 0x12;

        private readonly MainWindow _window;
        private readonly Check _check;
        private readonly nint _handle;
        private readonly double _scale;
        private Point _at;
        private bool _inside;
        private bool _captured;
        private uint _held;
        private UIElement _pressed;
        private ScrollViewer _scrolled;
        private double _scrolledTo;

        public Input(MainWindow window, Check check, nint handle)
        {
            _window = window;
            _check = check;
            _handle = handle;
            _scale = ScaleOf(handle);
            SetForegroundWindow(handle);
        }

        public double Scale => _scale;

        public static double ScaleOf(nint window) => GetDpiForWindow(window) / 96.0;

        public (int X, int Y) Screen(double x, double y)
        {
            var point = new ClientPoint { X = (int)Math.Round(x * _scale), Y = (int)Math.Round(y * _scale) };
            ClientToScreen(_handle, ref point);
            return (point.X, point.Y);
        }

        public void Move(double x, double y)
        {
            _check.Ui(() => Moved(new Point(x, y)));
            Thread.Sleep(60);
        }

        public void Button(bool down, bool right = false)
        {
            _check.Ui(() => Pressed(down, right ? 1u : 0u));
            Thread.Sleep(30);
        }

        public void Forget()
        {
            _check.Ui(() =>
            {
                _captured = false;
                _inside = false;
                _held = 0;
                _pressed = null;
            });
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
                _check.Ui(() => Wheeled(Math.Sign(notches)));
                Thread.Sleep(30);
            }

            Thread.Sleep(700);
            Settle();
        }

        private void Settle()
        {
            var (x, y) = Screen(0, 0);
            var (right, bottom) = Screen(620, 850);
            byte[] Picture()
            {
                using var bitmap = new Bitmap(right - x, bottom - y);
                using (var graphics = Graphics.FromImage(bitmap))
                {
                    graphics.CopyFromScreen(x, y, 0, 0, bitmap.Size);
                }

                var data = bitmap.LockBits(new Rectangle(0, 0, bitmap.Width, bitmap.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
                var bytes = new byte[data.Stride * data.Height];
                Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
                bitmap.UnlockBits(data);
                return bytes;
            }

            var before = Picture();
            for (int i = 0; i < 50; i++)
            {
                Thread.Sleep(100);
                var now = Picture();
                if (now.AsSpan().SequenceEqual(before))
                {
                    return;
                }

                before = now;
            }
        }

        public void Spin(int notches, int pause = 120)
        {
            _check.Ui(() => Wheeled(notches));
            Thread.Sleep(pause);
        }

        public void Type(string text)
        {
            foreach (var unit in text)
            {
                _check.Ui(() => PostMessage(Focused(), 0x102, unit, 1));
                Thread.Sleep(40);
            }

            Thread.Sleep(200);
        }

        public void Key(params int[] keys)
        {
            _check.Ui(() =>
            {
                var target = Focused();
                Hold(keys, true);
                foreach (var key in keys)
                {
                    Post(target, key, true);
                }

                for (int i = keys.Length - 1; i >= 0; i--)
                {
                    Post(target, keys[i], false);
                }
            });
            Thread.Sleep(100);
            _check.Ui(() => Hold(keys, false));
            Thread.Sleep(50);
        }

        public void Repeat(int key, int times)
        {
            _check.Ui(() =>
            {
                var target = Focused();
                Post(target, key, true);
                for (int i = 0; i < times; i++)
                {
                    Post(target, key, true, true);
                }

                Post(target, key, false);
            });
            Thread.Sleep(150);
        }

        public void Send(int key)
        {
            var target = Focused();
            Post(target, key, true);
            Post(target, key, false);
        }

        private nint Focused()
        {
            var focused = GetFocus();
            if (focused != 0)
            {
                return focused;
            }

            nint found = 0;
            EnumChildWindows(_handle, (child, _) =>
            {
                var name = new System.Text.StringBuilder(64);
                GetClassName(child, name, name.Capacity);
                found = name.ToString() == "InputSiteWindowClass" ? child : 0;
                return found == 0;
            }, 0);
            return found;
        }

        private static void Hold(int[] keys, bool down)
        {
            var state = new byte[256];
            GetKeyboardState(state);
            foreach (var key in keys.Where(x => x is ShiftKey or ControlKey or AltKey))
            {
                var sided = key switch { ShiftKey => 0xa0, ControlKey => 0xa2, _ => 0xa4 };
                state[key] = state[sided] = down ? (byte)0x80 : (byte)0;
            }

            SetKeyboardState(state);
        }

        private static void Post(nint target, int key, bool down, bool again = false)
        {
            var scan = MapVirtualKey((uint)key, 0);
            var extended = key is 0x5d or 0x2d or 0x2e or 0x21 or 0x22 or 0x23 or 0x24 or 0x25 or 0x26 or 0x27 or 0x28 ? 1u << 24 : 0;
            var flags = 1u | scan << 16 | extended | (down ? again ? 1u << 30 : 0 : 3u << 30);
            PostMessage(target, down ? 0x100u : 0x101u, (nint)key, (nint)flags);
        }

        private LoomPresenter Page => _window.Presenter;

        private Point Within(Point at) => Page.Element.TransformToVisual(null).Inverse.TransformPoint(at);

        public static bool IsInside(DependencyObject element, DependencyObject outer)
        {
            for (var at = element; at != null; at = VisualTreeHelper.GetParent(at))
            {
                if (at == outer)
                {
                    return true;
                }
            }

            return false;
        }

        private static bool Takes(DependencyObject element) =>
            element is ButtonBase or TextBox or PasswordBox or RichEditBox or ToggleSwitch or RangeBase;

        private (UIElement Control, bool Page) Under(Point at)
        {
            var host = Page?.Element;
            var top = VisualTreeHelper.FindElementsInHostCoordinates(at, _window.Root).FirstOrDefault();
            for (DependencyObject element = top; element != null && element != host; element = VisualTreeHelper.GetParent(element))
            {
                if (Takes(element))
                {
                    return ((UIElement)element, host != null && IsInside(element, host));
                }
            }

            if (host == null || host.Visibility != Visibility.Visible || host.XamlRoot == null)
            {
                return (null, false);
            }

            var within = Within(at);
            return (null, within.X >= 0 && within.Y >= 0 && within.X < host.ActualWidth && within.Y < host.ActualHeight);
        }

        private uint Pretend(uint action, uint button, Point at, double wheel = 0, bool handled = false, uint kind = Mouse)
        {
            var page = Page;
            if (page == null)
            {
                return 0;
            }

            var within = Within(at);
            return loom_presenter_pretend_pointer(page.Handle, kind, action, button, 0, new Spot { X = within.X, Y = within.Y }, new Spot { Y = wheel }, handled);
        }

        public void Finger(uint action, double x, double y)
        {
            _check.Ui(() => Pretend(action, 0, new Point(x, y), kind: Touch));
            Thread.Sleep(60);
        }

        private void Moved(Point at)
        {
            _at = at;
            var (control, page) = Under(at);
            if (page || _captured)
            {
                Pretend(Moves, 0, at, 0, page && control != null);
            }
            else if (_inside)
            {
                Pretend(Leaves, 0, at);
            }

            _inside = page;
        }

        private void Pressed(bool down, uint button)
        {
            var (control, page) = Under(_at);
            if (down)
            {
                _pressed = control;
                if (page)
                {
                    _held |= 1u << (int)button;
                    _captured = control == null;
                    Pretend(Downs, button, _at, 0, control != null);
                }

                if (control is Control focusable)
                {
                    focusable.Focus(FocusState.Pointer);
                }

                return;
            }

            if (page || _captured)
            {
                _held &= ~(1u << (int)button);
                Pretend(Ups, button, _at, 0, page && control != null);
                if (_captured && _held == 0)
                {
                    _captured = false;
                    Pretend(Cancels, button, _at);
                    if (!page)
                    {
                        Pretend(Leaves, button, _at);
                        _inside = false;
                    }
                }
            }

            if (control != null && control == _pressed && button == 0)
            {
                Activate(control);
            }

            _pressed = null;
        }

        private static void Activate(UIElement control)
        {
            var peer = FrameworkElementAutomationPeer.CreatePeerForElement(control);
            switch (peer?.GetPattern(PatternInterface.Invoke) ?? peer?.GetPattern(PatternInterface.Toggle) ?? peer?.GetPattern(PatternInterface.SelectionItem))
            {
                case IInvokeProvider invoke:
                    invoke.Invoke();
                    break;
                case IToggleProvider toggle:
                    toggle.Toggle();
                    break;
                case ISelectionItemProvider item:
                    item.Select();
                    break;
            }
        }

        private void Wheeled(int notches)
        {
            var (control, page) = Under(_at);
            if (page)
            {
                Pretend(Wheels, 0, _at, -notches, control != null);
                return;
            }

            var top = VisualTreeHelper.FindElementsInHostCoordinates(_at, _window.Root).FirstOrDefault();
            for (DependencyObject element = top; element != null; element = VisualTreeHelper.GetParent(element))
            {
                if (element is ScrollViewer scroller)
                {
                    bool same = scroller == _scrolled && Math.Abs(scroller.VerticalOffset - _scrolledTo) < 400;
                    var from = same ? _scrolledTo : scroller.VerticalOffset;
                    _scrolled = scroller;
                    _scrolledTo = Math.Clamp(from - notches * 48, 0, scroller.ScrollableHeight);
                    scroller.ChangeView(null, _scrolledTo, null, false);
                    return;
                }
            }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct ClientPoint
        {
            public int X, Y;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Spot
        {
            public double X, Y;
        }

        [DllImport("loom_presenter")]
        private static extern uint loom_presenter_pretend_pointer(nint presenter, uint kind, uint action, uint button, uint modifiers, Spot at, Spot wheel,
            [MarshalAs(UnmanagedType.U1)] bool handled);

        private delegate bool EachWindow(nint window, nint context);

        [DllImport("user32")]
        private static extern nint GetFocus();

        [DllImport("user32")]
        private static extern bool EnumChildWindows(nint parent, EachWindow each, nint context);

        [DllImport("user32", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(nint window, System.Text.StringBuilder name, int capacity);

        [DllImport("user32")]
        private static extern bool GetKeyboardState(byte[] state);

        [DllImport("user32")]
        private static extern bool SetKeyboardState(byte[] state);

        [DllImport("user32", EntryPoint = "PostMessageW")]
        private static extern bool PostMessage(nint window, uint message, nint wide, nint lengthy);

        [DllImport("user32")]
        private static extern uint MapVirtualKey(uint code, uint type);

        [DllImport("user32")]
        private static extern uint GetDpiForWindow(nint window);

        [DllImport("user32")]
        private static extern bool SetForegroundWindow(nint window);

        [DllImport("user32")]
        private static extern bool ClientToScreen(nint window, ref ClientPoint point);
    }
}
