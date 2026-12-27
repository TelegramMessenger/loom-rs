using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Loom.Uia;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Loom
{
    internal sealed partial class Check
    {
        private const string Asking = "Pages/entering.loom", Still = "Pages/still.loom", Returned = "Pages/returned.loom", Typed = "Pages/typing.loom", Below = "Pages/below.loom";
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
            Ui(() => _window.Arrive(new TestView(LoomPage.Compile(Asking, Prelude), _window.Contents), null, null, 0));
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
                var view = new TestView(LoomPage.Compile(Asking, Prelude), _window.Contents);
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
            foreach (var (at, held, row) in new[] { (0.0, false, 1), (410, false, 12), (400, false, 11), (410, true, 13) })
            {
                Arrive(Returned, true, scrolled: at, held: held);
                Thread.Sleep(600);
                var now = Ui(() => _window.Presenter.ScrollPosition);
                Right($"it stays at {at}", Math.Abs(now - at) < 0.5, $"{now}");
                Expect($"Return presses the first row in view{(held ? " that nothing covers" : string.Empty)}", () => _input.Key(13), $"row {row}");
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
            Arrive(Asking, false, asks: "second");
            if (Ui(() => given.Count == 0 || given.Any(x => x.Device == FocusInputDeviceKind.Keyboard)))
            {
                Log($"skipped: XAML takes the last input for a key ({Ui(() => string.Join(", ", given))})");
                return;
            }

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

        private const string Prelude = "Pages/unigram.prelude.loom";

        private static bool IsInSandbox => Environment.UserName == "WDAGUtilityAccount";

        private MenuFlyout _menu;
        private TestView _arrived;
        private Window _other;

        private void Arrive(string page, bool byKey, string asks = null, Action then = null, FocusState state = FocusState.Programmatic, double scrolled = 0, bool held = false, bool hides = false)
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
                    var view = new TestView(LoomPage.Compile(page, Prelude), _window.Contents);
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
