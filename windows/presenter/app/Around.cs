using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Loom.Views;
using Microsoft.UI.Xaml.Automation.Peers;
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
            if (Environment.UserName == "WDAGUtilityAccount")
            {
                Watched();
            }

            Renewals();
            Facts();
        }

        private int[] Piece(double top, double height) => Pixels(0, top, 145, top + height).Select(x => x.ToArgb()).ToArray();

        private bool Changes(double top, double height, int[] from) => Comes(() => !Piece(top, height).SequenceEqual(from));

        private bool Becomes(double top, double height, int[] to) => Comes(() => Piece(top, height).SequenceEqual(to));

        private LoomPresenter Lettered()
        {
            var presenter = Beside(new LoomWindow(_given));
            presenter.Theme(false, Marks(InRed, InBlue), Look.Fonts);
            presenter.Open(new AroundLoom());
            return presenter;
        }

        private void Renewals()
        {
            LoomPresenter page = null;
            var (glyph, localize) = (LoomView.Glyph, LoomView.Localize);
            LoomView.Localize = (key, count) => key;
            LoomView.Glyph = name => new LoomGlyph("\uE001", null, 24);
            Ui(() => page = Lettered());
            Thread.Sleep(500);
            Shot("around-first");
            var (picture, letter) = (Piece(80, 30), Piece(110, 30));

            LoomView.Glyph = name => new LoomGlyph("\uE8F1", "Segoe Fluent Icons", 24);
            Thread.Sleep(300);
            Right("another picture waits for the app's word", Piece(80, 30).SequenceEqual(picture), "it's there already");
            var asked = Asked(() => { LoomView.AssetsChanged(); LoomView.AssetsChanged(); });
            Right("and an open page has it then", Changes(80, 30, picture), "it hasn't");
            Right("texts keep their font", Becomes(110, 30, letter), "they don't");
            Log($"the functions were asked {asked} times");

            Ui(() => { LoomPages.UseFonts(); LoomView.AssetsChanged(); });
            Right("an open page draws its texts with the fonts that the app gives now", Changes(110, 30, letter), "it doesn't");
            Ui(() => { LoomPages.UseFonts("Views/icons.ttf"); LoomView.Glyph = name => new LoomGlyph("\uE001", null, 24); LoomView.AssetsChanged(); });
            Right("and with the first ones again", Becomes(110, 30, letter), "it doesn't");
            Right("and so are the pictures", Becomes(80, 30, picture), "they aren't");

            Ui(() => { page.Close(); _row.Children.Clear(); });
            (LoomView.Glyph, LoomView.Localize) = (glyph, localize);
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

            if (Environment.UserName == "WDAGUtilityAccount")
            {
                string Said() => Ui(() =>
                {
                    FrameworkElementAutomationPeer.CreatePeerForElement(first.Element).GetChildren();
                    return string.Join(" | ", Says(first.Handle));
                });
                foreach (var (on, wanted) in new[] { (false, "less motion"), (true, "all motion") })
                {
                    Animations(on);
                    Ui(() => window.Theme(false, Marks(InBlue, InBlue), Look.Fonts));
                    Right($"the same theme again tells of {wanted}", Comes(() => Said().Contains(wanted)), Said());
                }
            }

            Ui(() => { foreach (var page in new[] { first, second, third, alone }) page.Close(); _row.Children.Clear(); });
        }

        private void Watched()
        {
            LoomPresenter page = null;
            Ui(() => page = Beside(new LoomWindow(_given)));
            Thread.Sleep(500);
            Ui(() =>
            {
                page.Window.Theme(false, [new("text", 0xff000000), new("mark", InGreen, material: new LoomMaterial(InRed, 1, 1)), new("other", InBlue)], Look.Fonts);
                page.Open(new AroundLoom());
            });
            System.Drawing.Color Mark() => Pixels(40, 10, 40, 10)[0];
            Right("a material of the window's theme is drawn", Comes(() => Mark() is { R: > 230, G: < 25 }), Mark().ToString());
            Transparency(false);
            Right("and gives way in a page that was loaded before it", Comes(() => Mark() is { R: < 5, G: > 250 }), Mark().ToString());
            Transparency(true);
            Right("and comes back", Comes(() => Mark() is { R: > 230, G: < 25 }), Mark().ToString());
            Ui(() => { page.Close(); _row.Children.Clear(); });
        }

        private void SwitchWindows()
        {
            Microsoft.UI.Xaml.Window front = null;
            Ui(() => { front = new Microsoft.UI.Xaml.Window(); front.Activate(); });
            Thread.Sleep(300);
            Ui(() => { front.Close(); _window.Activate(); });
        }

        private void BringToFront()
        {
            _windowHandle = Ui(() => WinRT.Interop.WindowNative.GetWindowHandle(_window));
            Thread.Sleep(500);
            if (!Ours() && Fingers.Allowed)
            {
                using var finger = new Fingers(_input, Fingers.Touch);
                finger.Down(400, 700);
                finger.Up();
                Right("a tap puts the window in front, which Windows refused before", Comes(Ours), "it doesn't");
                SwitchWindows();
            }
        }

        private void Facts()
        {
            LoomPresenter page = null, other = null;
            LoomWindow window = null;
            Microsoft.UI.Xaml.Window front = null;
            Ui(() =>
            {
                window = new LoomWindow(_given);
                window.Values(("greeting", "ciao"));
                (page, other) = (Beside(window), Beside(new LoomWindow(_given)));
                other.Open(new TestView(LoomPage.Compile("Pages/facts.loom"), null));
                page.Open(new TestView(LoomPage.Compile("Pages/facts.loom"), null));
                _window.Activate();
            });

            string Of(LoomPresenter presenter) => Ui(() =>
            {
                FrameworkElementAutomationPeer.CreatePeerForElement(presenter.Element).GetChildren();
                return string.Join(" | ", Says(presenter.Handle));
            });
            string Shows() => Of(page);
            void Tells(string what, string wanted) => Right(what, Comes(() => Shows().Contains(wanted)), Shows());

            BringToFront();
            Tells("a page knows that its window is in front", "active true");
            Tells("and the size of the user's text", "size 1");
            Tells("a value that the app gave before the page is there, and another has its default", "greeting ciao gap 4");
            Ui(() => window.Values(("greeting", "ciao"), ("gap", 7L), ("unknown", true)));
            Tells("a value reaches an open page", "greeting ciao gap 7");
            Ui(() => window.Theme(true, Marks(InRed, InBlue)));
            Thread.Sleep(500);
            Tells("and stays with another theme", "greeting ciao gap 7");
            Right("another window has none of them", Of(other).Contains("greeting hi gap 4"), Of(other));
            var refused = Ui(() =>
            {
                try
                {
                    window.Values(("gap", "wide"));
                    return "nothing";
                }
                catch (InvalidOperationException error)
                {
                    return error.Message;
                }
            });
            Thread.Sleep(500);
            Log($"a value of another type: the call says {refused}, the page {Shows()}");
            Ui(() =>
            {
                page.Close();
                page.Open(new TestView(LoomPage.Compile("Pages/facts.loom"), null));
            });
            Tells("and a page that opens after the window's last one closed has them", "greeting ciao gap 7");
            Ui(() => window.Values());
            Tells("without values the defaults are back", "greeting hi gap 4");
            Ui(() => { front = new Microsoft.UI.Xaml.Window(); front.Activate(); });
            Tells("and that another one is now", "active false");
            Ui(() => { front.Close(); _window.Activate(); });
            Tells("and that it is in front again", "active true");
            Ui(() =>
            {
                front = new Microsoft.UI.Xaml.Window { Content = new StackPanel() };
                front.Activate();
            });
            Tells("a page is in a window that isn't in front", "active false");
            Ui(() =>
            {
                _row.Children.Remove(page.Element);
                ((StackPanel)front.Content).Children.Add(page.Element);
            });
            Tells("and knows of the one that it is moved to", "active true");
            Ui(() => _window.Activate());
            Tells("which it follows from then on", "active false");
            Ui(() =>
            {
                ((StackPanel)front.Content).Children.Remove(page.Element);
                _row.Children.Insert(0, page.Element);
            });
            Tells("and of the first one when it comes back", "active true");
            Ui(() => { front.Close(); _window.Activate(); });

            Ui(() => LoomView.PowerSaving = true);
            Tells("the app can say that power is saved", "saving true");
            Ui(() => LoomView.PowerSaving = false);
            Tells("and that it isn't", "saving false");
            Ui(() => LoomView.PowerSaving = null);

            if (Environment.UserName == "WDAGUtilityAccount")
            {
                Contrast(true);
                Tells("strong contrast reaches an open page", "contrast true");
                Contrast(false);
                Tells("and its end does too", "contrast false");
            }

            Ui(() => { page.Close(); other.Close(); _row.Children.Clear(); });
        }

        private static unsafe void Contrast(bool on)
        {
            var contrast = new HighContrast { Size = (uint)sizeof(HighContrast), Flags = on ? 1u : 0 };
            SystemParametersInfo(0x43, contrast.Size, (nint)(&contrast), 2);
        }

        private struct HighContrast
        {
            public uint Size;
            public uint Flags;
            public nint Scheme;
        }
    }
}
