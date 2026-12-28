using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;
using Loom.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Loom.Twin
{
    internal sealed class Pages(MainWindow window, int count, string how)
    {
        private const int Openings = 100;
        private const int Changes = 200;
        private const int Steps = 300;

        private readonly NotificationsViewModel _settings = new();
        private readonly List<LoomPresenter> _open = new();
        private Panel _side;
        private FrameworkElement _shown;

        public void Run(Check check)
        {
            var ui = check.Ui(() => OpenThread(0x40, false, GetCurrentThreadId()));
            var rate = Rate();
            Memory("before");

            var first = check.Ui(Open);
            Thread.Sleep(1000);
            Memory($"{count} open, the first time in {first:0.0} ms");
            check.Shot($"pages {count}");

            QueryThreadCycleTime(ui, out var before);
            for (int i = 0; i < Changes; i++)
            {
                check.Ui(() => { _settings.InAppSounds = !_settings.InAppSounds; });
                Thread.Sleep(25);
            }

            Thread.Sleep(500);
            QueryThreadCycleTime(ui, out var after);
            Check.Log($"updates: {(after - before) / rate / Changes:0.000} ms on the UI thread for each of {Changes} changes");

            if (how == "scrolled")
            {
                for (int round = 0; round < 5; round++)
                {
                    Check.Log($"scrolling: {Scrolled(check, ui, 1) / rate / Steps:0.000} ms on the UI thread for each of {Steps} frames, {Scrolled(check, ui, 0) / rate / Steps:0.000} at rest");
                }
            }

            var took = new List<double>();
            for (int i = 0; i < Openings; i++)
            {
                check.Ui(Close);
                Thread.Sleep(20);
                took.Add(check.Ui(Open));
                Thread.Sleep(20);
            }

            took.Sort();
            Thread.Sleep(1000);
            Memory($"{count} open, {Openings} times more in {took[Openings / 2]:0.00} ms, at least {took[0]:0.00}");

            check.Ui(Close);
            Thread.Sleep(500);
            Memory("closed");
        }

        private ulong Scrolled(Check check, nint ui, double by)
        {
            using var done = new ManualResetEventSlim();
            var step = 0;
            void Next(object sender, object e)
            {
                if (step == Steps)
                {
                    Microsoft.UI.Xaml.Media.CompositionTarget.Rendering -= Next;
                    done.Set();
                    return;
                }

                step++;
                ((ScrollViewer)_shown).ChangeView(null, by * (step < Steps / 2 ? step : Steps - step), null, true);
            }

            QueryThreadCycleTime(ui, out var before);
            check.Ui(() => Microsoft.UI.Xaml.Media.CompositionTarget.Rendering += Next);
            done.Wait();
            QueryThreadCycleTime(ui, out var after);
            return after - before;
        }

        private double Open()
        {
            var clock = Stopwatch.StartNew();
            var columns = new Grid();
            _side = how == null ? columns : new StackPanel();
            for (int i = 0; i < count; i++)
            {
                var presenter = new LoomPresenter(window.Loom);
                _open.Add(presenter);
                columns.ColumnDefinitions.Add(new ColumnDefinition());
                Grid.SetColumn(presenter.Element, i);
                _side.Children.Add(presenter.Element);
                presenter.Theme(false, Look.Colors(false), Look.Fonts);
                presenter.Open(new NotificationsLoom(_settings));
            }

            _shown = how == "scrolled" ? new ScrollViewer { Content = _side } : _side;
            window.Put(_shown);
            window.Root.UpdateLayout();
            return clock.Elapsed.TotalMilliseconds;
        }

        private void Close()
        {
            window.Root.Children.Remove(_shown);
            foreach (var presenter in _open)
            {
                presenter.Dispose();
            }

            _open.Clear();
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
            Check.Log($"{process.PrivateMemorySize64 / 1048576.0:0.00} MB, {Graphics(process.Id) / 1048576.0:0.00} MB of the GPU's, {name}");
        }

        private static long Graphics(int process)
        {
            const int Item = 48;
            const int Value = 24;

            if (PdhOpenQueryW(0, 0, out var query) != 0)
            {
                return -1;
            }

            long sum = 0;
            foreach (var kind in new[] { "Dedicated", "Shared" })
            {
                PdhAddEnglishCounterW(query, $@"\GPU Process Memory(pid_{process}_*)\{kind} Usage", 0, out var counter);
                PdhCollectQueryData(query);
                uint size = 0;
                PdhGetRawCounterArrayW(counter, ref size, out _, 0);
                if (size == 0)
                {
                    continue;
                }

                var items = Marshal.AllocHGlobal((int)size);
                if (PdhGetRawCounterArrayW(counter, ref size, out var found, items) == 0)
                {
                    for (int i = 0; i < found; i++)
                    {
                        sum += Marshal.ReadInt64(items, i * Item + Value);
                    }
                }

                Marshal.FreeHGlobal(items);
            }

            PdhCloseQuery(query);
            return sum;
        }

        [DllImport("kernel32.dll")]
        private static extern uint GetCurrentThreadId();

        [DllImport("kernel32.dll")]
        private static extern nint OpenThread(uint access, bool inherits, uint id);

        [DllImport("kernel32.dll")]
        private static extern bool QueryThreadCycleTime(nint thread, out ulong cycles);

        [DllImport("pdh.dll")]
        private static extern uint PdhOpenQueryW(nint source, nint user, out nint query);

        [DllImport("pdh.dll", CharSet = CharSet.Unicode)]
        private static extern uint PdhAddEnglishCounterW(nint query, string path, nint user, out nint counter);

        [DllImport("pdh.dll")]
        private static extern uint PdhCollectQueryData(nint query);

        [DllImport("pdh.dll")]
        private static extern uint PdhGetRawCounterArrayW(nint counter, ref uint size, out uint count, nint items);

        [DllImport("pdh.dll")]
        private static extern uint PdhCloseQuery(nint query);
    }
}
