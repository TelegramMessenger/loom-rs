using System.Linq;
using System.Threading;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Loom
{
    internal sealed partial class Check
    {
        public void Swiping()
        {
            if (!Fingers.Allowed)
            {
                Log("skipped: fake touches are for Windows Sandbox only");
                return;
            }

            Ui(() => ((Microsoft.UI.Windowing.OverlappedPresenter)_window.AppWindow.Presenter).IsAlwaysOnTop = true);
            foreach (var (name, type) in new[] { ("a finger", Fingers.Touch), ("a pen", Fingers.Pen) })
            {
                using var fingers = new Fingers(_input, type);
                foreach (var field in new[] { "short", "long", "secret", "search", "few" })
                {
                    var box = Fresh(field);
                    Drag(fingers, box, 0, -120);
                    Right($"{name} on the field \"{field}\" scrolls the list", Listed() > 200, $"at {Listed()}");
                    if (type == Fingers.Touch)
                    {
                        Right("no field takes the focus", !Ui(() => Focus() is TextBox or PasswordBox), "one did");
                    }
                }

                var full = Fresh("full");
                Drag(fingers, full, 0, -30);
                Right($"{name} on a field with more lines than fit scrolls the field", Ui(() => ViewerOf(full).VerticalOffset) > 10 && Listed() == 0,
                    $"the field is at {Ui(() => ViewerOf(full).VerticalOffset)}, the list at {Listed()}");

                TextBox tapped = null;
                foreach (var hold in new[] { 20, 250 })
                {
                    tapped = (TextBox)Fresh("short");
                    var (x, y) = Ui(() => Place(tapped, 60));
                    fingers.Down(x, y);
                    fingers.Hold(hold);
                    fingers.Up();
                    Thread.Sleep(600);
                    _input.Type("x");
                    Thread.Sleep(300);
                    var text = Ui(() => tapped.Text);
                    Right($"{name} on a word for {hold} ms puts the caret into it", Ui(() => tapped.FocusState) == FocusState.Pointer && text.IndexOf('x') is > 2 and < 12, text);
                }

                Drag(fingers, tapped, 0, -120);
                Right($"{name} on the field that is edited scrolls the list", Listed() > 200, $"at {Listed()}");

                Fresh("short");
                Expect($"{name} on a row for 250 ms taps it", () =>
                {
                    fingers.Down(_left + 200, 30);
                    fingers.Hold(250);
                    fingers.Up();
                    Thread.Sleep(600);
                }, "row 0");

                var across = Fresh("long");
                double Offset() => Ui(() => ViewerOf(across).HorizontalOffset);
                Ui(() => across.Focus(FocusState.Programmatic));
                Thread.Sleep(200);
                _input.Key(35);
                Thread.Sleep(300);
                var end = Offset();
                Drag(fingers, across, 80, 0);
                Right($"{name} pans a long text across", end > 100 && Offset() < end - 40 && Listed() == 0, $"from {end} to {Offset()}, the list at {Listed()}");
                Ui(() => _window.Before.Focus(FocusState.Programmatic));
                Thread.Sleep(300);
                Drag(fingers, across, 0, -120);
                Right("and scrolls the list once the field has lost the focus", Listed() > 200, $"at {Listed()}");
            }
        }

        private Control Fresh(string field)
        {
            Ui(() => _window.Open("Pages/swiping.loom"));
            Thread.Sleep(700);
            Ui(() => _window.Before.Focus(FocusState.Programmatic));
            Thread.Sleep(200);
            return Ui(() => Inside(_window.Presenter.Element).OfType<Control>()
                .First(x => (x is TextBox box ? box.PlaceholderText : (x as PasswordBox)?.PlaceholderText) == field));
        }

        private double Listed() => Ui(() => _window.Presenter.ScrollPosition);

        private (double X, double Y) Place(Control box, double x)
        {
            var at = box.TransformToVisual(_window.Root).TransformPoint(new((float)x, (float)box.ActualHeight / 2));
            return (at.X, at.Y);
        }

        private void Drag(Fingers fingers, Control box, double across, double down)
        {
            var (x, y) = Ui(() => Place(box, box.ActualWidth / 2));
            fingers.Down(x, y);
            fingers.Move(x + across, y + down, 200);
            fingers.Up();
            Thread.Sleep(900);
        }

        private static ScrollViewer ViewerOf(DependencyObject box) => Inside(box).OfType<ScrollViewer>().First();
    }
}
