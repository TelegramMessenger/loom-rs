using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using Loom.Twin;
using Loom.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.Win32;
using Brush = Microsoft.UI.Xaml.Media.Brush;

namespace Loom
{
    internal sealed partial class Check
    {
        private static readonly StreamWriter _log = new(Path.Combine(AppContext.BaseDirectory, Environment.GetCommandLineArgs().Contains("--fault") ? "check-fault.txt" : "check.txt")) { AutoFlush = true };
        private static readonly Stopwatch _clock = Stopwatch.StartNew();

        private readonly MainWindow _window;
        private readonly List<string> _said = new();
        private Input _input;

        public Input Input => _input;
        private const double Switch = 36;
        private const double RowSwitch = 302;
        private const double RowSlider = 200;
        private const double ButtonInRow = 150;
        private const double DrawingInRow = 250;
        private const double RowsPerSecond = 1500 / 44.0;
        private const double FirstRow = 248;
        private const double RowHeight = 48;
        private const double Notch = 0.15;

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

        public void Start(Action<Check> run, int seconds = 0)
        {
            if (seconds > 0)
            {
                new Thread(() =>
                {
                    Thread.Sleep(seconds * 1000);
                    Log($"WRONG: not done after {seconds} seconds");
                    Process.GetCurrentProcess().Kill();
                }) { IsBackground = true }.Start();
            }

            new Thread(() =>
            {
                try
                {
                    Thread.Sleep(1500);
                    _input = new Input(_window, this, Ui(() => WinRT.Interop.WindowNative.GetWindowHandle(_window)));
                    _left = Ui(() => _window.Presenter?.Element.TransformToVisual(_window.Root).TransformPoint(default).X ?? 180);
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
            Expect("a click", () => Click(66, 60), "tap 1");
            Expect("a double click", () => { Click(66, 60); Thread.Sleep(700); _said.Clear(); Click(66, 60, 0); Click(66, 60); }, "double");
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
            Once("a row dragged down a place", () => DragRow(300, 60), "moved 2 3");
            Once("and back up", () => DragRow(348, -60, shot: "lifted-up"), "moved 3 2");
            Once("a row dropped where it was", () => DragRow(300, 10, shot: "dropped"), null);
            var height = Ui(() => _window.Presenter.Element.ActualHeight);
            Log($"the list is {height} high");
            Expect("the wheel, then a click", () => { _input.Move(_left + 60, 400); _input.Wheel(-1); Shot("wheel"); Click(60, 300); }, $"row {RowAt(300 + height * Notch)}");
            var (held, after) = HoldRow(300, 1500, 300, "held");
            Right("a row held at the bottom edge lands before the next section", Moved(held) is (var from, var to) && to % 10 == 9 && to - from < 10, $"heard {string.Join(", ", held)}");
            Right("and the list stays where the row can go", after.Count == 1 && after[0].StartsWith("row ") && int.Parse(after[0][4..]) < 25, $"heard {string.Join(", ", after)}");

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
            var tip = Ui(() => VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).Select(x => ((x.Child as ToolTip)?.Content as TextBlock)?.Text).FirstOrDefault(x => x != null));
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
            Ui(() => _window.Resize(700, 600));
            Thread.Sleep(500);
            Shot("red");
            Expect("a click after it", () => Click(66, 60), "tap");

            Log("a list with more after it");
            Ui(() => _window.Open("Pages/glide.loom"));
            Thread.Sleep(600);
            var (ended, below) = HoldRow(100, 2500, 0, "ended");
            Right("a row held at the bottom edge goes to the end of the list", Moved(ended) == (2, 29), $"heard {string.Join(", ", ended)}");
            Right("and no further", below.Count == 1 && below[0].StartsWith("row "), $"heard {string.Join(", ", below)}");

            Log("at rest");
            Thread.Sleep(1500);
            var before = Process.GetCurrentProcess().TotalProcessorTime;
            Thread.Sleep(3000);
            var spent = (Process.GetCurrentProcess().TotalProcessorTime - before).TotalMilliseconds;
            Right("it rests", spent < 60, $"{spent:0} ms in 3 s");
            Choosing();
            Waiting();
        }

        private void Waiting()
        {
            Log("a page that needs a state");
            var failures = new List<string>();
            var page = Ui(() =>
            {
                var view = new TestView(LoomPage.Load("Pages/v5.page"), _window.Contents);
                view.UpdateFailed += failures.Add;
                _window.Open(view);
                return view;
            });
            Thread.Sleep(600);
            Once("a click before it has it", () => Click(200, 200), null);
            Ui(() => _window.Resize(700, 700));
            Thread.Sleep(500);
            var told = Ui(() => string.Join(", ", failures));
            Right("the app hears once what it needs", told == "NotReady: the page needs a value for `name`", told);
            Ui(() => page.Give("name", "Anna"));
            Thread.Sleep(300);
            Shot("given");
            Once("a click once it has it", () => Click(200, 200), "hello Anna 0");
            Right("the app hears nothing more", Ui(() => failures.Count) == 1, Ui(() => string.Join(", ", failures)));
        }

        public void Controls()
        {
            Shot("controls");

            Log("values");
            Once("a click on a switch", () => Click(Switch, 74), "on true");
            Right("the other switches follow", Blue(Switch - 14, 74) && Blue(Switch - 10, 163), "one is off");
            Expect("the page turns them off", () => Click(30, 30), "flip false");
            Thread.Sleep(300);
            Right("they are off", !Blue(Switch - 14, 74) && !Blue(Switch - 10, 163), "one is on");
            Once("a drag of a switch", () => Drag(Switch - 10, 74, Switch, Switch + 12), "on true");
            Once("a drag that goes back", () => Drag(Switch + 10, 74, Switch - 10, Switch + 8), null);
            Expect("the page turns them off again", () => Click(30, 30), "flip false");
            var seen = new HashSet<int>();
            Click(80, 30, 0);
            for (int i = 0; i < 40; i++)
            {
                seen.Add(Length(99));
                Thread.Sleep(30);
            }

            Right("a value is animated", seen.Count > 6 && seen.Max() >= 298, string.Join(" ", seen));
            Expect("a drag of a slider", () => Drag(219, 74, 190, 148), "top 0.5");
            Right("the progress follows a drag", Math.Abs(Length(99) - 150) < 4, Length(99).ToString());
            Right("a drag brings the keyboard", Focused() is UserControl, Focused()?.ToString());
            Shot("dragged");
            Once("an arrow after the drag", () => _input.Key(0x27), "top 0.55");
            Shot("ring after a drag");
            Once("and back", () => _input.Key(0x25), "top 0.5");
            Once("a click on a segment", () => Click(166, 120), "tab 1");
            Once("a click on it again", () => Click(166, 120), null);
            Once("a disabled switch", () => Click(Switch, 195), null);
            _input.Move(_left + 260, 120);
            _input.Move(_left + 266, 120);
            Thread.Sleep(300);
            Shot("hovered");

            Log("turned and moved");
            Click(130, 30);
            Thread.Sleep(1200);
            Shot("turned");
            Once("a click on a turned switch", () => Click(40, 150), "turned");
            Click(180, 30, 0);
            Thread.Sleep(400);
            Shot("moving");
            Thread.Sleep(900);
            Once("a click on a moved switch", () => Click(250, 163), "moved");

            Log("in the list");
            Once("a click on a row's switch", () => Click(RowSwitch, Rows()[1]), "flipped 1 true");
            Expect("a drag of a row's slider", () => Drag(RowSlider, Rows()[0], RowSlider + 1, RowSlider + 1), "level 0 0.5");
            Once("a click on the row", () => Click(40, Rows()[4]), "row 4");
            Expect("the wheel over a switch, then a click", () =>
            {
                _input.Move(_left + RowSwitch, Rows()[3]);
                _input.Wheel(-5);
                Shot("rows");
                Click(RowSwitch, Rows()[3]);
            }, "flipped");
            _input.Move(_left + 100, 500);
            _input.Wheel(-120);
            Shot("far");
            Once("a click far down", () => Click(RowSwitch, Rows()[3]), "flipped");
            _input.Move(_left + RowSwitch, Rows()[3]);
            Once("a press on a moving list", () => { _input.Spin(-20); Shot("spinning"); _input.Button(true); _input.Button(false); Thread.Sleep(800); }, null);

            Log("keyboard");
            Ui(() => _window.Before.Focus(FocusState.Programmatic));
            for (int i = 0; i < 6; i++)
            {
                _input.Key(9);
            }

            Shot("ring");
            Log("theme");
            Ui(() => _window.Presenter.Theme(true, [("text", 0xffffffff), ("accent", 0xff4cc2ff)]));
            Thread.Sleep(500);
            Shot("dark");

            Log("at rest");
            Thread.Sleep(1500);
            var spent = Process.GetCurrentProcess().TotalProcessorTime;
            Thread.Sleep(3000);
            Log($"{(Process.GetCurrentProcess().TotalProcessorTime - spent).TotalMilliseconds:0} ms in 3 s, with a spinner");
        }

        public void Fields()
        {
            Shot("fields");

            Log("a line over a field");
            Expect("a line over a field gets the press", () => { _input.Move(_left + 60, 92); _input.Button(true); }, "line");
            Expect("and the field below it what is typed", () => { _input.Button(false); Thread.Sleep(250); _input.Type("q"); }, "name q");
            Right("XAML edits it", Ui(() => Editing()) != null, Focused()?.ToString());
            Expect("the line again, while the field is edited", () => { Click(60, 92); _input.Key(35); _input.Type("w"); }, "name qw");
            Expect("from another field", () => { _input.Key(9); _input.Type("n"); Click(60, 92); _input.Key(35); _input.Type("e"); }, "name qwe");
            Expect("from the page", () => { Click(30, 30); Click(60, 92); _input.Key(0x11, 'A'); _input.Type("r"); }, "name r");
            Expect("both are empty again", () => { _input.Key(8); _input.Key(9); _input.Key(0x11, 'A'); _input.Key(8); }, "note");
            Ui(() => _window.Before.Focus(FocusState.Programmatic));
            Thread.Sleep(200);

            Log("typing");
            Expect("a click on a field", () => Click(60, 76), "nameFocus true");
            Expect("typing in it", () => _input.Type("hello"), "name hello");
            Expect("Return", () => { Click(60, 76); _input.Key(0x11, 'A'); _input.Type("one two"); _input.Key(13); }, "nameReturn one two");
            Expect("Backspace", () => _input.Key(8), "name one tw");
            Shot("typed");
            Expect("a letter not in ASCII", () => _input.Type("\u00e9\U0001F600"), "name one tw\u00e9\U0001F600");
            Once("a key of the page's", () => _input.Key(27), "escape name");
            Expect("the page sets the text", () => Click(30, 30), "set");
            Right("it is there", Ui(() => Boxes().Any(x => x.Text == "From the page")), "it is not");
            Shot("set");
            Expect("Return presses what was clicked, not the field", () => _input.Key(13), "set");

            Log("keyboard");
            Click(60, 76);
            Expect("Tab goes on", () => { _input.Key(9); _input.Type("a"); }, "note a");
            Once("Shift Return adds a line", () => { _input.Key(0x10, 13); Thread.Sleep(200); }, "note a\n");
            var high = Ui(() => Editing()?.ActualHeight ?? 0);
            Expect("a third line", () => { _input.Type("b"); _input.Key(0x10, 13); _input.Type("c"); }, "note a\nb\nc");
            Thread.Sleep(200);
            var higher = Ui(() => Editing()?.ActualHeight ?? 0);
            Right("the field grows", higher > high + 10, $"{high} then {higher}");
            Expect("Return in it", () => _input.Key(13), "noteReturn a\nb\nc");
            Shot("lines");
            for (int i = 0; i < 4; i++)
            {
                _input.Key(0x10, 13);
            }

            Thread.Sleep(200);
            var highest = Ui(() => Editing()?.ActualHeight ?? 0);
            Right("it stops at four", highest > higher && highest < higher + 30, $"{higher} then {highest}");
            Shot("scrolled");
            Expect("a longer text of the page's can be made shorter", () => { _input.Key(9); _input.Key(35); _input.Key(8); }, "code 12345");
            Kept("down to the limit", "12345", 5);
            Expect("the limit", () => { _input.Key(0x11, 'A'); _input.Type("1234567"); }, "code 12345");
            Right("no more than five", Ui(() => (Editing() as TextBox)?.Text) == "12345", Ui(() => (Editing() as TextBox)?.Text));
            Expect("room for one more", () => _input.Key(8), "code 1234");
            Put(4, "\U0001F44D\U0001F3FD");
            Kept("no part of an emoji that doesn't fit", "1234", 4);
            Expect("a cut in the middle", () => Put(2, "ab\U0001F44D\U0001F3FD"), "code 12ab");
            Kept("nor there", "12ab", 4);
            Expect("a cut after what was put in", () => Put(2, "xy"), "code 12xya");
            Kept("the caret stays behind it", "12xya", 4);
            _input.Key(0x11, 'Z');
            Kept("undo brings nothing cut back", "12xya");
            Expect("and typing goes on", () => _input.Key(8), "code 12xa");
            Expect("a secret", () => { _input.Key(9); _input.Type("pw"); }, "secret pw");
            Expect("the page changes what is typed", () => { _input.Key(9); _input.Type("ab"); }, "upper AB");
            Right("the field shows it", Ui(() => (Editing() as TextBox)?.Text) == "AB", Ui(() => (Editing() as TextBox)?.Text));
            Expect("a cut that the page changes", () => Put(2, "cdefgh"), "upper ABCDEF");
            Kept("the field shows that", "ABCDEF", 6);
            Expect("and less again", () => { _input.Key(0x11, 'A'); _input.Type("ab"); }, "upper AB");
            Expect("Tab to the search", () => { _input.Key(9); _input.Type("x"); }, "query x");
            Expect("and empty again", () => _input.Key(8), "query");
            Shot("search");
            _input.Key(9);
            Right("Tab goes into the list", Ui(() => (Editing() as TextBox)?.PlaceholderText) == "Field 0", "another field");
            Expect("typing there", () => _input.Type("r"), "row 0 r");
            _input.Key(0x10, 9);
            Right("and back", Ui(() => Editing()?.ActualWidth) > 250, "not the search");
            Ui(() => _window.After.Focus(FocusState.Programmatic));
            _input.Key(0x10, 9);
            Shot("after");
            Right("Shift Tab from after goes to the last item", Focused() is UserControl, Focused()?.ToString());
            Expect("Return presses it", () => _input.Key(13), "last");
            _input.Key(9);
            Right("Tab leaves the page", Focused() == _window.After, Focused()?.ToString());
            _input.Key(0x10, 9);
            _input.Key(0x10, 9);
            Right("Shift Tab twice comes to a field", Ui(() => Editing()) != null, Focused()?.ToString());
            Shot("back");
            Ui(() => _window.Before.Focus(FocusState.Programmatic));

            Log("focus");
            Expect("the page moves the keyboard", () => { Click(80, 30); _input.Type("z"); }, "note");
            Click(60, 76);
            Once("a finger that goes on to scroll leaves the field the keyboard", () => { Tap(30, 30, false); _input.Type("k"); }, "name ");
            Right("and it is still edited", Ui(() => Editing()) != null, Focused()?.ToString());
            Expect("a finger's tap takes it", () => Tap(30, 30), "nameFocus false");
            Right("XAML's focus is on the keys", Focused() is UserControl, Focused()?.ToString());
            Expect("Return presses what was tapped", () => _input.Key(13), "set");
            Expect("a tap that moves the keyboard itself", () => { Tap(80, 30); _input.Type("y"); }, "note");
            Expect("a click elsewhere ends it", () => { Click(60, 76); Ui(() => _window.Before.Focus(FocusState.Programmatic)); Thread.Sleep(200); }, "nameFocus false");

            Log("turned and gone");
            Click(135, 30);
            Thread.Sleep(1300);
            Shot("turned");
            Expect("a click on a turned field", () => { Find("AB"); _input.Type("c"); }, "upper ");
            Click(185, 30);
            Thread.Sleep(300);
            Right("the field is gone", Ui(() => Boxes().All(x => !x.Text.StartsWith("AB"))), "it is there");
            Shot("gone");

            Log("in the list");
            var list = Ui(() => ListTop());
            _input.Move(_left + 150, list + 150);
            _input.Wheel(-5);
            Shot("rows");
            Expect("the wheel over a field, then typing", () => { Click(150, FieldBelow(list + 150)); _input.Type("q"); }, "row ");
            var row = $"row {Row()} ";
            _input.Wheel(-20);
            Shot("away");
            Expect("typing far from sight", () => _input.Type("w"), row);
            Thread.Sleep(600);
            Shot("returned");
            _input.Move(_left + 250, list + 150);
            _input.Wheel(-120);
            Expect("typing after the list went very far", () => _input.Type("v"), row);
            Right("it is still edited", Ui(() => Editing()) != null, "nothing is");

            Log("theme");
            Ui(() => _window.Presenter.Theme(true, [("text", 0xffffffff), ("accent", 0xff4cc2ff)]));
            Thread.Sleep(300);
            Shot("dark");

            Log("at rest");
            Ui(() => _window.Before.Focus(FocusState.Programmatic));
            Thread.Sleep(1500);
            var before = Process.GetCurrentProcess().TotalProcessorTime;
            Thread.Sleep(3000);
            var spent = (Process.GetCurrentProcess().TotalProcessorTime - before).TotalMilliseconds;
            Right("it rests", spent < 60, $"{spent:0} ms in 3 s");

            Log("a search field of an old page");
            Ui(() => _window.Open(new TestView(LoomPage.Compile("Pages/searching.loom"), _window.Contents)));
            Thread.Sleep(400);
            Expect("a click on it, then typing", () => { Click(150, 32); _input.Type("x"); }, "query x");
            Expect("Escape clears it", () => _input.Key(27), "query");
            Shot("searching");
        }

        public void Lists(string only)
        {
            var lists = new (string Name, double Tap, double Top, double By)[] { ("fade", 44, 58, 0), ("move", 108, 154, 16), ("widen", 172, 250, 0), ("content", 236, 346, 16) };
            Shot("lists");
            foreach (var (name, tap, top, by) in lists.Where(x => only == null || only == x.Name))
            {
                Log(name);
                var place = Ui(() => Named($"{name} 0"));
                Right("what is in the list is there", place != null, "it is not");
                Expect($"a tap on {name}", () => Click(tap, 33, 200), name);
                Shot(name);
                Thread.Sleep(800);
                if (name == "fade")
                {
                    Right("it goes away with its list", Ui(() => Named($"{name} 0")) == null, "it is there");
                    Expect("and comes back", () => Click(tap, 33, 1000), name);
                }

                var now = Ui(() => Named($"{name} 0"));
                Right(by == 0 ? "it stands where it stood" : $"it has moved by {by}", now is { } to && place is { } from && Math.Abs(to.X - from.X - by) < 1 && Math.Abs(to.Y - from.Y) < 1, $"{place}, then {now}");
                var left = now?.X ?? 96;

                List<double> Texts() => Lines(left - 68, left - 10, top, top + 88);
                List<double> Things() => Lines(left + 10, left + 110, top, top + 88);
                double Apart() => Texts().SelectMany(text => Things().Select(thing => thing - text)).DefaultIfEmpty(double.NaN).MinBy(Math.Abs);

                var (texts, apart) = (Texts(), Apart());
                _input.Move(_left + left + 40, top + 30);
                var scrolled = texts;
                for (int i = 0; i < 5 && scrolled.SequenceEqual(texts); i++)
                {
                    _input.Wheel(-5);
                    Thread.Sleep(600);
                    scrolled = Texts();
                }

                Shot(name + " scrolled");
                Right("the list scrolls", scrolled.Count > 0 && !scrolled.SequenceEqual(texts), $"rows at {string.Join(" ", texts)}, then at {string.Join(" ", scrolled)}");
                Right("it stays in its row", Math.Abs(Apart() - apart) < 1.5, $"{apart:0.#} below the text of its row, then {Apart():0.#}");
                var line = Things().Where(y => y > top + 8 && y < top + 72).DefaultIfEmpty(top + 44).First() + 5;
                var row = Math.Round(Pixels(left + 124, line, left + 184, line).Count(Dark) / _input.Scale / 4);
                Expect($"a click there finds that of row {row}", () => { Click(left + 40, line); if (name != "content") { _input.Type("x"); } }, name == "content" ? $"pressed content {row}" : $"row {name} {row} x");
            }

            if (only is null or "plain")
            {
                Log("plain");
                var elements = Ui(() => Inside(_window.Presenter.Element).Count());
                Expect("a tap on plain", () => Click(300, 33, 1000), "plain");
                Shot("plain");
                Right("the list of texts is there", Lines(28, 84, 442, 530).Count > 0, "it is not");
                Right("it needs no element of XAML's", Ui(() => Inside(_window.Presenter.Element).Count()) == elements, $"{elements} elements, then {Ui(() => Inside(_window.Presenter.Element).Count())}");
            }

            Ui(() => _window.Presenter.Close());
            Right("closing takes them all", Ui(() => !Inside(_window.Presenter.Element).Any(x => x is TextBox or Button)), "one is left");
        }

        private Windows.Foundation.Point? Named(string name) => Inside(_window.Presenter.Element).OfType<Control>()
            .FirstOrDefault(x => x is TextBox box && box.PlaceholderText == name || x is Button button && button.Content as string == name)
            ?.TransformToVisual(_window.Presenter.Element).TransformPoint(default);

        private List<double> Lines(double left, double right, double top, double bottom)
        {
            var pixels = Pixels(left, top, right, bottom);
            var across = _input.Screen(_left + right, 0).X - _input.Screen(_left + left, 0).X;
            var inked = Enumerable.Range(0, pixels.Length / across).Select(y => Enumerable.Range(0, across).Any(x => Dark(pixels[y * across + x]))).ToList();
            return Enumerable.Range(1, inked.Count - 1).Where(y => inked[y] && !inked[y - 1]).Select(y => top + y / _input.Scale).ToList();
        }

        private static bool Dark(Color color) => Math.Max(color.R, Math.Max(color.G, color.B)) < 200;

        public void Turned()
        {
            const double Wide = 320, High = 380;
            var parts = new (string Name, double Y, double Height)[]
            {
                ("a field", 8, 35), ("a field in a part that moves", 49, 35), ("a field cut off", 90, 35), ("a secret field", 131, 35),
                ("a search field", 172, 32), ("a combo box", 210, 32), ("a text", 248, 35),
                ("a field in a list", 289, 35), ("a field that shrinks", 330, 35)
            };
            List<(double From, double To)> Inks(int part) => [Ink(0, Wide, parts[part].Y, parts[part].Height), Ink(0, Wide, parts[part].Y + High, parts[part].Height)];
            List<List<double>> Rows(int part) => [Parts(0, Wide, parts[part].Y, parts[part].Height), Parts(0, Wide, parts[part].Y + High, parts[part].Height)];
            void Mirrored(string when)
            {
                for (int i = 0; i < parts.Length; i++)
                {
                    var (left, right) = (Inks(i)[0], Inks(i)[1]);
                    Right($"{parts[i].Name} is mirrored {when}", Math.Abs(left.From - (Wide - right.To)) < 2.5, $"{left.From:0.#} to {left.To:0.#}, and {right.From:0.#} to {right.To:0.#}");
                }
            }

            (double X, double Y) Middle(int part, bool turned)
            {
                var ink = Inks(part)[turned ? 1 : 0];
                return ((ink.From + ink.To) / 2, parts[part].Y + parts[part].Height / 2 + (turned ? High : 0));
            }

            void Press(int part, bool turned, int settle = 250)
            {
                var (x, y) = Middle(part, turned);
                Click(x, y, settle);
            }

            void Glide(string how, bool turned)
            {
                var rest = Inks(4);
                var row = Rows(7);
                var (x, y) = Middle(6, turned);
                var glides = Stopwatch.StartNew();
                Expect("a click on the text" + (turned ? " from right to left" : ""), () => Click(x, y, 800), "moved");
                var now = Inks(4);
                var listed = Rows(7);
                var shrinks = Inks(8);
                var seconds = glides.Elapsed.TotalSeconds;
                Shot($"while it {how}");
                Right($"a field that {how} keeps to its side", seconds < 1.8 && Math.Abs(now[0].From - rest[0].From) < 2.5 && Math.Abs(now[1].To - rest[1].To) < 2.5,
                    $"after {seconds:0.0} s from {now[0].From:0.#}, was {rest[0].From:0.#}, and to {now[1].To:0.#}, was {rest[1].To:0.#}");
                for (int side = 0; side < 2; side++)
                {
                    Right($"a field and a button stay in their row while its list {how}, {(side == 0 ? "left to right" : "right to left")}",
                        row[side].Count == 3 && listed[side].Count == 3 && listed[side].Zip(row[side]).All(x => Math.Abs(x.First - x.Second) < 2.5),
                        $"at {string.Join(" ", listed[side].Select(x => $"{x:0.#}"))}, were at {string.Join(" ", row[side].Select(x => $"{x:0.#}"))}");
                }

                Right($"a field that shrinks is mirrored while it {how}", Math.Abs(shrinks[0].From - (Wide - shrinks[1].To)) < 4,
                    $"{shrinks[0].From:0.#} to {shrinks[0].To:0.#}, and {shrinks[1].From:0.#} to {shrinks[1].To:0.#}");
                Thread.Sleep(2500);
                _input.Move(_left + 200, 790);
            }

            Shot("turned");
            Mirrored("at rest");
            var cut = Inks(2);
            Right("nothing of a field is drawn past the end of its box", cut[0].To < 55.5 && cut[1].From > Wide - 55.5, $"{cut[0].To:0.#} and {cut[1].From:0.#}");
            Glide("gets narrower", false);
            Shot("moved");
            Right("the field moves with its part", Math.Abs(Inks(1)[0].From - Inks(0)[0].From) > 20, $"{Inks(1)[0].From:0.#}");
            Mirrored("after moving");
            Glide("gets wider", true);
            Mirrored("back again");

            var lists = new List<double>();
            foreach (var turned in new[] { false, true })
            {
                Press(5, turned, 700);
                Shot(turned ? "turned list" : "list");
                lists.Add(Ui(() =>
                {
                    var popup = VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).FirstOrDefault(x => x.Child is Border);
                    return popup == null ? double.NaN : turned ? _left + Wide - 8 - popup.HorizontalOffset - ((Border)popup.Child).ActualWidth : popup.HorizontalOffset - _left - 8;
                }));
                _input.Key(27);
                Thread.Sleep(400);
            }

            Right("the combo box's list is mirrored", Math.Abs(lists[0] - lists[1]) < 1.5, $"{lists[0]:0.#} from the left, {lists[1]:0.#} from the right");

            var tips = new List<double>();
            foreach (var turned in new[] { false, true })
            {
                var direction = turned ? FlowDirection.RightToLeft : FlowDirection.LeftToRight;
                var (x, y) = Middle(6, turned);
                _input.Move(_left + x, y);
                Thread.Sleep(1500);
                Shot($"tip {direction}");
                var (tip, middle) = Ui(() =>
                {
                    var words = VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).Select(x => (x.Child as ToolTip)?.Content as TextBlock).FirstOrDefault(x => x != null);
                    return (words?.FlowDirection, words?.TransformToVisual(_window.Root).TransformPoint(new((float)words.ActualWidth / 2, 0)).X - _left ?? double.NaN);
                });
                Right($"the tooltip reads {direction}", tip == direction, $"{tip}");
                tips.Add(turned ? Wide - middle : middle);
                _input.Move(_left + 200, 790);
                Thread.Sleep(400);
            }

            var item = Ink(0, Wide, parts[6].Y, parts[6].Height);
            Right("the tooltip is mirrored", Math.Abs(tips[0] - tips[1]) < 1.5, $"its middle is {tips[0]:0.#} from the left, {tips[1]:0.#} from the right, and the text is at {item.From:0.#} to {item.To:0.#}");

            Expect("typing from right to left", () => { Press(0, true); _input.Key(35); _input.Type("abc 12!"); }, "name \u05d7\u05d5\u05d7abc 12!");
            Shot("typed");
            Expect("Arabic too", () => { _input.Key(0x11, 'A'); _input.Type("\u0645\u0631\u062d\u0628\u0627!"); }, "name \u0645\u0631\u062d\u0628\u0627!");
            Shot("arabic");

            var wide = Ui(() => _window.Presenter.Element.ActualWidth);
            var before = Ink(0, wide, parts[6].Y, parts[6].Height);
            Ui(() => _window.Presenter.Theme(false, Look.Colors(false), Look.Fonts, rightToLeft: true));
            Thread.Sleep(500);
            Shot("theme");
            var after = Ink(0, wide, parts[6].Y, parts[6].Height);
            Right("a theme from right to left mirrors the page", Math.Abs(before.From - (wide - after.To)) < 2.5, $"{before.From:0.#} to {before.To:0.#}, then {after.From:0.#} to {after.To:0.#} of {wide:0.#}");
        }

        private (double From, double To) Ink(double left, double right, double top, double height)
        {
            var inked = Inked(left, right, top, height);
            return inked.Count == 0 ? (double.NaN, double.NaN) : (left + inked[0] / _input.Scale, left + (inked[^1] + 1) / _input.Scale);
        }

        private List<double> Parts(double left, double right, double top, double height)
        {
            var inked = Inked(left, right, top, height);
            return inked.Where((x, i) => i == 0 || x - inked[i - 1] > 6 * _input.Scale).Select(x => (x - inked[0]) / _input.Scale).ToList();
        }

        private List<int> Inked(double left, double right, double top, double height)
        {
            var pixels = Pixels(left, top + 7, right, top + height - 7);
            var across = _input.Screen(_left + right, 0).X - _input.Screen(_left + left, 0).X;
            return Enumerable.Range(0, across).Where(x => Enumerable.Range(0, pixels.Length / across).Any(y => Dark(pixels[y * across + x]))).ToList();
        }

        public void Contents()
        {
            var contents = _window.Contents;
            Shot("contents");
            Log($"{Ui(() => contents.Alive)} made");

            Log("pressing");
            Expect("a click on an element", () => Click(204, 86), "pressed element");
            Expect("the page turns it", () => Click(190, 30), "turn");
            Thread.Sleep(700);
            Shot("turned");
            Expect("a click on it turned", () => Click(160, 79), "pressed element");
            Click(190, 30);
            Expect("the page widens it", () => Click(132, 30), "wide");
            Thread.Sleep(700);
            Expect("a click where it has grown", () => Click(325, 86), "pressed element");
            Shot("wide");
            Expect("a new tint", () => Click(245, 30), "tint");

            Log("by name");
            Expect("a new name", () => Click(35, 30), "name button");
            Expect("a click on what came", () => Click(76, 142), "pressed either");
            Shot("named");
            Expect("the old name", () => Click(35, 30), "name paint");
            var made = Ui(() => contents.Made);
            Expect("a name the app can take", () => Click(292, 30), "swap other paint");
            Right("what it drew stays", Ui(() => contents.Made) == made, $"{Ui(() => contents.Made) - made} made");
            Expect("and back", () => Click(292, 30), "swap paint");

            Log("on screen");
            var playing = Ui(() => contents.Playing);
            Right("only what shows plays", playing >= 16 && playing <= 18, $"{playing} of {Ui(() => contents.Alive)}");
            var element = Ui(() => _window.Presenter.Element);
            var place = Ui(() => _window.Root.Children.IndexOf(element));
            Ui(() => _window.Root.Children.Remove(element));
            Thread.Sleep(300);
            Right("nothing plays outside the window", Ui(() => contents.Playing) == 0, $"{Ui(() => contents.Playing)}");
            Ui(() => _window.Root.Children.Insert(place, element));
            Thread.Sleep(300);
            Right("and the same again inside", Ui(() => contents.Playing) == playing, $"{Ui(() => contents.Playing)}, not {playing}");

            Log("keyboard");
            Click(204, 86);
            Expect("Tab goes past the drawing to the pair", () => { _input.Key(9); _input.Key(9); _input.Key(32); }, "pressed one");
            Expect("Tab inside it", () => { _input.Key(9); _input.Key(32); }, "pressed two");
            Expect("Tab to the app's field", () => { _input.Key(9); _input.Type("ab"); }, "text ab");
            Right("the page's field has it", Ui(() => Boxes().Count(x => x.Text == "ab")) == 2, "it has not");
            Expect("Tab to the page's field", () => { _input.Key(9); _input.Type("c"); }, "plain abc");
            Right("the app's field has it", Ui(() => Boxes().Count(x => x.Text == "abc")) == 2, "it has not");
            Expect("Shift Tab goes back into the pair", () => { _input.Key(0x10, 9); _input.Key(0x10, 9); _input.Key(32); }, "pressed two");

            Log("its size");
            double Top() => Ui(() => Boxes().Where(x => x.Text == "abc").Min(x => x.TransformToVisual(_window.Presenter.Element).TransformPoint(default).Y));
            var top = Top();
            Ui(() => contents.Grow(_window.Presenter.View, 28));
            Thread.Sleep(300);
            Right("what is below moves down", Top() == top + 28, $"{top} then {Top()}");
            Ui(() => contents.Grow(_window.Presenter.View, -28));
            Thread.Sleep(300);
            Right("and back", Top() == top, $"{top} then {Top()}");

            Log("coming and going");
            var before = Ui(() => contents.Alive);
            Expect("the page hides it", () => Click(82, 30), "hide");
            Thread.Sleep(400);
            Right("the app is told", Ui(() => contents.Alive) == before - 1, $"{before} then {Ui(() => contents.Alive)}");

            Log("in the list");
            _input.Move(_left + 150, 420);
            _input.Wheel(-5);
            Shot("rows");
            Expect("a click in a row", () => Click(150, 400), "pressed row");
            _input.Wheel(-100);
            Shot("far");
            Log($"{Ui(() => contents.Alive)} made of {Ui(() => contents.Made)}");
            Right("only those near are kept", Ui(() => contents.Alive) < 120, $"{Ui(() => contents.Alive)}");
            playing = Ui(() => contents.Playing);
            Right("fewer play", playing >= 16 && playing <= 36, $"{playing}");
            var told = Ui(() => contents.Told);
            Thread.Sleep(500);
            Right("nothing is told at rest", Ui(() => contents.Told) == told, $"{Ui(() => contents.Told) - told} told");
            Ui(() => _window.Presenter.Close());
            Right("closing drops them all", Ui(() => contents.Alive) == 0, $"{Ui(() => contents.Alive)} left");
            Right("and no XAML is left", Ui(() => Boxes().Any()) == false, "there is");

            Log("at rest");
            Ui(() => _window.Open("Pages/rest.loom"));
            Thread.Sleep(600);
            string Lefts(int by = 0) => Ui(() => string.Join(", ", Inside(_window.Presenter.Element).OfType<FrameworkElement>().Where(x => x is TextBox { Text: "Field" } or Button { Content: "element" })
                .Select(x => Math.Round(x.TransformToVisual(_window.Presenter.Element).TransformPoint(default).X) + by)));
            var (still, shifted) = (Lefts(), Lefts(40));
            Right("there are two", still.Split(", ").Length == 2, $"there is '{still}'");
            Expect("the page shifts an element and a field at once", () => Click(35, 30), "put true");
            Right("both go along", Lefts() == shifted, $"{Lefts()}, not {shifted}");
            Expect("it puts them back at once", () => Click(35, 30), "put false");
            Right("both are back", Lefts() == still, $"{Lefts()}, not {still}");
            Shot("rest");

            Log("given again");
            Expect("a click on an element the app keeps", () => Click(30, 210), "pressed kept");
            Expect("the page lets it go", () => Click(35, 164), "drop false");
            Thread.Sleep(500);
            Right("the app is told", Ui(() => contents.Alive) == 1, $"{Ui(() => contents.Alive)} left");
            Right("and nothing holds it", Ui(() => contents.Kept.Parent) == null, "something does");
            Expect("the app gives it again", () => Click(35, 164), "drop true");
            Right("it shows", Inked(16, 136, 190, 40).Count > 0, "it does not");
            Expect("a click where it was cut off", () => Click(110, 210), "pressed kept");
            Shot("again");

            Log("given to another page");
            Click(35, 164, 50);
            Right("it is still leaving", Ui(() => Inside(_window.Presenter.Element).OfType<Button>().Any(x => x.Content is "kept" && x.Parent is Canvas { IsHitTestVisible: false })), "it is not");
            Ui(() => _window.Presenter.Close());
            Right("closing drops it", Ui(() => contents.Alive) == 0, $"{Ui(() => contents.Alive)} left");
            Ui(() => _window.Open("Pages/rest.loom"));
            Thread.Sleep(600);
            Right("it shows on the next page", Inked(16, 76, 190, 40).Count > 0, "it does not");
            Expect("a click on it there", () => Click(30, 210), "pressed kept");
            Shot("next");

            Log("touched by the app or by itself");
            Ui(() => _window.Presenter.Close());
            Ui(() => _window.Open("Pages/touched.loom"));
            Thread.Sleep(1000);
            string Places() => Ui(() => string.Join(", ", Inside(_window.Presenter.Element).OfType<Control>().Where(x => x is RatingControl or Button).Select(x =>
            {
                var place = x.TransformToVisual(_window.Presenter.Element).TransformBounds(new(0, 0, x.ActualWidth, x.ActualHeight));
                return $"{place.X:0} {place.Y:0} {place.Width:0} {place.Height:0}";
            })));
            var (rest, moved) = ("28 64 120 32, 28 108 112 32, 28 152 120 32, 232 240 112 32", "68 64 120 32, 68 108 112 32, 68 152 120 32, 272 240 112 32");
            void Figure(string what, double from, int shade)
            {
                var line = Pixels(20, 212, 340, 212);
                var left = 20 + Array.FindIndex(line, x => x.R < 200) / _input.Scale;
                var right = 20 + (Array.FindLastIndex(line, x => x.R < 200) + 1) / _input.Scale;
                var middle = Pixels(from + 30, 212, from + 30, 212)[0].R;
                Right(what, Math.Abs(left - from) < 1.5 && Math.Abs(right - from - 60) < 1.5 && Math.Abs(middle - shade) < 15, $"from {left:0.#} to {right:0.#} and {middle}, not from {from} to {from + 60} and {shade}");
            }

            Right("each is in its item", Places() == rest, $"{Places()}, not {rest}");
            Figure("a figure is at the size the app animates it to", 58, 0);
            Shot("touched");
            foreach (var round in new[] { "once", "again" })
            {
                Expect($"their rows fade and move {round}", () => Click(35, 30), "move true");
                Thread.Sleep(700);
                Right("each goes along", Places() == moved, $"{Places()}, not {moved}");
                Right("each fades", Faded(72, 112, 64) && Faded(72, 112, 152) && Faded(272, 72, 240), "one does not");
                Figure("the figure goes along at that size", 98, 127);
                Shot($"faded {round}");
                Expect("a click on one", () => Click(80, 80), "pressed touched");
                Expect("their rows come back", () => Click(35, 30), "move false");
                Thread.Sleep(700);
                Right("each is back", Places() == rest, $"{Places()}, not {rest}");
                Right("each shows", !Faded(32, 112, 64) && !Faded(32, 112, 152) && !Faded(232, 112, 240), "one does not");
                Figure("and the figure", 58, 0);
                Ui(() => ElementCompositionPreview.GetElementVisual(Inside(_window.Presenter.Element).OfType<Button>().First(x => x.Content is "button")));
                Log("the app touches one that the page has moved");
            }
            Expect("a click on it at rest", () => Click(35, 80), "pressed touched");
        }

        private bool Faded(double left, double width, double top) => Inked(left, left + width, top, 32).Count == 0;

        public void Moving()
        {
            _input.Move(_left + 150, 420);
            _input.Wheel(-5);
            Once("a row dragged by its text", () => DragRow(400, 60), "moved");
            Once("by a drawing of the app's", () => DragRow(400, 60, DrawingInRow), "moved");
            Once("not by a button of the app's", () => DragRow(400, 60, ButtonInRow, "pressed"), null);

            var element = Ui(() => _window.Presenter.Element);
            var place = Ui(() => _window.Root.Children.IndexOf(element));
            var clock = Stopwatch.StartNew();
            Glide(400, 800, 300);
            Ui(() => _window.Root.Children.Remove(element));
            _input.Forget();
            var farthest = 20 + (int)(clock.Elapsed.TotalSeconds * RowsPerSecond);
            Thread.Sleep(1500);
            Ui(() => _window.Root.Children.Insert(place, element));
            Thread.Sleep(600);
            var stopped = ButtonAt(400);
            Right("a glide stops when the page leaves the window", stopped > 0 && stopped < farthest, $"row {stopped}, not before {farthest}");
            Thread.Sleep(500);
            var after = ButtonAt(400);
            Right("and stays where it is", after == stopped, $"row {stopped}, then row {after}");

            Closing("a click whose handler closes the page", () => Click(35, 30), "name");
            Closing("a drop whose handler closes the page", () => DragRow(400, 60), "moved");
            Once("the page opened after them takes a click", () => Click(35, 30), "name");
        }

        private void Closing(string what, Action act, string said)
        {
            Ui(() => _window.Said += Hide);
            Once(what, act, said);
            Right("and it is closed", Ui(() => _window.Presenter) == null, "it is open");
            Ui(() =>
            {
                _window.Said -= Hide;
                if (_window.Presenter == null)
                {
                    _window.Show();
                }
            });
            Thread.Sleep(600);
        }

        private void Hide(string said)
        {
            if (_window.Presenter != null)
            {
                _window.Hide();
            }
        }

        public void Text()
        {
            const int Line = TextTwin.LineHeight;
            const int Wide = 210;

            Ui(() =>
            {
                var column = TextTwin.Create();
                Grid.SetColumn(column, 1);
                _window.Root.Children.Add(column);
                ((Microsoft.UI.Windowing.OverlappedPresenter)_window.AppWindow.Presenter).IsAlwaysOnTop = true;
                _window.Presenter.Open(new TextLoom(new TextViewModel()));
            });

            Rectangle Ink(double left, int line)
            {
                var (x, y) = _input.Screen(left, line * Line);
                var (right, bottom) = _input.Screen(left + Wide, line * Line + Line);
                using var bitmap = new Bitmap(right - x, bottom - y);
                using (var graphics = Graphics.FromImage(bitmap))
                {
                    graphics.CopyFromScreen(x, y, 0, 0, bitmap.Size);
                }

                var ink = Rectangle.Empty;
                for (int i = 0; i < bitmap.Width; i++)
                {
                    for (int j = 0; j < bitmap.Height; j++)
                    {
                        if (bitmap.GetPixel(i, j).G < 160)
                        {
                            ink = ink.IsEmpty ? new Rectangle(i, j, 1, 1) : Rectangle.Union(ink, new Rectangle(i, j, 1, 1));
                        }
                    }
                }

                return ink;
            }

            void Compare(string when)
            {
                Thread.Sleep(1500);
                Log($"{when}: Windows says {Ui(() => new Windows.UI.ViewManagement.UISettings().TextScaleFactor)}");
                Shot($"text-{when}");
                for (int i = 0; i < TextTwin.Lines.Length; i++)
                {
                    var ours = Ink(_left, i);
                    var theirs = Ink(_left + TextTwin.Aside, i);
                    var same = !theirs.IsEmpty && Math.Abs(ours.Width - theirs.Width) <= 1 && Math.Abs(ours.Height - theirs.Height) <= 1;
                    Right($"{when}, line {i} is {ours.Width} by {ours.Height}", same, $"XAML's is {theirs.Width} by {theirs.Height}");
                }
            }

            using var changed = new AutoResetEvent(false);
            var settings = Ui(() => new Windows.UI.ViewManagement.UISettings());
            Ui(() => settings.TextScaleFactorChanged += (_, _) => changed.Set());
            Compare("start");
            Log("waiting for another text size");
            for (int i = 1; changed.WaitOne(60000); i++)
            {
                Compare($"change {i}");
            }
        }

        public void SettingsRows()
        {
            void Burst(string name, Action act)
            {
                var (x, y) = _input.Screen(_left + 10, 60);
                var shots = new List<(double, Bitmap)>();
                act();
                var watch = System.Diagnostics.Stopwatch.StartNew();
                while (watch.ElapsedMilliseconds < 600)
                {
                    var bitmap = new Bitmap(40, 280);
                    using var graphics = Graphics.FromImage(bitmap);
                    graphics.CopyFromScreen(x, y, 0, 0, bitmap.Size);
                    shots.Add((watch.Elapsed.TotalMilliseconds, bitmap));
                    Thread.Sleep(5);
                }

                using var strip = new Bitmap(40 * shots.Count, 280);
                using (var graphics = Graphics.FromImage(strip))
                {
                    for (int i = 0; i < shots.Count; i++)
                    {
                        graphics.DrawImageUnscaled(shots[i].Item2, i * 40, 0);
                        shots[i].Item2.Dispose();
                    }
                }

                strip.Save(Path.Combine(AppContext.BaseDirectory, $"check-{name}.png"));
                Log($"{name}: {string.Join(" ", shots.Select(shot => (int)shot.Item1))}");
            }

            _input.Move(5, 5);
            Thread.Sleep(400);
            Shot("rests");
            _input.Move(_left + 200, 120);
            Thread.Sleep(400);
            Shot("hovers");
            _input.Button(true);
            Thread.Sleep(300);
            Shot("presses");
            Burst("ticks", () => _input.Button(false));
            Thread.Sleep(300);
            Shot("ticked");
            Burst("unticks", () => _input.Click(_left + 200, 120));
            _input.Move(_left + 200, 260);
            _input.Button(true);
            Thread.Sleep(300);
            Shot("chooses");
            Burst("chosen", () => _input.Button(false));
            Thread.Sleep(300);
            Expect("a press on the box itself", () => Click(44, 70), "check 0 false");
            Expect("a press on a circle", () => Click(44, 330), "radio 2");
            _input.Click(36, 103);
            Thread.Sleep(400);
            Shot("ends");

            Ui(() => _window.Root.FlowDirection = FlowDirection.RightToLeft);
            Thread.Sleep(500);
            Shot("mirrored");
            Expect("a press in a window from right to left", () => _input.Click(200, 67), "check 0 true");
        }

        private void Mark(Microsoft.UI.Composition.CompositionPropertySet scroll)
        {
            if (scroll == null)
            {
                Microsoft.UI.Xaml.Hosting.ElementCompositionPreview.SetElementChildVisual(_window.Root, null);
                return;
            }

            var mark = scroll.Compositor.CreateSpriteVisual();
            mark.Brush = scroll.Compositor.CreateColorBrush(Windows.UI.Color.FromArgb(255, 255, 0, 0));
            mark.Size = new(24, 24);
            var follow = scroll.Compositor.CreateExpressionAnimation("Clamp(-scrollViewer.Translation.Y, 0, 200)");
            follow.SetReferenceParameter("scrollViewer", scroll);
            mark.StartAnimation("Offset.Y", follow);
            Microsoft.UI.Xaml.Hosting.ElementCompositionPreview.SetElementChildVisual(_window.Root, mark);
        }

        public void Settings()
        {
            var settings = _window.Settings;
            Shot("start");
            Right("the page has the app's values", Ui(() => _window.Presenter.View is NotificationsLoom { IsOpen: true }), "it isn't open");

            Click(200, 307);
            Right("a check box reaches the view model", !Ui(() => settings.InAppSounds), "it doesn't");
            Thread.Sleep(400);
            Shot("flipped");
            Ui(() => settings.InAppSounds = true);
            Thread.Sleep(400);
            Shot("set back");

            Click(200, 128);
            Right("a row opens another page", Ui(() => _window.Presenter.View is ExceptionsLoom { IsOpen: true }), "it doesn't");
            Shot("exceptions");
            Expect("a click on a chat", () => Click(200, 80), "chat 2");
            _input.Move(_left + 200, 400);
            _input.Wheel(-60);
            Shot("far");
            var far = Ui(() => _window.Presenter.ScrollPosition);
            Right("the presenter says how far", far > 1000, $"{far}");
            Ui(() => _window.OpenSettings());
            Ui(() => Mark(_window.Presenter.Scroll));
            Right("another page starts at the top", Ui(() => _window.Presenter.ScrollPosition) == 0, "it doesn't");
            Thread.Sleep(400);
            Shot("top mark");
            Ui(() => { _window.OpenScope(settings.Scopes[1]); _window.Presenter.ScrollTo(far); });
            Shot("same place");
            Thread.Sleep(400);
            Right("the page comes back where it was", Math.Abs(Ui(() => _window.Presenter.ScrollPosition) - far) < 0.5, $"{Ui(() => _window.Presenter.ScrollPosition)}, not {far}");
            Shot("far mark");
            Ui(() => Mark(null));
            Ui(() => { for (int i = 0; i < 10; i++) settings.Scopes[1].Chats.RemoveAt(0); });
            Thread.Sleep(400);
            Shot("ten gone");
            Ui(() => settings.Scopes[1].Chats.Clear());
            Thread.Sleep(400);
            Shot("empty");
            Ui(() => _window.OpenSettings());
            Thread.Sleep(400);
            Shot("back");
            var before = Ui(() => _window.Presenter.View);
            Ui(() => _window.Presenter.Close());
            Right("closing closes the view", !Ui(() => before.IsOpen), "it doesn't");
            Ui(() => settings.InAppSounds = false);
            Ui(() => KindsCheck.RunAsync(_window.Presenter, Right)).Wait();
            Ui(() => LibraryCheck.RunAsync(_window, Right)).Wait();
        }

        public void Materials()
        {
            var fallback = Color.FromArgb(0xf9, 0xf9, 0xf9);
            Log($"effects: transparency {new Windows.UI.ViewManagement.UISettings().AdvancedEffectsEnabled}, fast {Ui(() => new Microsoft.UI.Composition.CompositionCapabilities().AreEffectsFast())}, energy saver {Windows.System.Power.PowerManager.EnergySaverStatus}");
            Ui(() => _window.Resize(700, 480));
            Ui(() => _window.Presenter.Open(new MaterialsLoom(new MaterialsViewModel())));
            List<Color> header = null;
            Right("the header blurs the rows under it", Comes(() => Spread(header = Headers()) >= 6 && header.Any(x => Distance(x, fallback) >= 6)), Said(header));
            var light = header;
            Shot("materials");
            Twin("light", () => new AcrylicBrush
            {
                TintColor = Windows.UI.Color.FromArgb(255, 0xfc, 0xfc, 0xfc),
                TintOpacity = 0,
                TintLuminosityOpacity = 1,
                FallbackColor = Windows.UI.Color.FromArgb(255, 0xf9, 0xf9, 0xf9)
            });
            Blurs();

            if (Environment.UserName == "WDAGUtilityAccount")
            {
                Transparency(false);
                Right("transparency off draws the fallback", Comes(() => (header = Headers()).All(x => Distance(x, fallback) <= 2)), Said(header));
                Shot("transparency off");
                Transparency(true);
                Right("and on again the material", Comes(() => Spread(header = Headers()) >= 6), Said(header));
                BlurOff();
            }
            else
            {
                Log("skipped: transparency is turned off and on only in Windows Sandbox");
            }

            var brush = Ui(() => LoomThemeColor.From("header", new AcrylicBrush
            {
                TintColor = Windows.UI.Color.FromArgb(255, 0x30, 0x80, 0xff),
                TintOpacity = 0.4,
                TintLuminosityOpacity = 0.5,
                FallbackColor = Windows.UI.Color.FromArgb(255, 0x30, 0x80, 0xff)
            }));
            Right("an acrylic brush becomes a material", brush is { Color: 0xff3080ff, Material: { Tint: 0xff3080ff, TintOpacity: 0.4, LuminosityOpacity: 0.5 } },
                $"{brush.Color:x8} {brush.Material?.Tint:x8} {brush.Material?.TintOpacity} {brush.Material?.LuminosityOpacity}");
            Ui(() => _window.Presenter.Theme(false, [.. Look.Colors(false).Where(x => x.Name != "header"), brush], Look.Fonts));
            Right("its colours change in place", Comes(() => (header = Headers()).Zip(light).All(x => Distance(x.First, x.Second) >= 10) && Spread(header) >= 6), Said(header));
            Shot("blue");
            var bottom = Ui(() => _window.Presenter.Element.ActualHeight) - 40;
            var panel = Mean(150, bottom - 6, 250, bottom + 6);
            Right("so does the panel", Distance(panel, Color.FromArgb(0x30, 0x80, 0xff)) >= 6 && panel.R + panel.G + panel.B > 3 * 0x40, Said([panel]));
            Twin("blue", () => new AcrylicBrush
            {
                TintColor = Windows.UI.Color.FromArgb(255, 0x30, 0x80, 0xff),
                TintOpacity = 0.4,
                TintLuminosityOpacity = 0.5,
                FallbackColor = Windows.UI.Color.FromArgb(255, 0x30, 0x80, 0xff)
            });
            Twin("dark", () => new AcrylicBrush
            {
                TintColor = Windows.UI.Color.FromArgb(255, 0x2c, 0x2c, 0x2c),
                TintOpacity = 0.15,
                FallbackColor = Windows.UI.Color.FromArgb(255, 0x2c, 0x2c, 0x2c)
            });

            var opaque = new LoomThemeColor("header", 0xff3080ff, material: new LoomMaterial(0xff3080ff, 1, 0.5));
            Ui(() => _window.Presenter.Theme(false, [.. Look.Colors(false).Where(x => x.Name != "header"), opaque], Look.Fonts));
            Right("an opaque tint is the tint and the noise", Comes(() => (header = Headers()).All(x => Distance(x, Color.FromArgb(0x30, 0x80, 0xff)) <= 4) && Spread(header) <= 2), Said(header));

            var plain = Ui(() => LoomThemeColor.From("header", new AcrylicBrush { FallbackColor = Windows.UI.Color.FromArgb(255, 0xf9, 0xf9, 0xf9), AlwaysUseFallback = true }));
            Right("an acrylic brush that always falls back has no material", plain is { Color: 0xfff9f9f9, Material: null }, $"{plain.Color:x8} {plain.Material}");
            Ui(() => _window.Presenter.Theme(false, [.. Look.Colors(false).Where(x => x.Name != "header"), plain], Look.Fonts));
            Right("and draws its fallback", Comes(() => (header = Headers()).All(x => Distance(x, fallback) <= 2)), Said(header));

            Ui(() => _window.Presenter.Theme(false, Look.Colors(false), Look.Fonts));
            Ui(() => _window.Presenter.Close());
        }

        private static LoomThemeColor BlurColor(LoomMaterial material) => new("header", BubbleFallback, material: material);

        private void Header(LoomThemeColor color) => Ui(() => _window.Presenter.Theme(false, [.. Look.Colors(false).Where(x => x.Name != "header"), color], Look.Fonts));

        private void Blurs()
        {
            foreach (var (name, tint, saturation) in new[] { ("light blur", BubbleTint, BubbleSaturation), ("dark blur", 0x78787878u, BubbleSaturation), ("colored blur", 0x7820a060u, BubbleSaturation), ("unsaturated blur", BubbleTint, 1) })
            {
                var color = Windows.UI.Color.FromArgb((byte)(tint >> 24), (byte)(tint >> 16), (byte)(tint >> 8), (byte)tint);
                Twin(name, () => new BlurBrush(color, (float)saturation), _ => BlurColor(LoomMaterial.Blur(tint, saturation)));
            }

            var refused = Ui(() => new[] { (LoomMaterialKind.Blur, double.NaN), (LoomMaterialKind.Blur, double.PositiveInfinity), ((LoomMaterialKind)7, 1.0) }.Select(x => Given(x.Item1, x.Item2)).ToList());
            Right("a material that means nothing is refused", refused.All(x => x == LoomStatus.BadCall), string.Join(", ", refused));
            Right("and so it is in C#", Throws(() => LoomMaterial.Blur(BubbleTint, double.NaN)), "it isn't");
            Header(Look.Colors(false).Single(x => x.Name == "header"));
        }

        private unsafe LoomStatus Given(LoomMaterialKind kind, double saturation)
        {
            using var arena = new LoomArena();
            var material = new LoomPresenterMaterial { Name = arena.String("header"), Tint = BubbleTint, Kind = kind, Saturation = saturation };
            return LoomNative.loom_presenter_materials(_window.Presenter.Handle, &material, 1);
        }

        private static bool Throws(Action act)
        {
            try
            {
                act();
                return false;
            }
            catch (ArgumentOutOfRangeException)
            {
                return true;
            }
        }

        private void BlurOff()
        {
            const double Uncovered = 240;
            Header(BlurColor(LoomMaterial.Blur(BubbleTint, BubbleSaturation)));
            Transparency(false);
            ScrollTo(60);
            List<Color> drawn = null;
            List<Color> expected = null;
            Right("transparency off draws the color of a blur with its alpha", Comes(() =>
            {
                drawn = Strips(0);
                expected = [.. Strips(Uncovered).Select(x => Over(x, BubbleFallback))];
                return drawn.Zip(expected).All(x => Distance(x.First, x.Second) <= 2);
            }), $"{Said(drawn)}, not {Said(expected)}");
            Shot("blur off");
            Transparency(true);
            Header(Look.Colors(false).Single(x => x.Name == "header"));
            ScrollTo(0);
        }

        private static Color Over(Color under, uint color)
        {
            var alpha = (color >> 24) / 255.0;
            int Mixed(int from, uint to) => (int)Math.Round(from * (1 - alpha) + (to & 0xff) * alpha);
            return Color.FromArgb(Mixed(under.R, color >> 16), Mixed(under.G, color >> 8), Mixed(under.B, color));
        }

        private void Twin(string name, Func<AcrylicBrush> make) => Twin($"acrylic, {name}", make, x => LoomThemeColor.From("header", x));

        private void Twin(string name, Func<Brush> make, Func<Brush, LoomThemeColor> read)
        {
            var twin = Ui(() =>
            {
                var brush = make();
                var made = new Border { Width = 120, Height = 48, Margin = new Thickness(16), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Bottom, Background = brush };
                _window.Root.Children.Add(made);
                _window.Presenter.Theme(false, [.. Look.Colors(false).Where(x => x.Name != "header"), read(brush)], Look.Fonts);
                return made;
            });
            Comes(() => Ui(() => twin.ActualHeight) > 0);
            var at = Ui(() => twin.TransformToVisual(_window.Root).TransformPoint(default));
            Color xaml = default;
            Color loom = default;
            Right($"the header is XAML's {name}", Comes(() =>
            {
                xaml = Mean(at.X - _left + 10, at.Y + 12, at.X - _left + 110, at.Y + 36);
                loom = Mean(200, 12, 300, 36);
                return Distance(loom, xaml) <= 2;
            }), $"Loom {Said([loom])}, XAML {Said([xaml])}");
            Shot($"twin {name}");
            Ui(() => _window.Root.Children.Remove(twin));
            var (width, height) = Ui(() => (_window.Presenter.Element.ActualWidth, _window.Presenter.Element.ActualHeight));
            OverRows($"the header, {name},", make, 0, 0, width, 0, 2);
            OverRows($"the panel, {name},", make, 16, height - 64, width - 32, 24, -1);
        }

        private void OverRows(string name, Func<Brush> make, double x, double y, double width, double radius, int repeats)
        {
            const double Repeat = 120;
            var there = y + repeats * Repeat;
            var twin = Ui(() =>
            {
                var made = new Border { Width = width, Height = 48, Margin = new Thickness(x, there, 0, 0), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, CornerRadius = new CornerRadius(radius), Background = make() };
                Grid.SetColumn(made, 1);
                _window.Root.Children.Add(made);
                return made;
            });
            Comes(() => Ui(() => twin.ActualHeight) > 0);
            int widest = 0;
            foreach (var position in new[] { 60.0, 80, 100 })
            {
                ScrollTo(position);
                List<Color> loom = null;
                List<Color> xaml = null;
                Right($"{name} blurs the rows at {position} as XAML's does", Comes(() =>
                {
                    loom = Strips(y);
                    xaml = Strips(there);
                    return loom.Zip(xaml).All(strip => Distance(strip.First, strip.Second) <= 2);
                }), $"Loom {Said(loom)}, XAML {Said(xaml)}");
                widest = Math.Max(widest, Spread(xaml));
            }

            Right($"{name} has the rows behind it", widest >= 6, $"{widest}");
            Shot(name.Replace(",", ""));
            Ui(() => _window.Root.Children.Remove(twin));
            ScrollTo(0);
        }

        private List<Color> Strips(double top) => [.. Enumerable.Range(0, 12).Select(i => Mean(200, top + i * 4, 300, top + i * 4 + 4))];

        private List<Color> Headers()
        {
            var means = new List<Color>();
            foreach (var position in new[] { 0.0, 20, 40, 60, 80, 100 })
            {
                ScrollTo(position);
                means.Add(Mean(200, 12, 300, 36));
            }

            ScrollTo(0);
            return means;
        }

        private void ScrollTo(double position)
        {
            Ui(() => _window.Presenter.ScrollTo(position));
            if (!Comes(() => RowsAt(position)))
            {
                Shot("rows");
                throw new InvalidOperationException($"the rows don't scroll to {position}");
            }
        }

        private bool RowsAt(double position)
        {
            Color[] rows = [Color.FromArgb(0xe5, 0x39, 0x35), Color.FromArgb(0x1e, 0x88, 0xe5), Color.FromArgb(0x43, 0xa0, 0x47)];
            return new[] { 10, 30, 50, 70, 90, 110 }.All(y => Distance(Pixels(4, 48 + y, 4, 48 + y)[0], rows[((int)(position + y) / 40 + 1) % 3]) <= 8);
        }

        private static bool Comes(Func<bool> state)
        {
            var clock = Stopwatch.StartNew();
            while (!state())
            {
                if (clock.Elapsed > TimeSpan.FromSeconds(10))
                {
                    return false;
                }

                Thread.Sleep(50);
            }

            return true;
        }

        private Color Mean(double x, double y, double right, double bottom)
        {
            var pixels = Pixels(x, y, right, bottom);
            return Color.FromArgb((int)pixels.Average(p => p.R), (int)pixels.Average(p => p.G), (int)pixels.Average(p => p.B));
        }

        private static int Distance(Color a, Color b) => Math.Max(Math.Abs(a.R - b.R), Math.Max(Math.Abs(a.G - b.G), Math.Abs(a.B - b.B)));

        private static int Spread(List<Color> colors) => colors.Max(a => colors.Max(b => Distance(a, b)));

        private static string Said(List<Color> colors) => string.Join(" ", colors.Select(x => $"#{x.R:x2}{x.G:x2}{x.B:x2}"));

        private void Transparency(bool on)
        {
            using (var key = Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"))
            {
                key.SetValue("EnableTransparency", on ? 1 : 0, RegistryValueKind.DWord);
            }

            SendMessageTimeout(0xffff, 0x1a, 0, "ImmersiveColorSet", 2, 2000, out _);
            var settings = new Windows.UI.ViewManagement.UISettings();
            Comes(() => settings.AdvancedEffectsEnabled == on);
            Log($"transparency {(on ? "on" : "off")}: Windows says {settings.AdvancedEffectsEnabled}");
        }

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern nint SendMessageTimeout(nint window, uint message, nint wParam, string lParam, uint flags, uint timeout, out nint result);

#if DEBUG
        public void Reload()
        {
            var folder = AppContext.BaseDirectory;
            var page = Path.Combine(folder, "Views", "Notifications.loom");
            var exceptions = Path.Combine(folder, "Views", "Exceptions.loom");
            var fields = Path.Combine(folder, "Pages", "fields.loom");
            var prelude = Path.Combine(folder, "Pages", "unigram.prelude.loom");
            var settings = _window.Settings;

            void Save(string path, string from, string to)
            {
                var text = File.ReadAllText(path);
                Right($"there is a {from}", text.Contains(from), "there isn't");
                File.WriteAllText(path, text.Replace(from, to));
                Thread.Sleep(700);
            }

            string Mistake() => Ui(() => _window.Presenter.Mistake);

            Log("a page");
            Click(200, 307);
            Right("a check box is off", !Ui(() => settings.InAppSounds), "it is on");
            _input.Move(5, 5);
            Shot("before");
            Save(page, "VStack(spacing: 16", "VStack(spacing: 40");
            Shot("spaced");
            Save(page, "VStack(spacing: 40", "VStack(spacing: 16");
            Shot("after");
            Right("no mistake is shown", Mistake() == null, Mistake());
            Save(page, "isOn: $inAppSounds", "isOn: $isContactEnabled");
            Click(200, 307);
            Right("the new page is the one that is pressed", !Ui(() => settings.IsContactEnabled || settings.InAppSounds), "it isn't");

            Log("a mistake");
            Save(page, "Section(header: l10n(\"Events\"))", "Sektion(header: l10n(\"Events\"))");
            Shot("mistake");
            Log(Mistake());
            Right("the mistake has its line", Mistake()?.Contains("Notifications.loom:") == true, Mistake());
            Ui(() => settings.IsContactEnabled = true);
            Click(200, 307);
            Right("the old page still works", !Ui(() => settings.IsContactEnabled), "it doesn't");
            Save(page, "Sektion(", "Section(");
            Right("it goes away", Mistake() == null, Mistake());
            Click(200, 128);
            Right("another page opens", Ui(() => _window.Presenter.View is ExceptionsLoom { IsOpen: true }), "it doesn't");

            Log("a list");
            _input.Move(_left + 200, 400);
            _input.Wheel(-60);
            Thread.Sleep(800);
            Click(200, 400);
            var chat = Heard().Last();
            Shot("list");
            Save(exceptions, "lineLimit(1)", "lineLimit(1).foreground(.danger)");
            Shot("list after");
            Expect("the same chat is there", () => Click(200, 400), chat);

            Log("the prelude");
            Ui(() => _window.OpenSettings());
            Thread.Sleep(400);
            Shot("prelude");
            Save(prelude, "cornerRadius", "opacity(0.5).cornerRadius");
            Shot("prelude after");
            Right("no mistake is shown", Mistake() == null, Mistake());

            Log("typing");
            Ui(() => _window.Open("Pages/fields.loom"));
            Thread.Sleep(400);
            Expect("typing", () => { Click(60, 76); _input.Type("hello"); }, "name hello");
            Save(fields, "TextField($name, placeholder: \"Name\")", "TextField($name, placeholder: \"Name\").margin(top: 8)");
            Shot("typed");
            Expect("going on", () => _input.Type(" you"), "name hello you");
            Save(fields, "name = \"From the page\"", "for i in range(1000000000) { name = \"\\(i)\" }");
            Expect("a handler that never ends is stopped, and the page goes on", () => { Click(30, 30); Click(60, 76); }, "nameFocus true");
            Save(fields, "for i in range(1000000000) { name = \"\\(i)\" }", "name = \"From the page\"");
            Expect("and the page as it was", () => Click(30, 30), "set");
            Shot("last");
        }
#endif

        private static IEnumerable<DependencyObject> Inside(DependencyObject from)
        {
            for (int i = 0; i < VisualTreeHelper.GetChildrenCount(from); i++)
            {
                var child = VisualTreeHelper.GetChild(from, i);
                yield return child;
                foreach (var next in Inside(child))
                {
                    yield return next;
                }
            }
        }

        private IEnumerable<TextBox> Boxes() => Inside(_window.Presenter.Element).OfType<TextBox>();

        private Control Editing()
        {
            var focused = FocusManager.GetFocusedElement(_window.Root.XamlRoot);
            return focused is TextBox or PasswordBox ? (Control)focused : null;
        }

        private void Find(string text)
        {
            var (x, y) = Ui(() =>
            {
                var box = Boxes().First(x => x.Text == text);
                var at = box.TransformToVisual(_window.Presenter.Element).TransformPoint(new Windows.Foundation.Point((float)box.ActualWidth / 2, (float)box.ActualHeight / 2));
                return ((double)at.X, (double)at.Y);
            });
            Click(x, y);
        }

        private double FieldBelow(double y)
        {
            var column = Pixels(290, y, 290, y + 88);
            var gap = Array.FindIndex(column, color => !White(color));
            var from = Array.FindIndex(column, gap, White);
            var to = Array.FindIndex(column, from, color => !White(color));
            return y + (from + to) / 2 / _input.Scale;
        }

        private static bool White(Color color) => color.R == 255 && color.G == 255 && color.B == 255;

        private string Row()
        {
            lock (_said)
            {
                return _said.FindLast(x => x.StartsWith("row "))?.Split(' ')[1];
            }
        }

        private double ListTop()
        {
            var box = Boxes().First(x => x.PlaceholderText.StartsWith("Field "));
            var lane = VisualTreeHelper.GetParent(VisualTreeHelper.GetParent(VisualTreeHelper.GetParent(box))) as UIElement;
            return lane.TransformToVisual(_window.Presenter.Element).TransformPoint(default).Y;
        }

        public void Openings(int times, string said)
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
            Expect("a click", () => Click(said == "tap 1" ? 66 : 30, said == "tap 1" ? 60 : 30), said);
        }

        private void OnSaid(string text)
        {
            lock (_said)
            {
                _said.Add(text);
            }
        }

        private void Drag(double x, double y, params double[] to)
        {
            _input.Move(_left + x, y);
            _input.Button(true);
            foreach (var next in to)
            {
                _input.Move(_left + next, y);
                _input.Move(_left + next, y);
            }

            _input.Button(false);
            Thread.Sleep(250);
        }

        private void DragRow(double y, double by, double x = 60, string shot = "lifted")
        {
            _input.Move(_left + x, y);
            _input.Button(true);
            for (int i = 1; i <= 10; i++)
            {
                _input.Move(_left + x, y + by * i / 10);
                Thread.Sleep(16);
            }

            Shot(shot);
            _input.Button(false);
            Thread.Sleep(500);
        }

        private (List<string> Dropped, List<string> Clicked) HoldRow(double y, int milliseconds, double then, string shot)
        {
            var edge = Ui(() => _window.Presenter.Element.TransformToVisual(_window.Root).TransformPoint(new Windows.Foundation.Point(0, _window.Presenter.Element.ActualHeight)).Y) - 4;
            lock (_said)
            {
                _said.Clear();
            }

            Glide(y, edge, milliseconds);
            Shot(shot);
            _input.Button(false);
            Thread.Sleep(500);
            var dropped = Heard();
            lock (_said)
            {
                _said.Clear();
            }

            Click(60, then > 0 ? then : edge - 6);
            return (dropped, Heard());
        }

        private void Glide(double from, double to, int milliseconds)
        {
            _input.Move(_left + 60, from);
            _input.Button(true);
            for (int i = 1; i <= 10; i++)
            {
                _input.Move(_left + 60, from + (to - from) * i / 10);
                Thread.Sleep(16);
            }

            Thread.Sleep(milliseconds);
        }

        private int ButtonAt(double y)
        {
            foreach (var next in new[] { y, y + 16 })
            {
                lock (_said)
                {
                    _said.Clear();
                }

                Click(ButtonInRow, next);
                var row = Heard().FirstOrDefault(x => x.StartsWith("pressed row"));
                if (row != null)
                {
                    return int.Parse(row["pressed row".Length..]);
                }
            }

            return -1;
        }

        private static int RowAt(double y) => 1 + (int)((y - FirstRow) / RowHeight);

        private static (int From, int To)? Moved(List<string> heard)
        {
            var parts = heard.Count == 1 ? heard[0].Split(' ') : [];
            return parts.Length == 3 && parts[0] == "moved" ? (int.Parse(parts[1]), int.Parse(parts[2])) : null;
        }

        private Color[] Pixels(double x, double y, double right, double bottom)
        {
            var (a, b) = _input.Screen(_left + x, y);
            var (c, d) = _input.Screen(_left + right, bottom);
            using var bitmap = new Bitmap(Math.Max(1, c - a), Math.Max(1, d - b));
            using (var graphics = Graphics.FromImage(bitmap))
            {
                graphics.CopyFromScreen(a, b, 0, 0, bitmap.Size);
            }

            return Enumerable.Range(0, bitmap.Width * bitmap.Height).Select(i => bitmap.GetPixel(i % bitmap.Width, i / bitmap.Width)).ToArray();
        }

        private static bool Blue(Color color) => color.B > color.R + 100 && color.G < 180;

        private bool Blue(double x, double y) => Blue(Pixels(x, y, x, y)[0]);

        private int Length(double y) => (int)(Pixels(16, y, 316, y).Count(Blue) / _input.Scale);

        private List<double> Rows()
        {
            var column = Pixels(4, 222, 4, 620);
            var tops = new List<double>();
            for (int i = 1; i < column.Length; i++)
            {
                if (column[i] != column[i - 1])
                {
                    tops.Add(222 + i / _input.Scale);
                }
            }

            if (tops[0] - 222 > 46)
            {
                tops.Insert(0, tops[0] - 48);
            }

            return tops.Select(x => x + 24).Where(x => x < 600).ToList();
        }

        private List<string> Heard()
        {
            lock (_said)
            {
                return _said.ToList();
            }
        }

        private void Once(string what, Action act, string said)
        {
            lock (_said)
            {
                _said.Clear();
            }

            act();
            var heard = Heard();
            var right = said == null ? heard.Count == 0 : heard.Count == 1 && heard[0].StartsWith(said);
            Right(what, right, $"expected {said ?? "nothing"} once, heard {string.Join(", ", heard)}");
        }

        private void Put(int at, string text)
        {
            Ui(() =>
            {
                var box = (TextBox)Editing();
                box.Select(at, 0);
                box.SelectedText = text;
                box.Select(at + text.Length, 0);
            });
            Thread.Sleep(200);
        }

        private void Kept(string what, string text, int caret = -1)
        {
            var (now, at) = Ui(() =>
            {
                var box = (TextBox)Editing();
                return (box.Text, box.SelectionStart);
            });
            Right(what, now == text && (caret < 0 || at == caret), $"{now} with the caret at {at}");
        }

        private object Focused() => Ui(() => FocusManager.GetFocusedElement(_window.Root.XamlRoot));

        private void Click(double x, double y, int settle = 250)
        {
            _input.Move(_left + x - 1, y);
            _input.Move(_left + x, y);
            _input.Button(true);
            _input.Button(false);
            Thread.Sleep(settle);
        }

        private void Tap(double x, double y, bool taps = true, int settle = 250)
        {
            _input.Finger(PointerPresses, _left + x, y);
            _input.Finger(taps ? PointerReleases : PointerCancels, _left + x, y);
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

        public void Shot(string name, double width = 620, double height = 850)
        {
            var (x, y) = _input.Screen(0, 0);
            var (right, bottom) = _input.Screen(width, height);
            using var bitmap = new Bitmap(right - x, bottom - y);
            using (var graphics = Graphics.FromImage(bitmap))
            {
                graphics.CopyFromScreen(x, y, 0, 0, bitmap.Size);
            }

            bitmap.Save(Path.Combine(AppContext.BaseDirectory, $"check-{name}.png"));
        }

        public T Ui<T>(Func<T> act)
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

        public void Ui(Action act) => Ui(() =>
        {
            act();
            return true;
        });
    }
}
