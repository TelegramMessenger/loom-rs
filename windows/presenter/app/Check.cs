using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    internal sealed class Check
    {
        private static readonly StreamWriter _log = new(Path.Combine(AppContext.BaseDirectory, "check.txt")) { AutoFlush = true };
        private static readonly Stopwatch _clock = Stopwatch.StartNew();

        private readonly MainWindow _window;
        private readonly List<string> _said = new();
        private Input _input;
        private double _left;
        private int _failed;

        public Check(MainWindow window)
        {
            _window = window;
            _window.Said += OnSaid;
        }

        public static void Log(string text)
        {
            lock (_log)
            {
                _log.WriteLine($"{_clock.ElapsedMilliseconds,7} {text}");
            }
        }

        public void Start(Action<Check> run)
        {
            new Thread(() =>
            {
                try
                {
                    Thread.Sleep(1500);
                    _input = new Input(Ui(() => WinRT.Interop.WindowNative.GetWindowHandle(_window)));
                    _left = Ui(() => _window.Presenter.Element.TransformToVisual(_window.Root).TransformPoint(default).X);
                    Log($"scale {_input.Scale}, the page is at {_left}");
                    run(this);
                    Log(_failed == 0 ? "ALL RIGHT" : $"{_failed} WRONG");
                }
                catch (Exception e)
                {
                    Log("FAILED " + e);
                }

                Process.GetCurrentProcess().Kill();
            }) { IsBackground = true }.Start();
        }

        public void Trial()
        {
            Shot("start");
            Expect("a click", () => Click(60, 60), "tap 1");
            Expect("a double click", () => { Click(60, 60); Thread.Sleep(700); _said.Clear(); Click(60, 60, 0); Click(60, 60); }, "double");
            Expect("the right button", () => _input.Click(_left + 200, 60, true), "menu");
            for (int i = 0; i < 8; i++) Expect("a long press", () => { _input.Move(_left + 200, 60); _input.Button(true); Thread.Sleep(900); _input.Button(false); }, "long");
            Expect("a drag of the page's slider", () =>
            {
                _input.Move(_left + 16 + 122, 103);
                _input.Button(true);
                _input.Move(_left + 16 + 192, 103);
                _input.Move(_left + 16 + 262, 103);
                _input.Button(false);
            }, "slider 0.9");
            Expect("a tap on the strip", () => Click(8 + 88 + 40, 160), "strip 1");
            Thread.Sleep(600);
            Expect("a click on a row", () => Click(60, 300), "row 2");
            Expect("the wheel, then a click", () => { _input.Move(_left + 60, 400); _input.Wheel(-1); Shot("wheel"); Click(60, 300); }, "row 6");
            Expect("a finger, then a click", () => { _input.Drag(_left + 60, 600, _left + 60, 300); Shot("finger"); Click(60, 400); }, "row");
            Expect("a finger's tap", () => _input.Tap(_left + 60, 400), "row");

            Log("a tooltip of XAML's");
            _input.Move(40, 30);
            Thread.Sleep(2500);
            Shot("plain");
            Log("tooltip");
            _input.Move(_left + 60, 400);
            _input.Wheel(30);
            for (int i = 0; i < 12; i++)
            {
                _input.Move(_left + 60 + i, 60);
            }

            Thread.Sleep(1200);
            var tip = Ui(() => VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).Select(x => (x.Child as ToolTip)?.Content as string).FirstOrDefault(x => x != null));
            Right("the tooltip opens", tip == "Counts every tap", tip);
            Shot("tooltip");
            _input.Move(_left + 60, 300);
            _input.Move(_left + 64, 300);
            Thread.Sleep(300);
            Right("the tooltip closes", Ui(() => VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).Count) == 0, "still open");

            Log("keyboard");
            Ui(() => _window.Before.Focus(FocusState.Programmatic));
            _input.Key(9);
            _input.Key(9);
            Right("Tab goes into the page", Focused() is UserControl, Focused()?.ToString());
            Shot("focused");
            Expect("Enter presses the first item", () => _input.Key(13), "tap");
            _input.Key(9);
            Expect("the menu key on the second", () => _input.Key(0x5d), "menu");
            _input.Key(0x10, 9);
            _input.Key(0x10, 9);
            Right("Shift Tab goes back out", Focused() is ToggleSwitch, Focused()?.ToString());
            Ui(() => _window.After.Focus(FocusState.Programmatic));
            _input.Key(0x10, 9);
            Right("Shift Tab from after goes in", Focused() is UserControl, Focused()?.ToString());
            Shot("last");
            _input.Key(9);
            Right("Tab goes out at the end", Focused() == _window.After, Focused()?.ToString());

            Log("theme and size");
            Ui(() => _window.Presenter.Theme(true, [("text", 0xffff0000)]));
            Ui(() => _window.AppWindow.Resize(new Windows.Graphics.SizeInt32(700, 600)));
            Thread.Sleep(500);
            Shot("red");
            Expect("a click after it", () => Click(60, 60), "tap");

            Log("at rest");
            Thread.Sleep(1500);
            var before = Process.GetCurrentProcess().TotalProcessorTime;
            Thread.Sleep(3000);
            var spent = (Process.GetCurrentProcess().TotalProcessorTime - before).TotalMilliseconds;
            Right("it rests", spent < 60, $"{spent:0} ms in 3 s");
        }

        public void Openings(int times)
        {
            void Measure(string name)
            {
                for (int i = 0; i < 3; i++)
                {
                    GC.Collect();
                    GC.WaitForPendingFinalizers();
                    Thread.Sleep(100);
                }

                using var process = Process.GetCurrentProcess();
                Log($"{name}: {process.PrivateMemorySize64 / 1048576.0:0.0} MB, {process.HandleCount} handles, {process.Threads.Count} threads, {Alive()} presenters alive");
            }

            var ages = new List<WeakReference>();
            int Alive() => ages.Count(x => x.IsAlive);
            var took = new List<double>();
            for (int i = 0; i < times; i++)
            {
                if (i % Math.Max(1, times / 10) == 0)
                {
                    Measure($"after {i}");
                }

                Ui(() => { ages.Add(new WeakReference(_window.Presenter)); _window.Hide(); });
                took.Add(Ui(() =>
                {
                    var clock = Stopwatch.StartNew();
                    _window.Show();
                    _window.Root.UpdateLayout();
                    return clock.Elapsed.TotalMilliseconds;
                }));
                Thread.Sleep(20);
            }

            Measure($"after {times}");
            took.Sort();
            Log($"opening took {took[took.Count / 2]:0.0} ms, at most {took[^1]:0.0}");
            Shot("opened");
            Expect("a click", () => Click(60, 60), "tap 1");
        }

        private void OnSaid(string text)
        {
            lock (_said)
            {
                _said.Add(text);
            }
        }

        private object Focused() => Ui(() => FocusManager.GetFocusedElement(_window.Root.XamlRoot));

        private void Click(double x, double y, int settle = 250)
        {
            _input.Move(_left + x, y);
            _input.Button(true);
            _input.Button(false);
            Thread.Sleep(settle);
        }

        private void Expect(string what, Action act, string said)
        {
            lock (_said)
            {
                _said.Clear();
            }

            act();
            lock (_said)
            {
                Right(what, _said.Any(x => x.StartsWith(said)), $"expected {said}, heard {string.Join(", ", _said)}");
            }
        }

        private void Right(string what, bool right, string otherwise)
        {
            Log(right ? $"right: {what}" : $"WRONG: {what}: {otherwise}");
            _failed += right ? 0 : 1;
        }

        private void Shot(string name)
        {
            var (x, y) = _input.Screen(0, 0);
            var (right, bottom) = _input.Screen(620, 850);
            using var bitmap = new Bitmap(right - x, bottom - y);
            using (var graphics = Graphics.FromImage(bitmap))
            {
                graphics.CopyFromScreen(x, y, 0, 0, bitmap.Size);
            }

            bitmap.Save(Path.Combine(AppContext.BaseDirectory, $"check-{name}.png"));
        }

        private T Ui<T>(Func<T> act)
        {
            var done = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
            _window.DispatcherQueue.TryEnqueue(() =>
            {
                try
                {
                    done.SetResult(act());
                }
                catch (Exception e)
                {
                    done.SetException(e);
                }
            });
            return done.Task.Result;
        }

        private void Ui(Action act) => Ui(() =>
        {
            act();
            return true;
        });
    }
}
