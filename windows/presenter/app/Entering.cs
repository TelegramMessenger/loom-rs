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
        private const string Asking = "Pages/entering.loom", Still = "Pages/still.loom";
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
            Right("nothing in it has a ring", !Ringed(FirstTop) && !Ringed(SecondTop), "something has");
            _input.Key(9);
            Right("Tab puts a ring on the first item", Ringed(FirstTop), "it doesn't");
            Shot("entered");
            Expect("Return presses it", () => _input.Key(13), "first");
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
            Expect("a Tab before the first picture goes to the first item too", () => _input.Key(13), "first");

            Arrive(Asking, true, asks: "second");
            Right("what the page asks for has a ring", Ringed(SecondTop), "it doesn't");
            Expect("Return presses it", () => _input.Key(13), "second");

            Arrive(Asking, true, asks: "search");
            Expect("a search that the page asks for takes what is typed", () => _input.Type("x"), "query x");

            Arrive(Asking, true, then: () => { _input.Send(9); _input.Send(9); _input.Send(9); });
            Expect("three Tabs before it go to the third", () => _input.Type("y"), "query y");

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

        private void UnderMenu(string what, string said)
        {
            Arrive(Still, true);
            Ui(() =>
            {
                _menu = new MenuFlyout { Items = { new MenuFlyoutItem { Text = "Nothing" } } };
                _menu.ShowAt(_window.Before);
            });
            Thread.Sleep(500);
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
                foreach (var (page, asks, name) in new[] { (Asking, null, "Privacy"), (Asking, "second", "second"), (Still, null, "About") })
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

        private void Arrive(string page, bool byKey, string asks = null, Action then = null, FocusState state = FocusState.Programmatic)
        {
            var row = Ui(() =>
            {
                if (_window.Presenter != null)
                {
                    _window.Hide();
                }

                var button = new Button { Content = "Open", Width = 200, Height = 40, VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left };
                var from = new Grid();
                from.Children.Add(button);
                button.Click += (_, _) =>
                {
                    var view = new TestView(LoomPage.Compile(page, Prelude), _window.Contents);
                    _arrived = view;
                    _window.Arrive(view, from, then, state: state);
                    if (asks != null)
                    {
                        view.Tell("ask", asks);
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
