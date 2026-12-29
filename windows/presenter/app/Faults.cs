using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using Loom.Views;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Loom
{
    internal sealed partial class Check
    {
        private readonly List<string> _caught = new();
        private readonly List<string> _refused = new();
        private string _told;
        private FaultsViewModel _faults;
        private FaultsLoom _faulty;
        private Action<LoomArgument> _live;
        private int _ended;
        private int _cancelled;
        private Action _also;
        private int _valued;

        public void Faults()
        {
            var thread = Ui(() => Environment.CurrentManagedThreadId);
            LoomView.UnhandledException += (sender, args) =>
            {
                var isShared = args.Exception.Message is "text" or "number" || args.Exception.Message.StartsWith("glyph");
                var right = sender == (isShared ? null : _faulty) && Environment.CurrentManagedThreadId == thread && args.Exception.StackTrace.Contains(nameof(FaultsViewModel.Try));
                _caught.Add(right ? args.Exception.Message : $"{args.Exception} of {sender} on {Environment.CurrentManagedThreadId}");
                args.Handled = true;
                Interlocked.Exchange(ref _also, null)?.Invoke();
            };

            LoomView.PageFault += (sender, args) =>
            {
                if (args.Kind == LoomFaultKind.App)
                {
                    _refused.Add($"{(sender == _faulty ? "" : "another page: ")}{args.Stops} {args.Page} {args.Details}");
                }
            };

            Ui(() => OpenFaults("value 1"));
            Stopped("a page opens with a value that throws", "value 1");
            Ui(() => { _faulty.Ask(2); _faulty.Follow(3); });
            Page("and is there once it asks for another", ["value 2", "live 3", "row 1"], []);
            Ui(() => { _window.Presenter.Close(); OpenFaults("live 1"); });
            Stopped("a page opens with a source that throws", "live 1");
            Ui(() => _faulty.Follow(2));
            Page("and is there once it follows another", ["value 1", "live 2", "row 1"], []);
            Ui(_window.Presenter.Close);

            foreach (var indexed in new[] { false, true })
            {
                var by = indexed ? "by index" : "by key";
                string Rows() => string.Join(", ", Says(_window.Presenter.Handle).Where(x => x.StartsWith("row")));
                Ui(() => { OpenFaults(); _faulty.Index(indexed); _faults.Rows.Clear(); });
                Page($"a list {by} is empty", ["value 1"], ["row 1"]);
                Ui(() =>
                {
                    _faults.Faults.UnionWith(["row 2", "row 5"]);
                    var rows = Enumerable.Range(1, 6).Select(x => new FaultRow(_faults, x)).ToList();
                    foreach (var row in rows) _faults.Rows.Add(row);
                });
                Page($"two rows of a read throw, {by}", ["row 1", "row 3", "row 4", "row 6"], ["row 2", "row 5", "row", "row "], "row 2", "row 5");
                Told("and the app hears of each", "Boundary Faults.loomp row 2", "Boundary Faults.loomp row 5");
                Log($"  {Ui(Rows)}");
                Dictionary<string, ulong> before = null;
                Ui(() => { before = RowItems(); _faults.Faults.Clear(); _faults.Suffix = "b"; for (int i = 0; i < 6; i++) _faulty.RowsRowChanged(i); });
                Page($"all of them are read again, {by}", ["row 2b", "row 5b"], []);
                Right("in their places", Ui(Rows) == string.Join(", ", Enumerable.Range(1, 6).Select(x => $"row {x}b")), Ui(Rows));
                Right("and the good ones stay the same views", Ui(() => { var after = RowItems(); return new[] { 1, 3, 4, 6 }.All(x => before[$"row {x}"] == after[$"row {x}b"]); }), Ui(() => $"{string.Join(", ", before)}, now {string.Join(", ", RowItems())}"));
                Ui(_window.Presenter.Close);
            }

            Ui(() => OpenFaults("row 3", "text", "number", "glyph first", "make box", "measure"));
            Page("a page opens around what throws", ["value 1", "live 1", "amount", "InAppSounds", "row 1", "row 2", "row 4", "row 5", "row 6"], ["row 3"],
                "glyph first", "make box", "measure", "number", "row 3", "text");

            Ui(() => { _faults.Faults.Clear(); _faults.Reads.Clear(); _faulty.RowsRowChanged(2); _faulty.LocaleChanged(); _faulty.Ask(2); _faulty.Follow(2); _faulty.Place("other"); _faulty.Draw("second"); });
            Page("and shows all of it once nothing throws", ["value 2", "live 2", "amount 1.5", Strings.Get("InAppSounds", null), "row 1", "row 2", "row 3", "row 4", "row 5", "row 6"], []);
            Right("only the row that changed is read again", Ui(() => _faults.Reads.Distinct().SequenceEqual([3])), Ui(() => string.Join(", ", _faults.Reads)));
            Right("a content that couldn't be made is made by its next name", Ui(() => _faulty.Boxes.Asked.Contains("make other")), Ui(() => string.Join(", ", _faulty.Boxes.Asked)));

            Ui(() => { _faults.Faults.Add("row 3"); _faulty.RowsRowChanged(2); });
            Page("a row that is read alone and throws is left out", ["row 2", "row 4"], ["row 3", "row", "row "], "row 3", "row 3");
            Told("and the app hears of its page", "Boundary Faults.loomp row 3");
            Page("and heard no more of with the next update", ["row 4"], ["row 3"]);
            Ui(() => { _faults.Faults.Clear(); _faulty.RowsRowChanged(2); });
            Page("until it's read again", ["row 2", "row 3", "row 4"], []);
            Ui(() => { _faults.Faults.Add("count"); _faulty.RowsRowChanged(2); });
            Page("a row of a list whose count throws is left out", ["row 2", "row 4"], ["row 3"], "count", "count");
            Told("and the app hears of its page", "Boundary Faults.loomp count");
            Ui(() => { _faults.Faults.Clear(); _faulty.RowsRowChanged(2); });
            Page("until it can be counted", ["row 2", "row 3", "row 4"], []);

            Ui(() => { _faults.Faults.Add("change box"); _faulty.Place("box"); });
            Page("a content that throws as it changes is made anew", ["value 2"], [], "change box");
            Right("after the old one is dropped", Ui(() => _faulty.Boxes.Asked.TakeLast(3).SequenceEqual(["change box", "drop", "make box"])), Ui(() => string.Join(", ", _faulty.Boxes.Asked)));

            Ui(() => _faulty.Strike("now"));
            Page("an event that doesn't throw", ["value 2"], []);
            Ui(() => { _faults.Faults.Add("now"); _faulty.Strike("now"); _faulty.Strike("next"); _faulty.Strike("now"); });
            Page("an event that throws stops nothing after it", ["value 2"], [], "now", "now");

            Ui(() => { _faults.Faults.Add("run"); _faulty.Run("run"); });
            Page("an action that throws", ["value 2"], [], "run");
            Ui(() => { _faults.Faults.UnionWith(["fetch 1", "fetch 2", "fetch 3"]); _faulty.Trying("fetch 1"); });
            Page("an async function that throws fails into the page's catch", ["caught fetch 1"], []);
            Ui(() => { _faulty.Fetch("fetch 2"); _faulty.Fetch("fetch 3"); _faulty.Fetch("fetch 4"); });
            Page("and is told to the app without one", ["caught fetch 1"], [], "fetch 2", "fetch 3");
            Ui(() => { _faults.Faults.Add("value 3"); _faulty.Work(3); });
            Page("a value that throws inside an action ends it there", ["value 2", "struck half"], ["struck whole"], "value 3");
            Told("and the app hears where", "Action Faults.loomp value 3");
            Ui(() => { _faults.Faults.Clear(); _faulty.Work(3); });
            Page("which runs to its end the next time", ["value 2", "struck whole"], []);
            Ui(() => { _faults.Faults.Add("value 3"); _faulty.Ask(3); });
            Stopped("a value that throws stops the page", "value 3");
            Ui(() => { _faults.Faults.Clear(); _faulty.Ask(4); });
            Page("until it asks for another", ["value 4", "caught fetch 1"], []);

            var ended = _ended;
            Ui(() => { _faults.Faults.Add("end 2"); _faulty.Follow(4); });
            Page("a source whose cancel throws is ended", ["live 4"], ["live 2"], "end 2");
            Right("once", _ended == ended + 1, $"{_ended - ended}");
            Ui(() => { _faults.Faults.Add("live 5"); _faulty.Follow(5); });
            Stopped("a source that throws after its first value stops the page", "live 5");
            Ui(() => _live(50));
            Stopped("and gives no other");
            Ui(() => _faulty.Follow(6));
            Page("the next one is followed", ["live 6"], []);
            Ui(() => _live(60));
            Page("and gives its values", ["live 60"], []);

            Ui(() => { _faults.Faults.Add("row 7"); _faults.Faults.Add("row 9"); for (int i = 7; i < 10; i++) _faults.Rows.Add(new FaultRow(_faults, i)); });
            Page("two of three new rows throw", ["row 1", "row 6", "row 8"], ["row 7", "row 9", "row", "row "], "row 7", "row 9");
            Told("and the app hears of both", "Boundary Faults.loomp row 7", "Boundary Faults.loomp row 9");
            Ui(() => { _faults.Rows.RemoveAt(8); _faults.Rows.RemoveAt(6); });
            Page("and are taken away", ["row 6", "row 8"], ["row 7", "row 9"]);

            var went = false;
            Ui(() =>
            {
                _faults.Faults.Add("row 10");
                _faults.Hitting = () => { _faults.Rows.Add(new FaultRow(_faults, 10)); _window.Presenter.Element.UpdateLayout(); went = true; };
                _faulty.Strike("rows");
            });
            Page("a row that throws inside an event leaves the event alone", ["row 8"], ["row 10"], "row 10");
            Right("which goes on", went, "it doesn't");

            var refused = new List<string>();
            void Refused(Action act)
            {
                try
                {
                    act();
                }
                catch (InvalidOperationException error)
                {
                    refused.Add(error.Message);
                }
            }

            Ui(() =>
            {
                _also = () => Refused(() => _window.Presenter.Open(new FaultsLoom(new FaultsViewModel())));
                _faults.Faults.Add("value 7");
                _faulty.Ask(7);
            });
            Stopped("the handler can't open a page inside an update", "value 7");
            Right("and is told so", refused.Count == 1 && refused.All(x => x.Contains("TryEnqueue")), string.Join(" | ", refused));

            Ui(() =>
            {
                _also = () =>
                {
                    _window.Presenter.Close();
                    _faults.Reads.Clear();
                    _faulty.Boxes.Asked.Clear();
                };
                _faults.Faults.Add("value 8");
                _faulty.Ask(8);
                _faulty.Place("other");
                _faulty.RowsRowChanged(2);
            });
            Thread.Sleep(300);
            Right("but it can close the page", Ui(() => !_faulty.IsOpen && _caught.Remove("value 8") && _caught.Count == 0), string.Join(", ", _caught));
            Right("which isn't asked for anything then", Ui(() => _faults.Reads.Count == 0 && _faulty.Boxes.Asked.All(x => x == "drop")),
                Ui(() => $"rows {string.Join(", ", _faults.Reads)}, contents {string.Join(", ", _faulty.Boxes.Asked)}"));

            bool IsWhollyClosed() => !_faulty.IsOpen && _faulty.Presenter == null && _window.Presenter.View == null && !_faults.IsFollowed;
            string Thrown(Action act)
            {
                try
                {
                    act();
                    return "nothing";
                }
                catch (Exception error)
                {
                    return error.Message;
                }
            }

            Ui(() => OpenFaults("end 2"));
            Thread.Sleep(300);
            Ui(() => { _faulty.Follow(2); _faulty.Place("box"); });
            Thread.Sleep(300);
            var within = Ui(() =>
            {
                _also = _window.Presenter.Close;
                return Thrown(() => { _faulty.Follow(3); _faulty.Place("other"); _faulty.Place("box"); });
            });
            Right("a page may close inside a value that it is given", Ui(() => IsWhollyClosed() && _caught.Remove("end 2") && _caught.Count == 0) && within == "nothing", $"{within}; {string.Join(", ", _caught)}");

            Ui(() => { OpenFaults("now"); _also = _window.Presenter.Close; _faulty.Strike("now"); });
            Thread.Sleep(300);
            Right("and close the page at once after an event", Ui(() => !_faulty.IsOpen && _caught.Remove("now") && _caught.Count == 0), string.Join(", ", _caught));

            Ui(() => { OpenFaults("now"); _faults.Hitting = _window.Presenter.Close; _faulty.Strike("now"); });
            Thread.Sleep(300);
            Right("an event may close its page and then throw", Ui(() => !_faulty.IsOpen && _caught.Remove("now") && _caught.Count == 0), string.Join(", ", _caught));

            Ui(() => { OpenFaults("closing"); _faults.Hitting = _window.Presenter.Close; _faulty.Strike("next"); });
            Thread.Sleep(300);
            Right("a page whose OnClosing throws is closed", Ui(() => IsWhollyClosed() && _caught.Remove("closing") && _caught.Count == 0), string.Join(", ", _caught));

            Ui(() => { OpenFaults("cancel"); _faulty.Hang(); _faulty.Hang(); });
            Thread.Sleep(300);
            var thrown = Ui(() => Thrown(_window.Presenter.Close));
            Right("a page whose cancels throw is closed, and all of them run", Ui(IsWhollyClosed) && thrown == "cancel" && _cancelled == 2, $"{thrown}, {_cancelled}");

            thrown = Ui(() => Thrown(() => OpenFaults("kept", "closing")));
            Right("a page that throws while it opens is closed", Ui(IsWhollyClosed) && thrown == "kept", thrown);

            Ui(() => { OpenFaults(); _faults.Hitting = null; _faults.Faults.Add("drop"); });
            Page("another page opens after that", ["value 1", "live 1", "row 6"], []);
            Ui(() => _window.Presenter.Close());
            Right("a content that throws as its page closes", Ui(() => _caught.Count > 0 && _caught.All(x => x == "drop")), string.Join(", ", _caught));

            foreach (var closes in new[] { false, true })
            {
                var glyph = closes ? "last" : "next";
                foreach (var (what, fault, act) in new (string, string, Action)[]
                {
                    ("a text", "text", () => _faulty.LocaleChanged()),
                    ("a format", "number", () => _faulty.LocaleChanged()),
                    ("a glyph", $"glyph {glyph}", () => _faulty.Draw(glyph)),
                    ("a content that is made", "make other", () => _faulty.Place("other")),
                    ("a content that is measured", "measure", () => _faulty.SizeChanged(_faulty.Boxes.Measured))
                })
                {
                    Ui(() => OpenFaults("make box"));
                    Thread.Sleep(300);
                    Ui(() =>
                    {
                        _caught.Clear();
                        _faults.Faults.Clear();
                        _faults.Faults.Add(fault);
                        _faults.Failing = closes ? _window.Presenter.Close : null;
                        act();
                    });
                    Thread.Sleep(300);
                    Right($"the app hears of {what} that {(closes ? "closes its page and then throws" : "throws in an update")}",
                        Ui(() => _caught.Count > 0 && _caught.All(x => x == fault) && (closes ? IsWhollyClosed() : _faulty.IsOpen)),
                        Ui(() => $"{string.Join(", ", _caught)}; {(_faulty.IsOpen ? "open" : "closed")}"));
                    Ui(_window.Presenter.Close);
                }
            }

            Ui(_caught.Clear);

            Pushes();
            if (Environment.UserName == "WDAGUtilityAccount")
            {
                Rethemes();
            }
            else
            {
                Log("skipped: animations are turned on and off only in Windows Sandbox");
            }

            Mistakes();

            var isNative = !RuntimeFeature.IsDynamicCodeSupported;
            Ends("alone", "nobody handles it", mayStay: !isNative);
            Ends("refused", "the app doesn't handle it", "told now", !isNative);
            Ends("broken", "the app's handler throws", "told now", !isNative);
            Ends("inside", "a row throws inside an event and the app doesn't handle it", "told row 10", !isNative);
            Ends("async", "an async event throws, which the app doesn't hear of");
        }

        private void Pushes()
        {
            LoomPresenter beside = null;
            Ui(() =>
            {
                _caught.Clear();
                OpenFaults();
                beside = new LoomPresenter(_window.Presenter.Window);
                beside.Element.Width = beside.Element.Height = 300;
                beside.Theme(false, Look.Colors(false), Look.Fonts);
                Grid.SetColumn(beside.Element, 2);
                _window.Root.Children.Add(beside.Element);
            });
            Thread.Sleep(300);
            var asked = Ui(() => _valued);
            Ui(() => beside.Open(new FaultsLoom(new FaultsViewModel())));
            Thread.Sleep(300);
            Right("a second page that looks like the first asks its functions once", Ui(() => _valued) == asked + 1, $"{Ui(() => _valued) - asked} times");
            Ui(() => beside.Theme(true, Look.Colors(true), Look.Fonts));
            Thread.Sleep(300);
            Right("another theme asks the functions of its page only", Ui(() => _valued) == asked + 2, $"{Ui(() => _valued) - asked - 1} times");
            Ui(() => ((FaultsLoom)beside.View).Follow(2));
            Thread.Sleep(300);

            string Shows() => Ui(() =>
            {
                FrameworkElementAutomationPeer.CreatePeerForElement(beside.Element).GetChildren();
                return string.Join(" | ", Says(beside.Handle));
            });

            Ui(() => { _faults.Measuring = () => _live(70); _faulty.Place("other"); });
            Right("a source's value for another page arrives from inside a measure", Comes(() => Shows().Contains("live 70")) && Ui(() => _faults.Measuring == null), Shows());

            Ui(() => { _also = () => { _live(71); _live(72); }; _faults.Faults.Add("value 9"); _faulty.Ask(9); });
            Right("and two from inside a call arrive in order", Comes(() => Shows().Contains("live 72")) && Ui(() => _also == null), Shows());

            Ui(() => { beside.Close(); _window.Root.Children.Remove(beside.Element); _window.Presenter.Close(); });
        }

        private void Rethemes()
        {
            void Theme(uint mark, int more) => _window.Presenter.Theme(false,
                [.. Look.Colors(false), ("mark", mark), .. Enumerable.Range(0, more).Select(i => (LoomThemeColor)($"a color with a long name {i}", 0xff000000u))], Look.Fonts);

            var seen = "";
            bool Shows(uint mark) => Comes(() =>
            {
                var middle = Ui(() => _window.Presenter.Element.TransformToVisual(_window.Root).TransformPoint(new(_window.Presenter.Element.ActualWidth / 2, 0)).X) - _left;
                var colors = Pixels(middle, 0, middle, 800).Distinct().ToList();
                seen = string.Join(", ", colors.Take(8).Select(x => x.Name));
                return colors.Any(x => (uint)x.ToArgb() == mark);
            });

            var animated = Ui(() => new Windows.UI.ViewManagement.UISettings().AnimationsEnabled);
            Ui(() => { OpenFaults(); _window.Open(new TestView(LoomPage.Compile("Pages/themed.loom"), _window.Contents)); Theme(0xffff0000, 0); });
            Right("a page shows its theme", Shows(0xffff0000), seen);
            Shot("theme");

            foreach (var (what, mark, more) in new[] { ("longer", 0xff0000ffu, 500), ("shorter", 0xff00ff00u, 0), ("different", 0xffff00ffu, 0), ("restored", 0xffff00ffu, 0) })
            {
                animated = !animated;
                Animations(animated);
                Ui(() => { _faults.Changing = () => Theme(mark, more); Theme(0xffffff00, 0); });
                Thread.Sleep(300);
                Right($"a {what} theme that the app gives while the page takes another stays", Shows(mark) && Ui(() => _faults.Changing == null), $"{seen}, {(Ui(() => _faults.Changing == null) ? "given" : "never given")}");
            }

            Animations(!animated);
            Ui(() => { _window.Presenter.Close(); _caught.Clear(); });
        }

        private void Mistakes()
        {
            var told = new List<string>();
            const string Whole = "first 1 | second 1 | third 1 | fourth 1";
            Action also = null;
            TestView page = null;
            LoomView.PageFault += (sender, args) =>
            {
                told.Add($"{(sender == page ? "" : "another page: ")}{args.Kind} {args.Component} {args}; {args.Details}");
                Interlocked.Exchange(ref also, null)?.Invoke();
            };

            void Hears(string what, string wanted)
            {
                Thread.Sleep(300);
                var heard = Ui(() => { var all = string.Join(" | ", told); told.Clear(); return all; });
                Right(what, heard == wanted, heard);
            }

            void Breaks(string name, Action then) => Ui(() => { also = then; page.Give(name, 7); });

            string Shows(LoomPresenter presenter) => Ui(() =>
            {
                FrameworkElementAutomationPeer.CreatePeerForElement(presenter.Element).GetChildren();
                return string.Join(" | ", Says(presenter.Handle));
            });

            void Repairs(string name)
            {
                Ui(() => page.Give(name, 0));
                Hears($"nothing is told once {name} is right", "");
                Right("and the page is there again", Shows(_window.Presenter) == Whole, Shows(_window.Presenter));
            }

            string Outside(int line, int index) => $"Index Row v6.loom:{line}: an index is outside its list; index {index}, 3 items";

            Ui(() =>
            {
                _caught.Clear();
                _refused.Clear();
                page = new TestView(LoomPage.Load("Pages/v6.page"), null);
                _window.Presenter.Open(page);
            });
            Hears("a mistake while the page opens is told", Outside(10, 3));
            Ui(() => page.Give("first", 8));
            Hears("and not again for its line", "");
            Right("a page that is stopped has nothing for a screen reader", Shows(_window.Presenter) == "", Shows(_window.Presenter));

            Repairs("first");
            Breaks("second", () => throw new InvalidOperationException("the listener"));
            Hears("a mistake later is told too", Outside(11, 7));
            Right("what the listener throws goes to UnhandledException", Ui(() => _caught.Count == 1 && _caught[0].Contains("the listener")), Ui(() => string.Join(" | ", _caught)));

            Repairs("second");
            string refused = null;
            Breaks("third", () =>
            {
                try
                {
                    _window.Presenter.Open(page);
                }
                catch (InvalidOperationException error)
                {
                    refused = error.Message;
                }
            });
            Hears("a listener that opens a page hears the mistake", Outside(12, 7));
            Right("is refused, and the page stays open", Ui(() => page.IsOpen) && refused?.Contains("TryEnqueue") == true, refused);

            Repairs("third");
            var isOpen = true;
            Breaks("fourth", () => { _window.Presenter.Close(); isOpen = page.IsOpen; });
            Hears("a listener that closes the presenter hears the mistake", Outside(13, 7));
            Right("and the page is closed at once", !isOpen && Ui(() => page.Presenter == null), "it's open");
            Ui(() => _window.Presenter.Open(page));
            Hears("and opens again afterwards", Outside(10, 3));

            LoomPresenter free = null;
            StackPanel stack = null;
            Ui(() =>
            {
                _window.Presenter.Close();
                free = new LoomPresenter(_window.Presenter.Window);
                free.Theme(false, Look.Colors(false), Look.Fonts);
                stack = new StackPanel { Children = { free.Element } };
                Grid.SetColumn(stack, 2);
                _window.Root.Children.Add(stack);
                page = new TestView(LoomPage.Load("Pages/v6.page"), null);
                free.Open(page);
                page.Give("first", 0);
            });

            string Height() => $"{Ui(() => free.Element.ActualHeight)} high, {Ui(() => Drawn(free))} drawn, {Shows(free)}";
            bool IsWhole() => Shows(free) == Whole && Ui(() => free.Element.ActualHeight > 0 && Fits(free));

            Right("a page of free height has the height of its items", Comes(IsWhole), Height());
            var whole = Ui(() => free.Element.ActualHeight);
            Ui(() => page.Give("second", 7));
            Right("none once a mistake stops it", Comes(() => Shows(free) == "" && Ui(() => free.Element.ActualHeight == 0 && Fits(free))), Height());
            Ui(() => page.Give("second", 0));
            Right("and the same as before once the value is right", Comes(() => IsWhole() && Ui(() => free.Element.ActualHeight == whole)), Height());
            Ui(() => { free.Close(); _window.Root.Children.Remove(stack); told.Clear(); _caught.Clear(); });
        }

        public void Fault(string how)
        {
            Ui(() =>
            {
                if (how != "alone")
                {
                    LoomView.UnhandledException += (sender, args) =>
                    {
                        Log("told " + args.Exception.Message);
                        args.Handled = how is "broken" or "async";
                        if (how == "broken")
                        {
                            throw new InvalidOperationException("the handler");
                        }
                    };
                }

                OpenFaults("now", "row 10", "later");
                if (how == "inside")
                {
                    _faults.Hitting = () => { _faults.Rows.Add(new FaultRow(_faults, 10)); _window.Presenter.Element.UpdateLayout(); };
                }
            });
            Thread.Sleep(500);
            Log("page open");
            Ui(() =>
            {
                if (how == "async")
                {
                    _faulty.Hold();
                }
                else
                {
                    _faulty.Strike(how == "inside" ? "rows" : "now");
                }
            });
            Thread.Sleep(3000);
            Log("still here");
        }

        private void Ends(string how, string what, string told = null, bool mayStay = false)
        {
            using var run = Process.Start(new ProcessStartInfo(Environment.ProcessPath) { ArgumentList = { "--fault", how }, WorkingDirectory = AppContext.BaseDirectory });
            var ended = run.WaitForExit(60000);
            if (!ended)
            {
                run.Kill();
            }

            var lines = File.ReadAllLines(Path.Combine(AppContext.BaseDirectory, "check-fault.txt")).Select(x => x[8..]).ToList();
            const int StackOverflow = unchecked((int)0xc00000fd);
            var stays = lines.Contains("still here");
            var isRight = stays ? mayStay : ended && run.ExitCode is not (0 or -1 or StackOverflow);
            Right($"the app {(stays ? "is still there after 3 s" : "ends")} when {what}", isRight && lines.Contains("page open") && lines.Where(x => x.StartsWith("told")).SequenceEqual(told == null ? [] : [told]),
                $"{(ended ? run.ExitCode.ToString("x8") : "it stays")}: {string.Join(" | ", lines)}");
        }

        private void OpenFaults(params string[] faults)
        {
            var libraries = new LoomLibraries();
            var model = _faults = new FaultsViewModel();
            model.Faults.UnionWith(faults);
            LoomView.Localize = (key, count) =>
            {
                if (key == "changing")
                {
                    var changing = model.Changing;
                    model.Changing = null;
                    changing?.Invoke();
                }

                model.Try("text");
                return Strings.Get(key, count);
            };
            LoomView.Glyph = name => { model.Try($"glyph {name}"); return new LoomGlyph("\uE001", null, 24); };
            LoomView.Formatter = new FaultyFormatter(model);
            libraries.Implement("faults.value", arguments =>
            {
                _valued++;
                model.Try($"value {arguments[0].ToInt64()}");
                return arguments[0];
            });
            libraries.ImplementAction("faults.run", (arguments, call) => model.Try(arguments[0].ToText()));
            libraries.ImplementAsync("faults.wait", (arguments, call) => call.OnCancel(() => { _cancelled++; model.Try("cancel"); }));
            libraries.ImplementAsync("faults.fetch", (arguments, call) =>
            {
                var text = arguments[0].ToText();
                call.Answer(async token => { await Task.Yield(); model.Try(text); return text; }, x => x);
            });
            libraries.ImplementSource("faults.live", (arguments, call, push) =>
            {
                var of = arguments[0].ToInt64();
                _live = push;
                if (of != 1)
                {
                    push(of);
                }

                model.Try($"live {of}");
                push(of);
                return () => { _ended++; model.Try($"end {of}"); };
            });

            _faulty = new FaultsLoom(model);
            _window.Use(libraries);
            _window.Presenter.Open(_faulty);
        }

        private void Page(string what, string[] shows, string[] lacks, params string[] caught)
        {
            Thread.Sleep(300);
            var kept = $"{_clock.ElapsedMilliseconds}";
            Ui(() => _faults.Keep(kept));
            Ui(() => FrameworkElementAutomationPeer.CreatePeerForElement(_window.Presenter.Element).GetChildren());
            var says = new List<string>();
            Comes(() => (says = Ui(() => Says(_window.Presenter.Handle))).Contains($"kept {kept}"));
            Right(what, says.Contains($"kept {kept}") && shows.All(says.Contains) && !lacks.Any(says.Contains), string.Join(" | ", says));

            var heard = Ui(() => { var all = _caught.Where((x, i) => x != "measure" || _caught.IndexOf(x) == i).Order().ToList(); _caught.Clear(); return all; });
            Right("  the app hears of each fault once", heard.SequenceEqual(caught.Order()), $"{string.Join(", ", heard)}, not {string.Join(", ", caught)}");
            Refusals();
        }

        private void Stopped(string what, params string[] caught)
        {
            Thread.Sleep(300);
            string Shows() => Ui(() =>
            {
                FrameworkElementAutomationPeer.CreatePeerForElement(_window.Presenter.Element).GetChildren();
                return string.Join(" | ", Says(_window.Presenter.Handle));
            });
            Right(what, Comes(() => Shows() == "") && Ui(() => _faulty.IsOpen), Shows());
            var heard = Ui(() => { var all = string.Join(", ", _caught); _caught.Clear(); return all; });
            Right("  the app hears of each fault once", heard == string.Join(", ", caught), heard);
            Refusals();
            Told("  and what it stopped", [.. caught.Select(x => $"Boundary Faults.loomp {x}")]);
        }

        private unsafe Dictionary<string, ulong> RowItems()
        {
            var found = new Dictionary<string, ulong>();
            NativeSpoken* spoken;
            ulong focused;
            uint part;
            var count = (int)loom_presenter_spoken(_window.Presenter.Handle, &spoken, &focused, &part);
            for (int i = 0; i < count; i++)
            {
                if (spoken[i].Label.ToString() is var label && label.StartsWith("row "))
                {
                    found[label] = spoken[i].Item;
                }
            }

            return found;
        }

        private void Refusals() => Ui(() => { _told = string.Join(" | ", _refused); _refused.Clear(); });

        private void Told(string what, params string[] wanted) => Right(what, _told == string.Join(" | ", wanted), _told);

        private sealed class FaultyFormatter(FaultsViewModel model) : LoomFormatter
        {
            public override string Number(decimal value, int? digits)
            {
                model.Try("number");
                return base.Number(value, digits);
            }
        }
    }
}
