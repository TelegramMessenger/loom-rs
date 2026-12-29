using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Loom.Uia;
using Loom.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    internal sealed partial class Check
    {
        private const string Asking = "Pages/entering.loom", Still = "Pages/still.loom", Returned = "Pages/returned.loom", Typed = "Pages/typing.loom", Below = "Pages/below.loom", Passed = "Pages/passed.loom", OnlyMarked = "Pages/marked.loom", Own = "Pages/own.loom", Sending = "Pages/sending.loom";
        private const double FirstTop = 60, SecondTop = 104;

        public void Entering()
        {
            Ui(_window.Hide);

            Clicked();

            Log("a page that a pointer gives the focus");
            Arrive(Asking, false, asks: "second", state: FocusState.Pointer);
            Right("what the page asks for shows no ring", !Ringed(SecondTop), "it does");
            Expect("Return presses it", () => _input.Key(13), "second");

            Log("a page opened by Return");
            Arrive(Asking, true);
            Right("the page has the keyboard", InPage(), Focused()?.ToString());
            Right("its first item has a ring", Ringed(FirstTop) && !Ringed(SecondTop), "it hasn't");
            Shot("entered");
            Expect("Return presses it", () => _input.Key(13), "first");
            _input.Key(9);
            Right("Tab puts the ring on the second", !Ringed(FirstTop) && Ringed(SecondTop), "it doesn't");
            Expect("Return presses that", () => _input.Key(13), "second");
            _input.Key(0x10, 9);
            Right("Shift Tab goes back to the first", Ringed(FirstTop), "it doesn't");
            _input.Key(0x10, 9);
            Right("Shift Tab goes out before the page", Focused() is ToggleSwitch, Focused()?.ToString());

            Arrive(Asking, true);
            _input.Key(0x10, 9);
            Right("Shift Tab alone does too", Focused() is ToggleSwitch, Focused()?.ToString());

            Arrive(Asking, true);
            Click(300, 30);
            _input.Key(0x10, 9);
            Right("after a click on nothing it goes back from there", Focused() is ToggleSwitch, Focused()?.ToString());

            Arrive(Asking, true, then: () => _input.Send(9));
            Expect("a Tab before the first picture goes on to the second item", () => _input.Key(13), "second");

            Arrive(Asking, true, asks: "second");
            Right("what the page asks for has a ring", Ringed(SecondTop), "it doesn't");
            Expect("Return presses it", () => _input.Key(13), "second");

            Arrive(Asking, true, asks: "search");
            Expect("a search that the page asks for takes what is typed", () => _input.Type("x"), "query x");

            Arrive(Asking, true, then: () => { _input.Send(9); _input.Send(9); });
            Expect("two Tabs before it go to the third", () => _input.Type("y"), "query y");

            Log("a page opened by a click");
            Arrive(Asking, false);
            Right("the page has the keyboard", InPage(), Focused()?.ToString());
            Expect("Return presses its first item", () => _input.Key(13), "first");

            Log("a page beside the one that is hidden for it");
            Arrive(Asking, true, hides: true);
            Right("its first item has a ring after Return", InPage() && Ringed(FirstTop), Focused()?.ToString());
            Expect("Return presses it", () => _input.Key(13), "first");
            Arrive(Asking, false, hides: true);
            Right("nothing has a ring after a click", InPage() && !Ringed(FirstTop), Focused()?.ToString());
            Expect("Return presses its first item", () => _input.Key(13), "first");

            Log("a page whose first item is a field");
            foreach (var byKey in new[] { true, false })
            {
                Arrive(Typed, byKey);
                Expect($"the field takes what is typed, opened by {(byKey ? "Return" : "a click")}", () => _input.Type("x"), "query x");
            }

            Sends();
            Comes();

            Log("a page whose first item is below what is in view");
            foreach (var byKey in new[] { true, false })
            {
                Arrive(Below, byKey);
                Thread.Sleep(600);
                var at = Ui(() => _window.Presenter.ScrollPosition);
                Right($"it doesn't scroll, opened by {(byKey ? "Return" : "a click")}", at == 0, $"{at}");
                Expect("Return presses that item", () => _input.Key(13), "first");

                Arrive(Below, byKey, then: () => _input.Send(34));
                Thread.Sleep(900);
                at = Ui(() => _window.Presenter.ScrollPosition);
                Right("Page Down right after it scrolls", at > 100, $"{at}");

                Arrive(Below, byKey, asks: "on");
                Thread.Sleep(900);
                at = Ui(() => _window.Presenter.ScrollPosition);
                Right("a scroll of its own goes on", Math.Abs(at - 600) < 1, $"{at}");
                Expect("Return still presses that item", () => _input.Key(13), "first");

                Arrive(Below, byKey, asks: "end");
                Thread.Sleep(900);
                at = Ui(() => _window.Presenter.ScrollPosition);
                Right("one that jumps past everything in view goes on", Math.Abs(at - 2036) < 1, $"{at}");
                _input.Key(9);
                Expect("Tab takes the first item then", () => _input.Key(13), "first");
            }

            Log("a page with nothing to focus");
            Arrive(Still, true);
            Right("it has the keyboard", InPage(), Focused()?.ToString());
            _input.Key(9);
            Right("Tab leaves it", Focused() == _window.After, Focused()?.ToString());
            _input.Key(0x10, 9);
            Right("Shift Tab passes it by", Focused() is ToggleSwitch, Focused()?.ToString());

            PassedBy();
            foreach (var kind in new[] { "field", "two fields", "own" })
            {
                PassedBy(kind);
            }

            PassedAround();
            PassedAlone();
            PassedBefore();
            AroundTheEdge();
            MovedOn();
            UnderTooltip();

            UnderMenu("a menu", null);
            UnderMenu("a menu over a page that changes", "Changed");

            Log("a page closed before its first picture");
            Arrive(Asking, true, then: () => _window.Presenter.Close());
            Right("it is no tab stop", Ui(() => FocusManager.FindFirstFocusableElement(_window.Presenter.Element)) == null, "it is one");
            _input.Key(9);
            Right("Tab goes on after it", Focused() == _window.After, Focused()?.ToString());
            _input.Key(0x10, 9);
            Right("Shift Tab passes it by", Focused() is ToggleSwitch, Focused()?.ToString());

            Log("a page opened behind another");
            Arrive(Asking, true, asks: "second");
            var front = Ui(() => _window.Presenter);
            Ui(() => _window.Arrive(new TestView(LoomPage.Compile(Asking), _window.Contents), null, null, 0));
            Thread.Sleep(400);
            Right("the focus stays in front", Ui(() => IsWithin(Focus(), front.Element)), Focused()?.ToString());
            Expect("Return presses what had it", () => _input.Key(13), "second");
            Ui(() => { _window.Hide(); _window.Hide(front); });

            Log("a page opened in place of another");
            Arrive(Asking, true, asks: "second");
            Ui(() => _window.Open(Asking));
            Thread.Sleep(400);
            _input.Key(9);
            Expect("Tab goes to its first item", () => _input.Key(13), "first");

            Arrive(Asking, true);
            Ui(() =>
            {
                var view = new TestView(LoomPage.Compile(Asking), _window.Contents);
                _window.Open(view);
                view.Tell("ask", "second");
            });
            Thread.Sleep(400);
            Right("what it asks for has a ring", Ringed(SecondTop), "it doesn't");
            Expect("Return presses it", () => _input.Key(13), "second");

            Listening();
            ShowKeyboardCues(true);
        }

        private void Comes()
        {
            Log("a page that comes back scrolled");
            foreach (var (at, held, passed, row) in new[] { (0.0, false, 0, 1), (410, false, 0, 12), (400, false, 0, 11), (410, true, 0, 13), (0, false, 1, 2), (410, false, 12, 13) })
            {
                Arrive(Returned, true, scrolled: at, held: held, passed: passed);
                Thread.Sleep(600);
                var now = Ui(() => _window.Presenter.ScrollPosition);
                Right($"it stays at {at}", Math.Abs(now - at) < 0.5, $"{now}");
                Expect($"Return presses the first row in view{(held ? " that nothing covers" : passed > 0 ? " that Tab doesn't pass" : string.Empty)}", () => _input.Key(13), $"row {row}");
            }

            Log("a menu over a page with an item in focus");
            Arrive(Asking, true, asks: "second");
            OpenMenu();
            Ui(() => _menu.Hide());
            Thread.Sleep(500);
            Expect("Return presses the same item after it", () => _input.Key(13), "second");
        }

        private void OpenMenu()
        {
            Ui(() =>
            {
                _menu = new MenuFlyout { Items = { new MenuFlyoutItem { Text = "Nothing" } } };
                _menu.ShowAt(_window.Before);
            });
            Thread.Sleep(500);
        }

        private void Sends()
        {
            Log("a page that hears Return in its fields");
            Arrive(Sending, true);
            Expect("the first field takes what is typed", () => _input.Type("a"), "note a");
            Once("Return in a field of several lines without an action goes to the page, as one that sends", () => _input.Key(13), "key return note true");
            Once("held, it sends once, and the page doesn't get the rest", () => _input.Repeat(13, 3), "key return note true");
            Once("Shift Return adds a line, and the page doesn't get it", () => _input.Key(0x10, 13), "note a\n");
            Once("nor Alt Return", () => _input.Key(0x12, 13), "note a\n\n");
            Once("an arrow doesn't send", () => _input.Key(0x26), "key up note false");
            Once("nor does Tab", () => _input.Key(9), "key tab note false");
            _input.Type("b");
            Once("Return in one with an action is the field's", () => _input.Key(13), "sent b");
            _input.Key(9);
            Once("Return in a field of one line goes to the page", () => _input.Key(13), "key return name true");
            Once("Shift Return too", () => _input.Key(0x10, 13), "key return name true");
            Expect("held, it says that it sends", () => _input.Repeat(13, 2), "key return name true");
            Right("but only the first time", Heard().SequenceEqual(["key return name true", "key return name false", "key return name false"]), string.Join(", ", Heard()));
            Once("Escape doesn't send", () => _input.Key(27), "key escape name false");
        }

        private void PassedBy()
        {
            Log("a page whose views Tab passes");
            Arrive(Passed, true);
            Right("it has the keyboard", InPage(), Focused()?.ToString());
            _input.Key(9);
            Right("Tab leaves it", Focused() == _window.After, Focused()?.ToString());
            _input.Key(0x10, 9);
            Right("Shift Tab passes it by", Focused() is ToggleSwitch, Focused()?.ToString());
            _input.Key(9);
            Right("Tab passes it by", Focused() == _window.After, Focused()?.ToString());

            Expect("a click on one of them", () => Click(60, SecondTop + 18), "second");
            Right("gives it the keyboard", InPage(), Focused()?.ToString());
            Expect("Return presses it", () => _input.Key(13), "second");
            _input.Key(9);
            Right("Tab leaves it again", Focused() == _window.After, Focused()?.ToString());
            _input.Key(0x10, 9);
            Right("and Shift Tab passes it by again", Focused() is ToggleSwitch, Focused()?.ToString());

            Ui(() => _arrived.Tell("tabbed", "yes"));
            Thread.Sleep(200);
            _input.Key(9);
            Expect("Tab goes to the first once it may", () => _input.Key(13), "first");
            Ui(() => _arrived.Tell("tabbed", "no"));
            Thread.Sleep(200);
            Expect("which keeps the keyboard when it may not any more", () => _input.Key(13), "first");
            _input.Key(0x10, 9);
            Right("until Tab leaves it", Focused() is ToggleSwitch, Focused()?.ToString());
            _input.Key(9);
            Right("and then passes it by", Focused() == _window.After, Focused()?.ToString());
        }

        private void PassedBy(string kind)
        {
            Log($"a page with only {(kind == "own" ? "a button of the app's" : kind == "field" ? "a field" : kind)} that Tab passes");
            Arrive(kind == "own" ? Own : OnlyMarked, true);
            if (kind != "own")
            {
                Ui(() => _arrived.Tell("show", kind));
                Thread.Sleep(200);
            }

            _input.Key(9);
            Right("Tab leaves it", Focused() == _window.After, Focused()?.ToString());
            _input.Key(0x10, 9);
            Right("Shift Tab passes it by", Focused() is ToggleSwitch, Focused()?.ToString());
            _input.Key(9);
            Right("Tab passes it by", Focused() == _window.After, Focused()?.ToString());

            Click(60, FirstTop + 18);
            Right("a click gives it the keyboard", InGuest(kind), Focused()?.ToString());
            if (kind != "own")
            {
                Expect("which takes what is typed", () => _input.Type("x"), "name x");
            }

            _input.Key(9);
            Right("Tab leaves it again", Focused() == _window.After, Focused()?.ToString());
            _input.Key(0x10, 9);
            Right("and Shift Tab passes it by again", Focused() is ToggleSwitch, Focused()?.ToString());
            Ui(() => _arrived.Tell("ask", kind == "own" ? "own" : "name"));
            Thread.Sleep(300);
            Right("the page can give it the keyboard", InGuest(kind), Focused()?.ToString());
        }

        private void PassedAround()
        {
            Log("two pages that Tab passes, and nothing else to go to");
            Arrive(OnlyMarked, true);
            var second = Second(3);

            foreach (var (name, keys) in new[] { ("Tab", new[] { 9 }), ("Shift Tab", [0x10, 9]) })
            {
                Ui(() => Others(false));
                Click(60, FirstTop + 18);
                Right("a click gives a field the keyboard", InGuest("field"), Focused()?.ToString());
                var moves = Moves(() => _input.Key(keys));
                Right($"{name} comes to an end", moves < 20, $"{moves} moves");
                Right($"{name} ends on a page, not in its field", Focused() is UserControl, Focused()?.ToString());
                Ui(() => Others(true));
                _input.Key(keys);
                Right($"{name} goes on when there is something again", Focused() is Button or ToggleSwitch, Focused()?.ToString());
            }

            Without(second);
        }

        private void PassedBefore()
        {
            foreach (var beside in new[] { false, true })
            {
                Log($"a page with items, {(beside ? "before one that Tab passes" : "alone")}");
                Arrive(Asking, true);
                var second = beside ? Second(2) : null;
                Ui(() => _window.After.Focus(FocusState.Programmatic));
                Thread.Sleep(100);
                Moves(() => _input.Key(0x10, 9));
                Expect("Shift Tab goes to the last item", () => _input.Type("q"), "query q");
                Moves(() => _input.Key(9));
                Right("Tab goes out after it", Focused() == _window.After, Focused()?.ToString());
                if (beside)
                {
                    Without(second);
                }
            }
        }

        private void AroundTheEdge()
        {
            foreach (var (page, kind, said) in new[] { (Asking, null, "first"), (OnlyMarked, "an item and a field", "pressed"), (Own, "an item and a button", "pressed") })
            {
                Log($"Tab around the window's edge to a page with {kind ?? "items and a field"}");
                Arrive(page, true);
                Ui(() =>
                {
                    if (kind != null)
                    {
                        _arrived.Tell("show", kind);
                    }

                    _window.After.Focus(FocusState.Programmatic);
                    _window.Before.IsEnabled = _dark.IsEnabled = false;
                });
                Thread.Sleep(200);
                var moves = Moves(() => _input.Key(9));
                Right("it ends on the page, not in its field", InPage(), $"{Focused()}, {moves} moves");
                Expect("on the first item", () => _input.Key(13), said);
                Ui(() => Others(true));
            }

            Log("two Tabs at once on a page that Tab passes, and nothing else to go to");
            Arrive(OnlyMarked, true);
            Ui(() =>
            {
                _window.After.Focus(FocusState.Programmatic);
                _window.Before.IsEnabled = _dark.IsEnabled = false;
            });
            Thread.Sleep(200);
            Moves(() => Ui(() =>
            {
                _window.After.PreviewKeyDown += Goes;
                _input.Send(9);
                _input.Send(9);
            }));
            Right("they end on the page, not in its field", InPage(), Focused()?.ToString());
            Ui(() =>
            {
                _window.After.PreviewKeyDown -= Goes;
                _window.After.IsTabStop = true;
                Others(true);
            });
        }

        private void MovedOn()
        {
            foreach (var edge in new[] { false, true })
            {
                Log($"the app moves the focus while Tab passes a page{(edge ? " around the window's edge" : "")}");
                Arrive(OnlyMarked, true);
                Ui(() =>
                {
                    _window.After.IsEnabled = !edge;
                    (edge ? _window.Before : (Control)_dark).Focus(FocusState.Programmatic);
                });
                Thread.Sleep(200);
                Ui(() => _window.Root.GettingFocus += Takes);
                _input.Key(edge ? [0x10, 9] : [9]);
                Thread.Sleep(300);
                Ui(() => _window.Root.GettingFocus -= Takes);
                Right("it stays where the app put it", Focused() == _window.Before, Focused()?.ToString());
                Ui(() => Others(true));
            }

            void Takes(UIElement sender, GettingFocusEventArgs e)
            {
                if (IsWithin(e.NewFocusedElement, _window.Presenter.Element))
                {
                    _window.Root.GettingFocus -= Takes;
                    _window.DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.High, () => _window.Before.Focus(FocusState.Programmatic));
                }
            }
        }

        private void UnderTooltip()
        {
            Log("a tooltip while Tab passes a page");
            Arrive(OnlyMarked, true);
            var tip = Ui(() =>
            {
                var tip = new ToolTip { Content = "A tooltip" };
                ToolTipService.SetToolTip(_window.After, tip);
                tip.IsOpen = true;
                return tip;
            });
            Thread.Sleep(400);
            _input.Key(9);
            Right("Tab leaves it", Focused() == _window.After, Focused()?.ToString());
            Right("the tooltip is still open", Ui(() => tip.IsOpen && VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).Count == 1), "it isn't");
            _input.Key(0x10, 9);
            Right("Shift Tab passes it", Focused() is ToggleSwitch, Focused()?.ToString());
            _input.Key(9);
            Right("Tab passes it too", Focused() == _window.After, Focused()?.ToString());
            Ui(() =>
            {
                tip.IsOpen = false;
                ToolTipService.SetToolTip(_window.After, null);
            });
        }

        private LoomPresenter Second(int at)
        {
            var second = Ui(() =>
            {
                var presenter = new LoomPresenter(_window.Loom);
                presenter.Theme(false, Look.Colors(false), Look.Fonts);
                presenter.Element.Margin = new Thickness(0, 300, 0, 0);
                Grid.SetColumn(presenter.Element, 1);
                presenter.Open(new TestView(LoomPage.Compile(OnlyMarked), _window.Contents));
                _window.Root.Children.Insert(at, presenter.Element);
                return presenter;
            });
            Thread.Sleep(400);
            return second;
        }

        private void Without(LoomPresenter second) => Ui(() =>
        {
            _window.Root.Children.Remove(second.Element);
            second.Dispose();
        });

        private void PassedAlone()
        {
            Log("a page that Tab passes, and nothing else to go to");
            Arrive(OnlyMarked, true);
            foreach (var (name, keys) in new[] { ("Tab", new[] { 9 }), ("Shift Tab", [0x10, 9]) })
            {
                Ui(() =>
                {
                    _window.After.Focus(FocusState.Programmatic);
                    _window.After.PreviewKeyDown += Goes;
                });
                var moves = Moves(() => _input.Key(keys));
                Right($"{name} comes to an end", moves < 20, $"{moves} moves");
                Right($"{name} ends on the page, not in its field", InPage(), Focused()?.ToString());
                Ui(() =>
                {
                    _window.After.PreviewKeyDown -= Goes;
                    _window.After.IsTabStop = true;
                    Others(true);
                });
            }
        }

        private void Goes(object sender, KeyRoutedEventArgs e)
        {
            if (e.Key == Windows.System.VirtualKey.Tab)
            {
                _window.Before.IsEnabled = _dark.IsEnabled = false;
                _window.After.IsTabStop = false;
            }
        }

        private ToggleSwitch _dark => ((StackPanel)_window.Root.Children[0]).Children.OfType<ToggleSwitch>().Single();

        private void Others(bool enabled) => _window.Before.IsEnabled = _dark.IsEnabled = _window.After.IsEnabled = enabled;

        private int Moves(Action act)
        {
            var moves = 0;
            void Count(object sender, GettingFocusEventArgs e)
            {
                if (++moves == 200)
                {
                    _window.After.IsEnabled = _window.After.IsTabStop = true;
                }
            }

            Ui(() => FocusManager.GettingFocus += Count);
            act();
            Thread.Sleep(600);
            Ui(() => FocusManager.GettingFocus -= Count);
            return moves;
        }

        private bool InGuest(string kind) => Ui(() => (kind != "own" ? Focus() is TextBox : Focus() is Button) && IsWithin(Focus(), _window.Presenter.Element));

        private void UnderMenu(string what, string said)
        {
            Arrive(Still, true);
            OpenMenu();
            Right($"{what} takes the keyboard", !InPage(), Focused()?.ToString());
            if (said != null)
            {
                Ui(() => _arrived.Tell("say", said));
                Thread.Sleep(200);
            }

            Ui(() => _menu.Hide());
            Thread.Sleep(500);
            Right($"{what} gives it back", InPage(), Focused()?.ToString());
            _input.Key(9);
            _input.Key(0x10, 9);
            Right($"{what} is gone: the page is passed by once Tab has left it", !InPage(), Focused()?.ToString());
        }

        public static void StartAsAfterAClick() => ShowKeyboardCues(false);

        private static void ShowKeyboardCues(bool shows)
        {
            if (IsInSandbox)
            {
                SystemParametersInfo(0x100B, 0, shows ? 1 : 0, 0);
            }
        }

        private void Clicked()
        {
            if (!IsInSandbox)
            {
                return;
            }

            Log("a page opened by a click, before any key");
            var given = new List<(FocusInputDeviceKind Device, bool Again)>();
            Ui(() => _window.Root.GettingFocus += (_, e) => given.Add((e.InputDevice, e.OldFocusedElement == null)));
            TouchNothing();
            Arrive(Asking, false, asks: "second");
            Right("XAML takes the last input for a pointer", Ui(() => given.Count > 0 && given.All(x => x.Device != FocusInputDeviceKind.Keyboard)), Ui(() => string.Join(", ", given)));
            Right("what the page asks for shows no ring", !Ringed(SecondTop), "it does");
            Expect("a click on another", () => Click(60, FirstTop + 18), "first");

            _input.Key(0x10);
            Ui(() =>
            {
                given.Clear();
                _other = new Window { Content = new Grid() };
                _other.Activate();
            });
            Thread.Sleep(600);
            Ui(_window.Activate);
            Thread.Sleep(600);
            Right("the window gives the focus again, after a key", Ui(() => given.Contains((FocusInputDeviceKind.Keyboard, true))), Ui(() => string.Join(", ", given)));
            Right("the page has it", InPage(), Focused()?.ToString());
            Right("and what was clicked still has no ring", !Ringed(FirstTop), "it has");
            Ui(_other.Close);
            Expect("Return presses it", () => _input.Key(13), "first");
        }

        private void TouchNothing()
        {
            using var finger = new Fingers(_input, Fingers.Touch);
            finger.Down(300, 400);
            finger.Up();
            Thread.Sleep(200);
        }

        private void Listening()
        {
            _uia = Client.Make();
            _heard = new Listener { Names = [] };
            _uia.AddFocusChangedEventHandler(0, Client.Pointer<IUIAutomationFocusChangedEventHandler>(_heard));
            foreach (var reader in IsInSandbox ? new[] { false, true } : [false])
            {
                Log(reader ? "a screen reader that runs" : "a client that listens");
                SystemParametersInfo(0x47, reader ? 1u : 0, 0, 2);
                foreach (var (page, asks, name) in new[] { (Asking, null, "first"), (Asking, "second", "second"), (Still, null, "About") })
                {
                    _heard.Clear();
                    Arrive(page, true, asks);
                    Thread.Sleep(600);
                    var (now, type) = AskAgain(() =>
                    {
                        var focused = _uia.GetFocusedElement();
                        return (focused?.GetCurrentPropertyValue(Ids.Name) as string, focused?.GetCurrentPropertyValue(Ids.ClassName));
                    });
                    Right($"the focus of a page that asks for {asks ?? "nothing"} is named", now == name, $"\"{now}\", a {type}");
                    lock (_heard)
                    {
                        Right("a focus event says so", _heard.Names.LastOrDefault() == name, string.Join(", ", _heard.Names.Select(x => $"\"{x}\"")));
                        Right("and none comes from something without a name", !_heard.Names.Contains(string.Empty), string.Join(", ", _heard.Names.Select(x => $"\"{x}\"")));
                    }
                }
            }

            SystemParametersInfo(0x47, 0, 0, 2);
            _uia.RemoveAllEventHandlers();
        }

        private static bool IsInSandbox => Environment.UserName == "WDAGUtilityAccount";

        private MenuFlyout _menu;
        private TestView _arrived;
        private Window _other;

        private void Arrive(string page, bool byKey, string asks = null, Action then = null, FocusState state = FocusState.Programmatic, double scrolled = 0, bool held = false, bool hides = false, int passed = 0)
        {
            var row = Ui(() =>
            {
                if (_window.Presenter != null)
                {
                    _window.Hide();
                }

                var button = new Button { Content = "Open", Width = 200, Height = 40, VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left };
                var from = new UserControl { Content = new Grid { Children = { button } } };
                button.Click += (_, _) =>
                {
                    var view = new TestView(LoomPage.Compile(page), _window.Contents);
                    _arrived = view;
                    if (hides)
                    {
                        _window.Arrive(view, null, null, 2);
                        from.Visibility = Visibility.Collapsed;
                        _window.Presenter.Element.Loaded += (_, _) => _window.Root.Children.Remove(from);
                    }
                    else
                    {
                        _window.Arrive(view, from, then, state: state);
                    }

                    if (asks != null)
                    {
                        view.Tell("ask", asks);
                    }

                    if (held)
                    {
                        view.Tell("held", "yes");
                    }

                    if (passed > 0)
                    {
                        view.Tell("pass", $"{passed}");
                    }

                    if (scrolled > 0)
                    {
                        _window.Presenter.ScrollTo(scrolled);
                    }
                };
                _window.Put(from);
                _window.Root.UpdateLayout();
                return button;
            });

            if (byKey)
            {
                Ui(() => row.Focus(FocusState.Programmatic));
                _input.Key(13);
            }
            else
            {
                if (hides)
                {
                    Ui(() => row.Focus(FocusState.Pointer));
                }

                Click(100, 20);
            }

            Thread.Sleep(400);
        }

        private DependencyObject Focus() => FocusManager.GetFocusedElement(_window.Root.XamlRoot) as DependencyObject;

        private bool InPage() => Ui(() => Focus() is UserControl keys && IsWithin(keys, _window.Presenter.Element));

        private static bool IsWithin(DependencyObject element, DependencyObject outer) => Input.IsInside(element, outer);

        private bool Ringed(double top) => Pixels(60, top - 4, 60, top - 1).Any(Dark);
    }
}
