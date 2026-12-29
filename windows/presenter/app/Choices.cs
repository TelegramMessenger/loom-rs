using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Loom.Uia;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Point = Windows.Foundation.Point;

namespace Loom
{
    internal sealed partial class Check
    {
        private const uint PointerMoves = 0, PointerPresses = 1, PointerReleases = 2, PointerCancels = 5;
        private const double ChoiceTop = 25, ChoiceHeight = 35;

        private void Choosing()
        {
            Log("a drop-down list");
            Ui(() => _window.Open(new TestView(LoomPage.Compile("Pages/choices.loom", "Pages/unigram.prelude.loom"), _window.Contents) { Watched = "span", Starting = view => view.Give("span", 1) }));
            Thread.Sleep(400);
            Choosing("");
            if (Environment.UserName == "WDAGUtilityAccount")
            {
                var animated = Ui(() => new Windows.UI.ViewManagement.UISettings().AnimationsEnabled);
                Animations(!animated);
                Choosing(animated ? ", without animations" : ", with animations");
                Animations(animated);
            }
            else
            {
                Log("skipped: animations are turned on and off only in Windows Sandbox");
            }
        }

        private void Choosing(string how)
        {
            Choosing(new Point(180, 62), how);
            Choosing(new Point(96, 106), $", from right to left{how}");
        }

        private void Choosing(Point box, string how)
        {
            OpenList(box, 1, how);
            Shot($"choices{how.Replace(", ", "-").Replace(' ', '-')}");
            var (under, page) = Ui(() =>
            {
                var popup = OpenedList();
                var list = (FrameworkElement)popup.Child;
                double x = popup.HorizontalOffset - _left + list.ActualWidth / 2, y = popup.VerticalOffset + list.ActualHeight;
                return (Pixels(x, y + 6, x, y + 6)[0], Pixels(x, y + 60, x, y + 60)[0]);
            });
            Right($"the open list has its shadow{how}", Distance(under, page) >= 8, $"{under} under it, {page} on the page");
            Once($"a click on a row chooses it{how}", () => ClickList(2), "span 2");
            Chosen($"the list closes, and the page and the box have it{how}", 2, "Year");
            Once($"Down goes on from the box{how}", () => _input.Key(0x28), "span 3");

            OpenList(box, 2, how);
            var rows = Ui(() => Enumerable.Range(0, 4).Select(row => Row(OpenedList(), row)).Select(at => _input.Screen(at.X, at.Y)).ToList());
            var client = Client.Make();
            var found = rows.Select(at => client.ElementFromPoint(new ScreenPoint { X = at.X, Y = at.Y }).GetCurrentPropertyValue(Ids.Name) as string).ToList();
            Right($"a screen reader finds each row where it is{how}", found.SequenceEqual(["Month", "Week", "Year", "Never"]), string.Join(" | ", found));
            Once($"a press on one row and a release on another choose nothing{how}", () =>
            {
                Point(PointerMoves, 0);
                Point(PointerPresses, 0);
                Point(PointerMoves, 3);
                Point(PointerReleases, 3);
                Thread.Sleep(300);
            }, null);
            Right($"the list stays open{how}", Ui(() => OpenedList() != null), "it closed");
            Once($"a click outside chooses nothing{how}", () => ClickList(8), null);
            Chosen($"it closes the list, and nothing changes{how}", 2, "Year");

            OpenList(box, 2, how);
            Once($"up and Enter choose the row above{how}", () =>
            {
                _input.Key(0x26);
                _input.Key(13);
                Thread.Sleep(300);
            }, "span 1");
            Chosen($"the list closes again, and the page and the box have it{how}", 1, "Week");

            foreach (var (name, keys) in new[] { ("Escape", new[] { 27 }), ("F4", [0x73]), ("Alt and Up", [0x12, 0x26]), ("Alt and Down", [0x12, 0x28]) })
            {
                OpenList(box, 1, how);
                Once($"{name} chooses nothing{how}", () =>
                {
                    _input.Key(keys);
                    Thread.Sleep(300);
                }, null);
                Chosen($"{name} closes the list, and nothing changes{how}", 1, "Week");
            }

            Tap(box.X, box.Y, settle: 600);
            Right($"a finger's tap opens the list{how}", Ui(() => OpenedList() != null), "it isn't open");
            Once($"the arrows are the list's then{how}", () =>
            {
                _input.Key(0x28);
                _input.Key(13);
                Thread.Sleep(300);
            }, "span 2");
            Once($"and the box's after it{how}", () => _input.Key(0x28), "span 3");
        }

        private void OpenList(Point box, int chosen, string how)
        {
            Ui(() => (_window.Presenter.View as TestView).Give("span", chosen));
            Thread.Sleep(200);
            Click(box.X, box.Y, 600);
            Right($"a click opens the list{how}", Ui(() => OpenedList() != null), "it isn't open");
        }

        private void Chosen(string what, int index, string title)
        {
            Comes(() => Ui(() => OpenedList() == null));
            Ui(() => FrameworkElementAutomationPeer.CreatePeerForElement(_window.Presenter.Element).GetChildren());
            Comes(() => Ui(() => Says(_window.Presenter.Handle).Count > 0));
            var says = Ui(() => Says(_window.Presenter.Handle));
            Right(what, Ui(() => OpenedList() == null) && says.Contains($"Chosen {index}") && says.Contains($"Away for: {title}") && says.Contains($"Back for: {title}"), string.Join(" | ", says));
        }

        private Popup OpenedList() => VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).FirstOrDefault(x => x.Child is Border);

        private static Point Row(Popup popup, double row) =>
            new((float)(popup.HorizontalOffset + ((FrameworkElement)popup.Child).ActualWidth / 2), (float)(popup.VerticalOffset + ChoiceTop + row * ChoiceHeight));

        private void ClickList(double row)
        {
            Point(PointerMoves, row);
            Point(PointerPresses, row);
            Point(PointerReleases, row);
            Thread.Sleep(300);
        }

        private void Point(uint action, double row)
        {
            Ui(() =>
            {
                var list = loom_presenter_choosing(_window.Presenter.Handle);
                var popup = OpenedList();
                if (list == 0 || popup == null)
                {
                    return;
                }

                var at = Row(popup, row);
                var found = VisualTreeHelper.FindElementsInHostCoordinates(at, popup).ToList();
                if (action == PointerPresses)
                {
                    _listPressed = found.Contains(popup.Child);
                }

                if (_listPressed || found.Contains(popup.Child))
                {
                    var within = ((Border)popup.Child).Child.TransformToVisual(null).Inverse.TransformPoint(at);
                    loom_presenter_pretend_pointer(list, 0, action, 0, 0, new Spot { X = within.X, Y = within.Y }, default, false);
                }
                else if (action == PointerPresses)
                {
                    Dismiss(found.OfType<FrameworkElement>().Last());
                }

                if (action == PointerReleases)
                {
                    _listPressed = false;
                }
            });
            Thread.Sleep(60);
        }

        private static void Dismiss(FrameworkElement layer) =>
            ((IInvokeProvider)FrameworkElementAutomationPeer.CreatePeerForElement(layer).GetPattern(PatternInterface.Invoke)).Invoke();

        private unsafe List<string> Says(nint presenter)
        {
            NativeSpoken* spoken;
            ulong focused;
            uint part;
            var count = (int)loom_presenter_spoken(presenter, &spoken, &focused, &part);
            var said = new List<string>();
            for (int i = 0; i < count; i++)
            {
                var value = spoken[i].ValueText.ToString();
                said.Add(value.Length > 0 ? $"{spoken[i].Label}: {value}" : spoken[i].Label.ToString());
            }

            return said;
        }

        private void Animations(bool on)
        {
            SystemParametersInfo(0x1043, 0, on ? 1 : 0, 2);
            var settings = new Windows.UI.ViewManagement.UISettings();
            Comes(() => settings.AnimationsEnabled == on);
            Log($"animations {(on ? "on" : "off")}: Windows says {settings.AnimationsEnabled}");
        }

        private bool _listPressed;

        [StructLayout(LayoutKind.Sequential)]
        private struct Spot
        {
            public double X, Y;
        }

        [DllImport("loom_presenter")]
        private static extern nint loom_presenter_choosing(nint presenter);

        [DllImport("loom_presenter")]
        private static extern uint loom_presenter_pretend_pointer(nint presenter, uint kind, uint action, uint button, uint modifiers, Spot at, Spot wheel,
            [MarshalAs(UnmanagedType.U1)] bool handled);

        [DllImport("user32", EntryPoint = "SystemParametersInfoW")]
        private static extern bool SystemParametersInfo(uint action, uint wide, nint value, uint flags);
    }
}
