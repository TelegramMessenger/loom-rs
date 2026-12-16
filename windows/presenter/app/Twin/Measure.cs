using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

namespace Loom.Twin
{
    internal sealed class Measure(MainWindow window, bool twin)
    {
        private const int Times = 100;

        public void Run(Check check)
        {
            Memory("before");
            foreach (var list in new[] { false, true })
            {
                var name = list ? "list" : "settings";
                var first = check.Ui(() => Open(list));
                Thread.Sleep(1000);
                Memory($"{name}, opened in {first:0.0} ms");
                check.Shot($"{(twin ? "xaml" : "loom")} {name}");

                var took = new List<double>();
                for (int i = 0; i < Times; i++)
                {
                    check.Ui(() => { Close(); return 0; });
                    Thread.Sleep(20);
                    took.Add(check.Ui(() => Open(list)));
                    Thread.Sleep(20);
                }

                took.Sort();
                Thread.Sleep(1000);
                Memory($"{name}, opened {Times} times more in {took[Times / 2]:0.0} ms, at most {took[^1]:0.0}");
                if (list)
                {
                    Scroll(check);
                }

                check.Ui(() => { Close(); return 0; });
                Thread.Sleep(500);
                Memory($"{name}, closed");
            }
        }

        private double Open(bool list)
        {
            var settings = window.Settings;
            var clock = Stopwatch.StartNew();
            if (!twin)
            {
                window.Show(list ? settings.Scopes[1] : null);
            }
            else if (list)
            {
                window.Put(new ExceptionsPage(settings.Scopes[1].Chats));
            }
            else
            {
                window.Put(new NotificationsPage(settings));
            }

            window.Root.UpdateLayout();
            return clock.Elapsed.TotalMilliseconds;
        }

        private void Close()
        {
            if (twin)
            {
                window.Root.Children.RemoveAt(1);
            }
            else
            {
                window.Hide();
            }
        }

        private static void Scroll(Check check)
        {
            var ui = check.Ui(() => OpenThread(0x40, false, GetCurrentThreadId()));
            var rate = Rate();
            check.Input.Move(400, 400);
            foreach (var (name, notches, pause, turn) in new[] { ("slow", 1, 250, 100), ("fast", 5, 100, 10) })
            {
                Thread.Sleep(1000);
                var (all, mine) = Cycles(ui);
                var clock = Stopwatch.StartNew();
                for (int i = 0; clock.ElapsedMilliseconds < 8000; i++)
                {
                    check.Input.Spin(i / turn % 2 == 0 ? -notches : notches, pause);
                }

                var (allAfter, mineAfter) = Cycles(ui);
                var seconds = clock.Elapsed.TotalSeconds * rate;
                check.Shot($"scrolled {name}");
                Check.Log($"scrolling {name}: {(allAfter - all) / seconds:0.0} ms of processor a second, {(mineAfter - mine) / seconds:0.0} on the UI thread");
            }
        }

        private static (ulong All, ulong Ui) Cycles(nint ui)
        {
            QueryProcessCycleTime(-1, out var all);
            QueryThreadCycleTime(ui, out var mine);
            return (all, mine);
        }

        private static double Rate()
        {
            QueryThreadCycleTime(-2, out var before);
            var clock = Stopwatch.StartNew();
            while (clock.ElapsedMilliseconds < 200)
            {
            }

            QueryThreadCycleTime(-2, out var after);
            return (after - before) / clock.Elapsed.TotalMilliseconds;
        }

        private static void Memory(string name)
        {
            for (int i = 0; i < 3; i++)
            {
                GC.Collect();
                GC.WaitForPendingFinalizers();
                Thread.Sleep(150);
            }

            using var process = Process.GetCurrentProcess();
            Check.Log($"{process.PrivateMemorySize64 / 1048576.0,6:0.0} MB {name}");
        }

        [DllImport("kernel32.dll")]
        private static extern uint GetCurrentThreadId();

        [DllImport("kernel32.dll")]
        private static extern nint OpenThread(uint access, bool inherits, uint id);

        [DllImport("kernel32.dll")]
        private static extern bool QueryThreadCycleTime(nint thread, out ulong cycles);

        [DllImport("kernel32.dll")]
        private static extern bool QueryProcessCycleTime(nint process, out ulong cycles);
    }
}
