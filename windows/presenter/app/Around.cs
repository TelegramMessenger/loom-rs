using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Loom.Views;
using Microsoft.UI.Xaml.Controls;

namespace Loom
{
    internal sealed partial class Check
    {
        private const uint InRed = 0xffff0000;
        private const uint InGreen = 0xff00ff00;
        private const uint InBlue = 0xff0000ff;
        private const uint InPink = 0xffff00ff;

        private StackPanel _row;
        private LoomLibraries _given;
        private LoomLibraries _others;
        private int _questions;
        private Action _asking;

        public void Around()
        {
            Ui(() =>
            {
                _window.Hide();
                _window.Resize(860, 900);
                _window.Put(_row = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = Microsoft.UI.Xaml.VerticalAlignment.Top });
                (_given, _others) = (new LoomLibraries(), new LoomLibraries());
                _others.Implement("faults.value", arguments => arguments[0]);
                _given.Implement("faults.value", arguments =>
                {
                    _questions++;
                    Interlocked.Exchange(ref _asking, null)?.Invoke();
                    return arguments[0];
                });
            });

            Themes();
        }

        private static LoomThemeColor[] Marks(uint mark, uint other) => [.. Look.Colors(false), ("mark", mark), ("other", other)];

        private LoomPresenter Beside(LoomWindow window)
        {
            var presenter = new LoomPresenter(window);
            (presenter.Element.Width, presenter.Element.Height) = (150, 300);
            _row.Children.Add(presenter.Element);
            return presenter;
        }

        private int Asked(Action act)
        {
            var before = Ui(() => _questions);
            Ui(act);
            Thread.Sleep(300);
            return Ui(() => _questions) - before;
        }

        private void Marked(string what, params (uint Mark, uint Other)[] wanted)
        {
            var seen = new List<string>();
            uint At(int page, double y) => (uint)Pixels(page * 150 + 40, y, page * 150 + 40, y)[0].ToArgb();
            var right = Comes(() =>
            {
                seen.Clear();
                seen.AddRange(wanted.Select((_, i) => $"{At(i, 10):x} {At(i, 30):x}"));
                return wanted.Select(x => $"{x.Mark:x} {x.Other:x}").SequenceEqual(seen);
            });
            Right(what, right, string.Join(", ", seen));
        }

        private void Themes()
        {
            LoomWindow window = null;
            LoomPresenter first = null, second = null, third = null, alone = null;
            var asked = Asked(() =>
            {
                window = new LoomWindow(_given);
                window.Theme(false, Marks(InRed, InBlue), Look.Fonts);
                (first, second, third) = (Beside(window), Beside(window), Beside(window));
                first.Open(new AroundLoom());
                second.Open(new AroundLoom());
            });
            Marked("pages without a theme have the window's", (InRed, InBlue), (InRed, InBlue));
            Right("and ask the app's functions once each", asked == 2, $"{asked} times");
            Shot("around");

            asked = Asked(() => window.Theme(false, Marks(InRed, InBlue), Look.Fonts));
            Right("the same theme again asks nothing", asked == 0, $"{asked} times");

            asked = Asked(() => second.Theme(false, [("mark", InGreen)]));
            Marked("a page's own theme wins, and what it doesn't name is the window's", (InRed, InBlue), (InGreen, InBlue));
            Right("and only that page asks", asked == 1, $"{asked} times");

            asked = Asked(() => window.Theme(false, Marks(InBlue, InPink), Look.Fonts));
            Marked("another theme of the window reaches all of its pages", (InBlue, InPink), (InGreen, InPink));
            Right("and each asks once", asked == 2, $"{asked} times");

            asked = Asked(() => third.Open(new AroundLoom()));
            Marked("a page that opens later has it too", (InBlue, InPink), (InGreen, InPink), (InBlue, InPink));
            Right("and asks once", asked == 1, $"{asked} times");

            Ui(() => { _asking = () => window.Theme(false, Marks(InPink, InGreen), Look.Fonts); window.Theme(false, Marks(InRed, InRed), Look.Fonts); });
            Marked("a theme that the app gives while the window takes another stays", (InPink, InGreen), (InGreen, InGreen), (InPink, InGreen));

            Ui(() =>
            {
                alone = Beside(new LoomWindow(_others));
                alone.Theme(false, Marks(InRed, InGreen));
                alone.Open(new AroundLoom());
                window.Theme(false, Marks(InBlue, InBlue), Look.Fonts);
            });
            Marked("another window keeps its own", (InBlue, InBlue), (InGreen, InBlue), (InBlue, InBlue), (InRed, InGreen));

            Ui(() => { alone.Window.Theme(false, Marks(InPink, InPink), Look.Fonts); });
            Marked("a page that had a theme before its window keeps it", (InBlue, InBlue), (InGreen, InBlue), (InBlue, InBlue), (InRed, InGreen));

            Ui(() => { foreach (var page in new[] { first, second, third, alone }) page.Close(); _row.Children.Clear(); });
        }
    }
}
