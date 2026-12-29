using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    internal sealed partial class Check
    {
        private const double RowsTop = 50, RowsHigh = 480, RowHigh = 44;

        private Stopwatch _touched;
        private int _asked;
        private int _clicked;

        public void Touches(string only)
        {
            if (!Fingers.Allowed)
            {
                Log("skipped: fake touches are for Windows Sandbox only");
                return;
            }

            Ui(() =>
            {
                ((Microsoft.UI.Windowing.OverlappedPresenter)_window.AppWindow.Presenter).IsAlwaysOnTop = true;
                _window.Root.AddHandler(UIElement.HoldingEvent, new HoldingEventHandler(OnHolding), true);
                _window.Root.AddHandler(UIElement.RightTappedEvent, new RightTappedEventHandler(OnRightTapped), true);
                _window.Root.ContextRequested += OnContextRequested;
                _window.Before.Click += OnClickedBeside;
                _window.Presenter.Element.AddHandler(UIElement.PointerCaptureLostEvent, new PointerEventHandler(OnLost), true);
                _window.Presenter.Element.AddHandler(UIElement.PointerCanceledEvent, new PointerEventHandler(OnLost), true);
            });
            Thread.Sleep(300);
            Shot("touch");
            Right("the list is read from the screen", OnScreen() == 0, $"at {OnScreen()}");

            foreach (var (name, type) in new[] { ("a finger", Fingers.Touch), ("a pen", Fingers.Pen) })
            {
                if (only is not ("finger" or "pen") || name.EndsWith(only))
                {
                    using var fingers = new Fingers(_input, type);
                    Swipes(name, fingers);
                    Lifting(name, fingers);
                    Menus(name, fingers);
                    Handles(name, fingers);
                    Busy(name, fingers);
                    Leaving(name, fingers);
                    Held(name, fingers);
                    if (type == Fingers.Touch)
                    {
                        Second(fingers);
                        Outlasting(fingers);
                        Resting(fingers);
                        Apart(fingers);
                    }
                    else
                    {
                        Hovering(fingers);
                    }

                    Keyboards(name, fingers, type == Fingers.Touch);
                    Flyouts(name, fingers);
                    Vanishing(name, fingers);
                    Scrolled(name, fingers, type == Fingers.Touch);
                    Dropping(name, fingers, type == Fingers.Pen);
                    if (type == Fingers.Pen)
                    {
                        Escaping(fingers);
                    }

                    Swipes($"{name} after all that", fingers);
                }
            }
        }

        private void Swipes(string name, Fingers fingers)
        {
            foreach (var mode in new[] { "move", "plain" })
            {
                Mode(mode);
                Quietly($"{name} swipes the {mode} list and nothing else happens", () =>
                {
                    fingers.Down(_left + 150, 400);
                    fingers.Move(_left + 150, 250, 120);
                    fingers.Up();
                    Thread.Sleep(1500);
                }, null);
                var at = OnScreen();
                Right("it scrolls", at > 100, $"at {at}");
                Agree();
            }
        }

        private void Lifting(string name, Fingers fingers)
        {
            Mode("move");
            Quietly($"{name} holds a row and moves it", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left + 250, RowsTop + 7 * RowHigh + 32, 400);
                fingers.Hold(100);
                Shot($"{name} moves a row");
                Right("no menu of the app's is asked for", _asked == 0, $"asked {_asked} times");
                Right("the list stays", OnScreen() == 0, $"at {OnScreen()}");
                fingers.Up();
                Thread.Sleep(600);
            }, "moved 5 7");
            Agree();

            Quietly($"{name} holds a row at the end of the list", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left + 250, RowsTop + RowsHigh - 6, 300);
                fingers.Hold(1500);
                Shot($"{name} glides");
                fingers.Up();
                Thread.Sleep(600);
            }, "moved 5 ");
            Right("the list glides", OnScreen() > 500, $"at {OnScreen()}");
            Agree();

            Mode("move");
            Quietly($"{name} moves before the hold", () =>
            {
                fingers.Down(_left + 250, 400);
                fingers.Hold(150);
                fingers.Move(_left + 250, 300, 200);
                fingers.Hold(700);
                fingers.Up();
                Thread.Sleep(800);
            }, null);
            Right("the list scrolls", OnScreen() > 60, $"at {OnScreen()}");
            Agree();
        }

        private void Menus(string name, Fingers fingers)
        {
            Mode("move");
            Quietly($"{name} holds a row that can move and lets go", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(700);
                fingers.Up();
                Thread.Sleep(500);
                Right("only the page's menu is asked for", _asked == 0, $"the app's too, {_asked} times");
            }, "menu 5");
            Mode("menu");
            Quietly($"{name} holds a row that can't move, and then moves", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                Right("its menu opens before that", Heard().SequenceEqual(["menu 5"]), string.Join(", ", Heard()));
                fingers.Move(_left + 250, RowsTop + 2 * RowHigh + 22, 400);
                fingers.Hold(100);
                Right("the list stays", OnScreen() == 0, $"at {OnScreen()}");
                fingers.Up();
                Thread.Sleep(500);
            }, "menu 5");
            Agree();
            Mode("plain");
            Quietly($"{name} holds a row with neither and lets go", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(700);
                fingers.Up();
                Thread.Sleep(500);
            }, "row 5");
            Quietly($"{name} taps the same place after that", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(60);
                fingers.Up();
                Thread.Sleep(500);
            }, "row 5");
            Quietly($"{name} holds a row with neither, and then moves", () =>
            {
                fingers.Down(_left + 250, 400);
                fingers.Hold(700);
                fingers.Move(_left + 250, 300, 300);
                fingers.Up();
                Thread.Sleep(800);
                Right("the app's menu is asked for", _asked > 0, "it isn't");
            }, null);
            Right("the list scrolls", OnScreen() > 60, $"at {OnScreen()}");
            Agree();
        }

        private void Handles(string name, Fingers fingers)
        {
            Mode("handle");
            Quietly($"{name} moves a row by its handle at once", () =>
            {
                fingers.Down(_left + 326, RowsTop + 5 * RowHigh + 22);
                fingers.Move(_left + 326, RowsTop + 7 * RowHigh + 32, 300);
                Right("the list stays", OnScreen() == 0, $"at {OnScreen()}");
                fingers.Up();
                Thread.Sleep(600);
            }, "moved 5 7");
            Agree();
        }

        private void Busy(string name, Fingers fingers)
        {
            foreach (var mode in new[] { "menu", "move" })
            {
                Mode(mode);
                for (int i = 1; i <= 4; i++)
                {
                    Quietly($"{name} taps the {mode} list while the app is busy, {i}", () =>
                    {
                        fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                        fingers.Hold(40);
                        _window.DispatcherQueue.TryEnqueue(() => Thread.Sleep(800));
                        fingers.Hold(40);
                        fingers.Up();
                        Thread.Sleep(1300);
                    }, "row 5");
                }
            }

            for (int i = 1; i <= 4; i++)
            {
                Quietly($"{name} holds a row while the app is busy, and moves it, {i}", () =>
                {
                    fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                    fingers.Hold(250);
                    _window.DispatcherQueue.TryEnqueue(() => Thread.Sleep(100 + 150 * i));
                    fingers.Hold(800);
                    fingers.Move(_left + 250, RowsTop + 7 * RowHigh + 32, 400);
                    fingers.Hold(100);
                    Right("the list stays", OnScreen() == 0, $"at {OnScreen()}");
                    fingers.Up();
                    Thread.Sleep(600);
                }, "moved 5 7");
                Quietly($"{name} taps after that, {i}", () =>
                {
                    fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                    fingers.Hold(60);
                    fingers.Up();
                    Thread.Sleep(500);
                }, "row 5");
            }
        }

        private void Leaving(string name, Fingers fingers)
        {
            Mode("move");
            Quietly($"{name} takes a row out of the page and back", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left - 60, RowsTop + 6 * RowHigh + 22, 300);
                fingers.Move(_left + 250, RowsTop + 7 * RowHigh + 32, 300);
                fingers.Hold(50);
                fingers.Up();
                Thread.Sleep(600);
            }, "moved 5 7");
            Quietly($"{name} lets go of a row outside of the page", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left - 60, RowsTop + 7 * RowHigh + 32, 400);
                fingers.Hold(50);
                fingers.Up();
                Thread.Sleep(600);
            }, "moved 5 7");
            Agree();
        }

        private void Held(string name, Fingers fingers)
        {
            foreach (var mode in new[] { "plain", "move" })
            {
                Mode(mode);
                Quietly($"{name} stops a list that flies", () =>
                {
                    for (int i = 1; i <= 5 && !Flies(fingers); i++)
                    {
                        Log("        the list didn't fly");
                        Mode(mode);
                    }

                    fingers.Down(_left + 150, 300);
                    fingers.Hold(150);
                    var stopped = OnScreen();
                    fingers.Hold(700);
                    Right("it stands still", Math.Abs(OnScreen() - stopped) < 1, $"at {stopped}, then at {OnScreen()}");
                    fingers.Up();
                    Thread.Sleep(600);
                    Right("and stays when it is let go", Math.Abs(OnScreen() - stopped) <= 1, $"at {stopped}, then at {OnScreen()}");
                }, null);
                Agree();
            }

            Mode("plain");
            Quietly($"the page jumps while {name} holds the list", () =>
            {
                fingers.Down(_left + 150, 400);
                fingers.Move(_left + 150, 340, 200);
                fingers.Hold(300);
                Ui(() => _window.Presenter.ScrollTo(2000));
                fingers.Hold(300);
                Agree("while it holds");
                fingers.Up();
                Thread.Sleep(800);
            }, null);
            Agree("after it let go");

            Mode("plain");
            Quietly($"the list gets shorter while {name} holds it", () =>
            {
                _input.Move(_left + 150, 300);
                _input.Wheel(-5);
                var turned = OnScreen();
                fingers.Down(_left + 150, 250);
                fingers.Move(_left + 150, 210, 200);
                fingers.Hold(300);
                Right("the wheel and then it scroll the list", turned > 100 && OnScreen() > turned + 10, $"at {turned}, then at {OnScreen()}");
                Holding(fingers, () => Click(8 + 72 * 4 + 32, 25));
                fingers.Hold(300);
                Agree("while it holds");
                fingers.Up();
                Thread.Sleep(800);
            }, "short");
            Agree("after it let go");
            Click(8 + 72 * 4 + 32, 25);

            Mode("plain");
            Log($"the list gets shorter twice while {name} holds it");
            _input.Move(_left + 150, 300);
            _input.Wheel(-5);
            var start = OnScreen();
            fingers.Down(_left + 150, 250);
            fingers.Move(_left + 150, 210, 200);
            fingers.Hold(300);
            Right("the wheel and then it scroll the list", start > 100 && OnScreen() > start + 10, $"at {start}, then at {OnScreen()}");
            foreach (var change in new[] { "shorter", "longer", "shorter again" })
            {
                fingers.Hold(300);
                Holding(fingers, () => Click(8 + 72 * 4 + 32, 25));
                fingers.Hold(300);
                Log($"        at {OnScreen()}");
                Agree($"when it is {change} and still held");
            }

            fingers.Up();
            Thread.Sleep(800);
            Agree("after it let go");
            Click(8 + 72 * 4 + 32, 25);
        }

        private static void Holding(Fingers fingers, Action act)
        {
            var acts = Task.Run(act);
            while (!acts.IsCompleted)
            {
                fingers.Hold(20);
            }

            acts.GetAwaiter().GetResult();
        }

        private bool Flies(Fingers fingers)
        {
            fingers.Down(_left + 150, 450);
            fingers.Move(_left + 150, 250, 60);
            fingers.Up();
            Thread.Sleep(100);
            var at = OnScreen();
            Thread.Sleep(30);
            return OnScreen() > at + 5;
        }

        private void Second(Fingers fingers)
        {
            Mode("move");
            Quietly("a second finger while the first holds a row", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left + 250, RowsTop + 7 * RowHigh + 22, 200);
                fingers.Down(_left + 100, 450, 1);
                fingers.Move(_left + 100, 350, 200, 1);
                Right("the list stays", OnScreen() == 0, $"at {OnScreen()}");
                fingers.Up(1);
                fingers.Move(_left + 250, RowsTop + 4 * RowHigh + 22, 200);
                Right("and stays until the first is up", OnScreen() == 0, $"at {OnScreen()}");
                fingers.Up();
                Thread.Sleep(600);
            }, null);
            Agree();
        }

        private void Outlasting(Fingers fingers)
        {
            Mode("move");
            Quietly("a second finger stays longer than the first", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left + 250, RowsTop + 7 * RowHigh + 14, 200);
                fingers.Down(_left + 100, 450, 1);
                fingers.Hold(100);
                fingers.Up();
                fingers.Hold(100);
                Agree("when the first is up");
                fingers.Move(_left + 100, 350, 200, 1);
                fingers.Hold(100);
                Log($"        the second moved the list to {OnScreen()}");
                Agree("when the second has moved");
                fingers.Up(1);
                Thread.Sleep(800);
            }, null);
            Agree();
            Swipes("a finger after the second", fingers);
        }

        private void Resting(Fingers fingers)
        {
            Mode("plain");
            Ui(() => _window.Presenter.ScrollTo(200 * RowHigh - RowsHigh));
            Right("the list goes to its end", Comes(() => OnScreen() == 200 * RowHigh - RowsHigh), $"at {OnScreen()}");
            var first = 200 - RowsHigh / RowHigh;
            Quietly("a finger rests on the list, another holds a row, and a tap follows", () =>
            {
                fingers.Down(_left + 100, RowsTop + (191 - first + 0.5) * RowHigh);
                fingers.Hold(700);
                fingers.Down(_left + 250, RowsTop + (197 - first + 0.5) * RowHigh, 1);
                fingers.Hold(400);
                Right("the row's menu opens", Heard().SequenceEqual(["menu 197"]), string.Join(", ", Heard()));
                fingers.Up(1);
                fingers.Up();
                Thread.Sleep(150);
                lock (_said)
                {
                    _said.Clear();
                }

                fingers.Down(_left + 100, RowsTop + (191 - first + 0.5) * RowHigh);
                fingers.Hold(60);
                fingers.Up();
                Thread.Sleep(700);
            }, "row 191");
            Agree();
        }

        private void Apart(Fingers fingers)
        {
            double Across(string list) => _left + (list == "a" ? 88 : 268);
            double Down(int row) => 8 + (row + 0.5) * RowHigh;
            void Tap(string list)
            {
                fingers.Down(Across(list), Down(3));
                fingers.Hold(60);
                fingers.Up();
                Thread.Sleep(700);
            }

            Ui(() => _window.Open("Pages/pair.loom"));
            Thread.Sleep(400);
            foreach (var (first, second) in new[] { ("a", "b"), ("b", "a") })
            {
                Quietly($"a finger rests on list a, another moves a row of list b, and a tap on {first} follows", () =>
                {
                    fingers.Down(Across("a"), Down(3));
                    fingers.Hold(700);
                    fingers.Down(Across("b"), Down(5), 1);
                    fingers.Hold(500);
                    fingers.Move(Across("b"), Down(7) + 10, 200, 1);
                    fingers.Hold(100);
                    fingers.Up(1);
                    fingers.Up();
                    Thread.Sleep(150);
                    Right("the row moves", Heard().Contains("moved b 5 7"), string.Join(", ", Heard()));
                    lock (_said)
                    {
                        _said.Clear();
                    }

                    Tap(first);
                }, $"row {first} 3");
                Quietly($"and then a tap on {second}", () => Tap(second), $"row {second} 3");
            }

            Ui(() => _window.Open("Pages/touch.loom"));
            Thread.Sleep(400);
        }

        private void Hovering(Fingers pen)
        {
            Mode("plain");
            _clicked = 0;
            var button = Ui(() => _window.Before.TransformToVisual(_window.Root).TransformPoint(new(_window.Before.ActualWidth / 2, _window.Before.ActualHeight / 2)));
            Quietly("a pen taps a row, stays near and taps a button beside the page", () =>
            {
                pen.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                pen.Hold(60);
                pen.Rise();
                pen.Move(button.X, button.Y, 200);
                pen.Down(button.X, button.Y);
                pen.Hold(60);
                pen.Rise();
                pen.Hold(200);
            }, "row 5");
            Right("the button is pressed", _clicked == 1, $"{_clicked} times");
            Quietly("a pen taps a row, stays near and taps the app's button in the page", () =>
            {
                pen.Move(_left + 250, RowsTop + 5 * RowHigh + 22, 200);
                pen.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                pen.Hold(60);
                pen.Rise();
                Thread.Sleep(100);
                Right("it taps", Heard().SequenceEqual(["row 5"]), string.Join(", ", Heard()));
                lock (_said)
                {
                    _said.Clear();
                }

                pen.Move(_left + 8 + 72 * 5 + 32, 25, 200);
                pen.Down(_left + 8 + 72 * 5 + 32, 25);
                pen.Hold(60);
                pen.Rise();
                pen.Hold(200);
                pen.Leave();
            }, "pressed beside");
        }

        private void Escaping(Fingers pen)
        {
            var element = Ui(() => _window.Presenter.Element);
            var place = Ui(() => _window.Root.Children.IndexOf(element));
            foreach (var (closes, drawing) in new[] { (false, false), (false, true), (true, false), (true, true) })
            {
                void TakeOut()
                {
                    if (closes)
                    {
                        _window.Presenter.Close();
                    }

                    _window.Root.Children.Remove(element);
                }

                void InFrame(object sender, object args)
                {
                    CompositionTarget.Rendering -= InFrame;
                    TakeOut();
                }

                void Hear(string said)
                {
                    if (drawing)
                    {
                        CompositionTarget.Rendering += InFrame;
                    }
                    else
                    {
                        TakeOut();
                    }
                }

                _clicked = 0;
                Quietly($"a pen holds a word whose menu {(closes ? "closes the page and " : "")}takes it out of the window{(drawing ? " in a frame" : "")}", () =>
                {
                    Ui(() => _window.Said += Hear);
                    pen.Down(_left + 8 + 72 * 4 + 32, 25);
                    pen.Hold(700);
                    Ui(() => _window.Said -= Hear);
                    Right("the page is gone", Ui(() => element.Parent) == null, "it isn't");
                    pen.Rise();
                    var button = Ui(() => _window.Before.TransformToVisual(_window.Root).TransformPoint(new(_window.Before.ActualWidth / 2, _window.Before.ActualHeight / 2)));
                    pen.Move(button.X, button.Y, 200);
                    pen.Down(button.X, button.Y);
                    pen.Hold(60);
                    pen.Rise();
                    pen.Hold(200);
                    pen.Leave();
                }, "menu short");
                Right("the pen is free and presses the button beside it", _clicked == 1, $"{_clicked} times");
                Ui(() =>
                {
                    _window.Root.Children.Insert(place, element);
                    if (closes)
                    {
                        _window.Open("Pages/touch.loom");
                    }
                });
                Thread.Sleep(600);
            }
        }

        private void Flyouts(string name, Fingers fingers)
        {
            MenuFlyout Flyout(string text) => new() { Items = { new MenuFlyoutItem { Text = text } } };

            Mode("move");
            var (around, own) = Ui(() => (Flyout("around the page"), Flyout("on the page")));
            Ui(() => _window.Root.ContextFlyout = around);
            Log($"{name} holds a row in a page with a menu of the app's around it");
            fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
            fingers.Hold(1000);
            Right("the app's menu stays closed", MenuItems().Count == 0, string.Join(", ", MenuItems()));
            Holding(fingers, () => _input.Key(0x5d));
            fingers.Hold(300);
            Right("the menu key opens it even now", MenuItems().SequenceEqual(["around the page"]), string.Join(", ", MenuItems()));
            Ui(around.Hide);
            fingers.Hold(300);
            fingers.Up();
            Thread.Sleep(600);

            Mode("plain");
            Log($"{name} holds a row of a page that keeps nothing");
            fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
            fingers.Hold(1000);
            fingers.Up();
            Thread.Sleep(400);
            Right("the app's menu opens", MenuItems().SequenceEqual(["around the page"]), string.Join(", ", MenuItems()));
            Ui(around.Hide);
            Thread.Sleep(400);

            Mode("move");
            Ui(() =>
            {
                _window.Root.ContextFlyout = null;
                _window.Presenter.Element.ContextFlyout = own;
            });
            Log($"{name} holds a row in a page with a menu of its own element's");
            fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
            fingers.Hold(1000);
            fingers.Up();
            Thread.Sleep(400);
            Right("that one opens", MenuItems().SequenceEqual(["on the page"]), string.Join(", ", MenuItems()));
            Ui(() =>
            {
                own.Hide();
                _window.Presenter.Element.ContextFlyout = null;
            });
            Thread.Sleep(400);
        }

        private void Vanishing(string name, Fingers fingers)
        {
            var element = Ui(() => _window.Presenter.Element);
            var place = Ui(() => _window.Root.Children.IndexOf(element));
            void TakeOut(string said)
            {
                if (said.StartsWith("menu"))
                {
                    _window.Root.Children.Remove(element);
                }
            }

            Mode("menu");
            Quietly($"{name} holds a row whose menu takes the page out of the window", () =>
            {
                Ui(() => _window.Said += TakeOut);
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(700);
                Right("the page is gone", Ui(() => element.Parent) == null, "it isn't");
                fingers.Up();
                Thread.Sleep(400);
                Ui(() =>
                {
                    _window.Said -= TakeOut;
                    _window.Root.Children.Insert(place, element);
                });
                Thread.Sleep(600);
            }, "menu 5");
            Quietly("the mouse presses the scroll bar of the page that came back", () =>
            {
                _input.Move(_left + 8 + 334, 400);
                Click(8 + 334, RowsTop + RowsHigh - 24, 800);
            }, null);
            Right("the list scrolls", OnScreen() > 100, $"at {OnScreen()}");
            Agree();
            Swipes($"{name} in the page that came back", fingers);
        }

        private void Scrolled(string name, Fingers fingers, bool several)
        {
            var element = Ui(() => _window.Presenter.Element);
            var place = Ui(() => _window.Root.Children.IndexOf(element));
            var outer = Ui(() =>
            {
                _window.Root.Children.Remove(element);
                (element.Height, element.VerticalAlignment) = (600, VerticalAlignment.Top);
                var content = new StackPanel { Children = { element, new Border { Height = 1200 } } };
                var viewer = new ScrollViewer { Content = content };
                Grid.SetColumn(viewer, 1);
                _window.Root.Children.Insert(place, viewer);
                return viewer;
            });
            Thread.Sleep(800);
            double Outer() => Ui(() => outer.VerticalOffset);

            Mode("move");
            Quietly($"{name} holds a row and moves it in a ScrollViewer", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left + 250, RowsTop + 7 * RowHigh + 32, 400);
                fingers.Hold(100);
                fingers.Up();
                Thread.Sleep(800);
            }, "moved 5 7");
            Right("the ScrollViewer stays", Outer() == 0, $"at {Outer()}");
            Ui(() => outer.ChangeView(null, 0, null, true));

            Mode("menu");
            Quietly($"{name} opens a menu in a ScrollViewer, and then moves", () =>
            {
                fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                fingers.Hold(600);
                fingers.Move(_left + 250, RowsTop + 2 * RowHigh + 22, 400);
                fingers.Up();
                Thread.Sleep(800);
            }, "menu 5");
            Right("the ScrollViewer stays", Outer() == 0, $"at {Outer()}");
            Ui(() => outer.ChangeView(null, 0, null, true));

            if (several)
            {
                Mode("move");
                Quietly("a finger holds a row, and another scrolls the ScrollViewer", () =>
                {
                    fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22);
                    fingers.Hold(600);
                    fingers.Down(_left + 150, 750, 1);
                    fingers.Move(_left + 150, 690, 200, 1);
                    fingers.Hold(100);
                    var scrolled = Outer();
                    Log($"        the viewer is at {scrolled}");
                    fingers.Move(_left + 250, RowsTop + 7 * RowHigh + 32 - scrolled, 400);
                    fingers.Hold(100);
                    Log($"        and then at {Outer()}");
                    fingers.Up();
                    fingers.Up(1);
                    Thread.Sleep(800);
                }, "moved 5 7");
                Ui(() => outer.ChangeView(null, 0, null, true));
                Thread.Sleep(300);
                Quietly("a finger scrolls the ScrollViewer, and another holds a row", () =>
                {
                    fingers.Down(_left + 150, 750, 1);
                    fingers.Move(_left + 150, 690, 200, 1);
                    fingers.Down(_left + 250, RowsTop + 5 * RowHigh + 22 - Outer());
                    fingers.Hold(600);
                    Log($"        the viewer is at {Outer()}");
                    fingers.Up();
                    fingers.Up(1);
                    Thread.Sleep(800);
                }, null);
                Ui(() => outer.ChangeView(null, 0, null, true));
                Thread.Sleep(300);
            }

            Quietly($"{name} scrolls the ScrollViewer below its page", () =>
            {
                fingers.Down(_left + 150, 750);
                fingers.Move(_left + 150, 600, 150);
                fingers.Up();
                Thread.Sleep(1500);
            }, null);
            Right("it still scrolls", Outer() > 60, $"at {Outer()}");

            Ui(() =>
            {
                _window.Root.Children.Remove(outer);
                ((StackPanel)outer.Content).Children.Clear();
                (element.Height, element.VerticalAlignment) = (double.NaN, VerticalAlignment.Stretch);
                _window.Root.Children.Insert(place, element);
            });
            Thread.Sleep(800);
        }

        private void Dropping(string name, Fingers fingers, bool hovers)
        {
            void Tap(double x, double y)
            {
                fingers.Down(x, y);
                fingers.Hold(60);
                if (hovers)
                {
                    fingers.Rise();
                    fingers.Hold(600);
                }
                else
                {
                    fingers.Up();
                    Thread.Sleep(600);
                }
            }

            void TapList(double row)
            {
                var at = Ui(() => Row(OpenedList(), row));
                Tap(at.X, at.Y);
            }

            Ui(() => _window.Open(new TestView(LoomPage.Compile("Pages/choices.loom", "Pages/unigram.prelude.loom"), _window.Contents) { Watched = "span", Starting = view => view.Give("span", 1) }));
            Thread.Sleep(400);
            Quietly($"{name} taps a box with a drop-down list", () => Tap(_left + 180, 62), null);
            Right("the list opens", Ui(() => OpenedList() != null), "it isn't open");
            Quietly($"{name} taps a row of the list", () => TapList(2), "span 2");
            Right("the list closes", Ui(() => OpenedList() == null), "it's still open");
            Quietly($"{name} opens the list again", () => Tap(_left + 180, 62), null);
            Quietly($"{name} taps outside of the list", () => TapList(8), null);
            Right("the list closes, and nothing changes", Ui(() => OpenedList() == null), "it's still open");
            if (hovers)
            {
                fingers.Leave();
            }

            Ui(() => _window.Open("Pages/touch.loom"));
            Thread.Sleep(400);
        }

        private void Mode(string mode)
        {
            Click(8 + 72 * Array.IndexOf(["move", "menu", "handle", "plain"], mode) + 32, 25);
            Ui(() => _window.Presenter.ScrollTo(0));
            if (!Comes(() => OnScreen() == 0))
            {
                Shot("not at its start");
                throw new InvalidOperationException($"the {mode} list is at {OnScreen()}");
            }
        }

        private void Quietly(string what, Action act, string said)
        {
            lock (_said)
            {
                _said.Clear();
            }

            Log(what);
            _touched = Stopwatch.StartNew();
            _asked = 0;
            act();
            var heard = Heard();
            Right(what, said == null ? heard.Count == 0 : heard.Count == 1 && heard[0].StartsWith(said), $"expected {said ?? "nothing"}, heard {string.Join(", ", heard)}");
        }

        private void Agree(string when = "at rest")
        {
            var (screen, engine) = (OnScreen(), Ui(() => _window.Presenter.ScrollPosition));
            Right($"the page knows where its list is {when}", Math.Abs(screen - engine) <= 1, $"{screen} on the screen, {engine} in the page");
        }

        private double OnScreen()
        {
            var pixels = Pixels(8, RowsTop, 8 + 210, RowsTop + RowsHigh);
            var across = _input.Screen(_left + 8 + 210, 0).X - _input.Screen(_left + 8, 0).X;
            var rows = new List<int>();
            for (int y = 0; y * across < pixels.Length; y++)
            {
                rows.Add((int)Math.Round(Enumerable.Range(0, across).TakeWhile(x => Dark(pixels[y * across + x])).Count() / _input.Scale) - 1);
            }

            var edge = Enumerable.Range(1, rows.Count - 1).FirstOrDefault(y => rows[y - 1] >= 0 && rows[y] == rows[y - 1] + 1);
            return edge == 0 ? double.NaN : rows[edge] * RowHigh - edge / _input.Scale;
        }

        private void OnHolding(object sender, HoldingRoutedEventArgs e) => Log($"        holding {e.HoldingState} by {e.PointerDeviceType} after {_touched?.ElapsedMilliseconds}");

        private void OnRightTapped(object sender, RightTappedRoutedEventArgs e) => Log($"        right tapped by {e.PointerDeviceType} after {_touched?.ElapsedMilliseconds}");

        private void OnClickedBeside(object sender, RoutedEventArgs e) => _clicked++;

        private void OnContextRequested(UIElement sender, ContextRequestedEventArgs e)
        {
            _asked++;
            Log($"        context requested after {_touched?.ElapsedMilliseconds}");
        }

        private void OnLost(object sender, PointerRoutedEventArgs e) => Log($"        lost {e.Pointer.PointerDeviceType} {e.Pointer.PointerId} after {_touched?.ElapsedMilliseconds}");
    }
}
