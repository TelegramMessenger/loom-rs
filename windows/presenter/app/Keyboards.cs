using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Loom
{
    internal sealed partial class Check
    {
        private void Keyboards(string name, Fingers fingers, bool isTouch)
        {
            var kind = isTouch ? "Touch" : "Pen";
            var asked = new List<string>();
            string Asked() => Ui(() => string.Join("; ", asked));

            void Getting(object sender, GettingFocusEventArgs e)
            {
                var to = e.NewFocusedElement is TextBox ? "a field" : e.NewFocusedElement is UserControl ? "the page" : "something else";
                asked.Add($"{to}, {e.FocusState}, {e.InputDevice}");
            }

            void Tapped(object sender, TappedRoutedEventArgs e) => asked.Add($"tapped, {e.PointerDeviceType}");

            Ui(() => _window.Open("Pages/fields.loom"));
            Thread.Sleep(600);
            var box = Ui(() => Boxes().First(x => x.PlaceholderText == "Name"));
            var row = Ui(() => MiddleOf(Boxes().First(x => x.PlaceholderText == "Field 3")));
            var field = Ui(() => MiddleOf(box));
            var word = (X: _left + 30, Y: 30.0);
            Ui(() =>
            {
                box.AddHandler(UIElement.TappedEvent, new TappedEventHandler(Tapped), true);
                FocusManager.GettingFocus += Getting;
            });

            (string AtPress, string InAll) Press((double X, double Y) at, int hold = 100, double by = 0)
            {
                Ui(asked.Clear);
                lock (_said)
                {
                    _said.Clear();
                }

                fingers.Down(at.X, at.Y);
                fingers.Hold(hold);
                var atPress = Asked();
                if (by != 0)
                {
                    fingers.Move(at.X, at.Y + by, 200);
                }

                fingers.Up();
                Thread.Sleep(900);
                return (atPress, Asked());
            }

            void Outside()
            {
                Ui(() => _window.Before.Focus(FocusState.Programmatic));
                Thread.Sleep(300);
            }

            void TapsField(string when)
            {
                var (atPress, inAll) = Press(field);
                var takes = $"a field, Pointer, {kind}";
                Right($"{name} moves the focus to a field at its {(isTouch ? "tap" : "press")}{when}", atPress == (isTouch ? "" : takes), $"at the press: {atPress}");
                Right($"its tap asks for the keyboard{when}", inAll == $"{takes}; tapped, {kind}", inAll);
                Right($"the field is edited{when}", Equals(Focused(), box), $"{Focused()}");
            }

            Outside();
            TapsField("");

            var again = Press(field).InAll;
            Right($"{name} asks for the keyboard again on the field that is edited", again == $"tapped, {kind}" && Equals(Focused(), box), again);

            var page = $"the page, Pointer, {kind}";
            var from = Ui(() => _window.Presenter.ScrollPosition);
            var swiped = Press((_left + 50, row.Y), 0, -120).InAll;
            var to = Ui(() => _window.Presenter.ScrollPosition);
            Right($"{name} scrolls the list from a row", to > from + 100, $"from {from} to {to}");
            Right(isTouch ? "the field is still edited" : "the pen takes the focus from the field", swiped == (isTouch ? "" : page) && Equals(Focused(), box) == isTouch, swiped);

            Press(field);
            var (early, all) = Press(word);
            Right($"{name} on a word takes the focus from the field at its {(isTouch ? "tap" : "press")}", early == (isTouch ? "" : page) && all == page, $"at the press: {early}, in all: {all}");
            Right("the word is tapped", Heard().Contains("set"), string.Join(", ", Heard()));

            if (isTouch)
            {
                Outside();
                var held = Press(field, 900).InAll;
                Right($"{name} that holds a field asks for no keyboard", !held.Contains("a field") && !held.Contains("tapped"), held);
                Shot($"{name} holds a field");
                Ui(() => box.ContextFlyout.Hide());
                Thread.Sleep(400);
                Outside();
                TapsField(" after a hold");
            }

            Ui(() =>
            {
                FocusManager.GettingFocus -= Getting;
                _window.Open("Pages/touch.loom");
            });
            Thread.Sleep(400);
        }

        private (double X, double Y) MiddleOf(FrameworkElement element)
        {
            var at = element.TransformToVisual(_window.Root).TransformPoint(new((float)element.ActualWidth / 2, (float)element.ActualHeight / 2));
            return (at.X, at.Y);
        }
    }
}
