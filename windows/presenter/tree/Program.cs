using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Loom.Uia;

namespace Loom.Tree
{
    internal static class Program
    {
        private static int Main(string[] arguments)
        {
            var raw = arguments.Contains("--raw");
            var bounds = arguments.Contains("--bounds");
            var named = arguments.Where(x => !x.StartsWith("--")).ToList();
            if (named.Count == 0 && !arguments.Contains("--front"))
            {
                Console.Error.WriteLine("UiaTree <part of a window's title> [--raw] [--bounds]");
                Console.Error.WriteLine("UiaTree --front [seconds] [--raw] [--bounds]");
                return 2;
            }

            nint window;
            if (named.Count == 0 || arguments.Contains("--front"))
            {
                var wait = named.Count > 0 && int.TryParse(named[0], out var seconds) ? seconds : 3;
                Console.Error.WriteLine($"reading the window in front in {wait} s");
                Thread.Sleep(wait * 1000);
                window = GetForegroundWindow();
            }
            else
            {
                window = Find(named[0]);
            }

            if (window == 0)
            {
                Console.Error.WriteLine("no such window");
                return 1;
            }

            var uia = Client.Make();
            var walker = raw ? uia.RawViewWalker() : uia.ControlViewWalker();
            Console.OutputEncoding = Encoding.UTF8;
            Console.Write(Printed.Tree(walker, uia.ElementFromHandle(window), bounds));
            return 0;
        }

        private static nint Find(string title)
        {
            nint found = 0;
            var me = Environment.ProcessId;
            EnumWindows((window, _) =>
            {
                if (!IsWindowVisible(window))
                {
                    return true;
                }

                var text = new StringBuilder(512);
                GetWindowText(window, text, text.Capacity);
                GetWindowThreadProcessId(window, out var process);
                if (process != me && text.ToString().Contains(title, StringComparison.OrdinalIgnoreCase))
                {
                    found = window;
                    return false;
                }

                return true;
            }, 0);
            return found;
        }

        private delegate bool Each(nint window, nint context);

        [DllImport("user32.dll")]
        private static extern bool EnumWindows(Each each, nint context);

        [DllImport("user32.dll")]
        private static extern bool IsWindowVisible(nint window);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetWindowText(nint window, StringBuilder text, int capacity);

        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(nint window, out int process);

        [DllImport("user32.dll")]
        private static extern nint GetForegroundWindow();
    }
}
