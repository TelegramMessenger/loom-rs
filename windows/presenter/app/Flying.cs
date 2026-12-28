using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    internal sealed partial class Check
    {
        private readonly record struct Seen(double X, double Y, double Width, double Height, double Filled)
        {
            public bool IsWhole => Math.Abs(Width - 40) < 3 && Math.Abs(Height - 40) < 3 && Filled > 0.9;

            public bool IsAt((double X, double Y) place) => Math.Abs(X - place.X) < 2 && Math.Abs(Y - place.Y) < 2;

            public override string ToString() => Width == 0 ? "nothing" : $"{X:0},{Y:0}{(IsWhole ? "" : $" {Width:0}x{Height:0} {Filled:0.00}")}";
        }

        private Seen Red()
        {
            var (a, b) = _input.Screen(_left, 0);
            var (c, d) = _input.Screen(_left + 430, 400);
            using var bitmap = new Bitmap(c - a, d - b, PixelFormat.Format32bppRgb);
            using (var graphics = Graphics.FromImage(bitmap))
            {
                graphics.CopyFromScreen(a, b, 0, 0, bitmap.Size);
            }

            var data = bitmap.LockBits(new Rectangle(default, bitmap.Size), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
            var pixels = new int[data.Stride / 4 * data.Height];
            Marshal.Copy(data.Scan0, pixels, 0, pixels.Length);
            bitmap.UnlockBits(data);
            var (left, top, right, bottom, count) = (int.MaxValue, int.MaxValue, -1, -1, 0);
            for (int i = 0; i < pixels.Length; i++)
            {
                if ((pixels[i] >> 16 & 255) > 200 && (pixels[i] >> 8 & 255) < 60 && (pixels[i] & 255) < 60)
                {
                    var (x, y) = (i % (data.Stride / 4), i / (data.Stride / 4));
                    (left, top, right, bottom, count) = (Math.Min(left, x), Math.Min(top, y), Math.Max(right, x + 1), Math.Max(bottom, y + 1), count + 1);
                }
            }

            var scale = _input.Scale;
            return count == 0 ? default : new Seen(left / scale, top / scale, (right - left) / scale, (bottom - top) / scale, count / (double)((right - left) * (bottom - top)));
        }

        private List<Seen> Film(Action act, double seconds = 1.8)
        {
            Ui(act);
            var film = new List<Seen>();
            for (var watch = Stopwatch.StartNew(); watch.Elapsed.TotalSeconds < seconds;)
            {
                film.Add(Red());
            }

            return film;
        }

        private void Flies(string what, List<Seen> film, (double X, double Y) from, (double X, double Y) to)
        {
            var way = Math.Sqrt(Math.Pow(to.X - from.X, 2) + Math.Pow(to.Y - from.Y, 2));
            double Along(Seen seen) => ((seen.X - from.X) * (to.X - from.X) + (seen.Y - from.Y) * (to.Y - from.Y)) / way / way;
            var between = film.Where(x => x.Width > 0 && !x.IsAt(from) && !x.IsAt(to)).ToList();
            var right = between.Count > 4 && film.All(x => x.IsWhole) && Along(between[0]) < 0.3 && film[^1].IsAt(to) && between.All(x => Along(x) is > -0.02 and < 1.02);
            Right(what, right, Told(film));
        }

        private void Comes(string what, List<Seen> film, (double X, double Y) to, (double X, double Y)? from = null) =>
            Right(what, film[^1].IsAt(to) && film[^1].IsWhole && film.All(x => x.Width == 0 || x.IsAt(to) || (from is { } old && x.IsAt(old))), Told(film));

        private static string Told(List<Seen> film) => $"{film.Count} pictures: {string.Join(" ", film.Where((x, i) => i < 6 || i % Math.Max(1, film.Count / 12) == 0 || i == film.Count - 1))}";

        public void Flying()
        {
            var page = Ui(() => LoomPage.Compile("Pages/flying.loom"));
            Grid place = null;

            (LoomPresenter Presenter, TestView View) Page(bool on, int down)
            {
                var presenter = new LoomPresenter(_window.Loom);
                presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                var view = new TestView(page, null);
                presenter.Open(view);
                view.Give("on", on);
                view.Give("down", down);
                return (presenter, view);
            }

            Grid Around(FrameworkElement element, double x, double y, double width, double height, byte gray = 255) => new()
            {
                Children = { element },
                Width = width,
                Height = height,
                Margin = new Thickness(x, y, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Top,
                Background = new SolidColorBrush(Microsoft.UI.ColorHelper.FromArgb(255, gray, gray, gray))
            };

            Border Rounded(FrameworkElement element, double x) => new()
            {
                Child = element,
                CornerRadius = new CornerRadius(8),
                Margin = new Thickness(x, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Top
            };

            void Set(params UIElement[] children)
            {
                place.Children.Clear();
                foreach (var one in children)
                {
                    place.Children.Add(one);
                }
            }

            void Settled() => Thread.Sleep(1500);

            Ui(() =>
            {
                _window.Hide();
                _window.Put(place = new Grid());
            });

            (LoomPresenter Presenter, TestView View) one = default, two = default;
            Grid left = null, right = null;
            Ui(() =>
            {
                (one, two) = (Page(true, 20), Page(false, 200));
                Set(left = Around(one.Presenter.Element, 0, 0, 210, 400), right = Around(two.Presenter.Element, 210, 0, 200, 400, 220));
            });
            Settled();
            Flies("an item flies from one page to the next", Film(() => { one.View.Give("on", false); two.View.Give("on", true); }), (0, 20), (210, 200));
            Ui(() => { one.View.Give("on", true); two.View.Give("on", false); });
            Thread.Sleep(300);
            Right("the page that it flies to is raised over the one after it", Ui(() => Canvas.GetZIndex(left)) == 1, $"{Ui(() => Canvas.GetZIndex(left))}");
            Thread.Sleep(1500);
            Right("and is back in its place then", Ui(() => left.ReadLocalValue(Canvas.ZIndexProperty) == DependencyProperty.UnsetValue), $"{Ui(() => Canvas.GetZIndex(left))}");
            Ui(() => { one.View.Give("on", false); two.View.Give("on", true); });
            Thread.Sleep(1600);
            Flies("an item flies over the page that it leaves", Film(() => { one.View.Give("on", true); two.View.Give("on", false); }), (210, 200), (0, 20));

            foreach (var how in new[] { "taken out", "closed", "closed and taken out" })
            {
                Ui(() =>
                {
                    one = Page(true, 60);
                    Set(left = Around(one.Presenter.Element, 10, 0, 200, 300));
                });
                Settled();
                Flies($"an item flies from a page that is {how} to one that is put in", Film(() =>
                {
                    if (how.StartsWith("closed")) one.Presenter.Close();
                    if (how.EndsWith("out")) place.Children.Remove(left);
                    two = Page(true, 240);
                    place.Children.Add(Around(two.Presenter.Element, 230, 0, 200, 400));
                }), (10, 60), (230, 240));
            }

            Ui(() => { one = Page(true, 20); Set(Around(one.Presenter.Element, 100, 0, 200, 400)); });
            Settled();
            Flies("an item flies to the next page of the same element", Film(() =>
            {
                one.Presenter.Open(one.View = new TestView(page, null));
                one.View.Give("on", true);
                one.View.Give("down", 300);
            }), (100, 20), (100, 300));

            ContentControl content = null;
            Ui(() =>
            {
                one = Page(true, 20);
                Set(content = new ContentControl { Content = one.Presenter.Element, HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch });
            });
            Settled();
            Flies("an item flies when a page takes the place of another", Film(() => { two = Page(true, 300); content.Content = two.Presenter.Element; }), (0, 20), (0, 300));

            foreach (var kind in new[] { "ScrollViewer", "ScrollView" })
            {
                Ui(() =>
                {
                    (one, two) = (Page(true, 20), Page(false, 200));
                    FrameworkElement scroller = kind == "ScrollViewer" ? new ScrollViewer { Content = one.Presenter.Element } : new ScrollView { Content = one.Presenter.Element };
                    Set(left = Around(scroller, 0, 0, 210, 400), Around(two.Presenter.Element, 210, 0, 200, 400, 220));
                });
                Settled();
                Comes($"nothing flies out of a {kind}", Film(() => { one.View.Give("on", false); two.View.Give("on", true); }), (210, 200), (0, 20));
                Comes("nor into one", Film(() => { one.View.Give("on", true); two.View.Give("on", false); }), (0, 20), (210, 200));
                Comes("nor out of one that is taken out", Film(() => { place.Children.Remove(left); two.View.Give("on", true); }), (210, 200), (0, 20));
            }

            Ui(() =>
            {
                one = Page(true, 20);
                var frame = Around(one.Presenter.Element, 20, 0, 300, 400);
                frame.CornerRadius = new CornerRadius(8, 0, 0, 0);
                Set(left = frame);
            });
            Settled();
            Flies("an item flies inside a round frame that holds both pages", Film(() => { left.Children.Clear(); two = Page(true, 300); left.Children.Add(two.Presenter.Element); }), (20, 20), (20, 300));

            Ui(() => { (one, two) = (Page(true, 20), Page(false, 200)); Set(left = Around(one.Presenter.Element, 0, 0, 210, 400), Rounded(Around(two.Presenter.Element, 0, 0, 200, 400, 220), 210)); });
            Settled();
            Comes("nothing flies into a round Border, which would cut it", Film(() => { one.View.Give("on", false); two.View.Give("on", true); }), (210, 200), (0, 20));

            Ui(() => { one = Page(true, 20); two = Page(false, 0); Set(left = Around(one.Presenter.Element, 0, 0, 200, 400), Around(two.Presenter.Element, 230, 0, 200, 400)); });
            Settled();
            Ui(() => place.Children.Remove(left));
            Settled();
            Comes("nothing flies from a page that went before", Film(() => { two.View.Give("down", 100); two.View.Give("on", true); }), (230, 100));
            Ui(() => { one = Page(true, 20); Set(left = Around(one.Presenter.Element, 0, 0, 200, 400)); });
            Settled();
            Ui(() => place.Children.Remove(left));
            Settled();
            Comes("nor when it was the last of its window", Film(() => { two = Page(true, 100); Set(Around(two.Presenter.Element, 230, 0, 200, 400)); }), (230, 100));
            Ui(() => { one = Page(true, 20); Set(left = Around(one.Presenter.Element, 0, 0, 200, 400)); });
            Settled();
            Ui(() => { one.Presenter.Close(); Set(); });
            Settled();
            Comes("nor when that was closed", Film(() => { two = Page(true, 100); Set(Around(two.Presenter.Element, 230, 0, 200, 400)); }), (230, 100));

            Ui(() => { one = Page(true, 20); two = Page(false, 0); Set(left = Around(one.Presenter.Element, 0, 0, 200, 400), right = Around(two.Presenter.Element, 230, 0, 200, 400)); });
            Settled();
            var moved = Film(() => { left.Children.Clear(); right.Children.Add(one.Presenter.Element); });
            Right("a page that XAML moves is there at once", moved.All(x => x.IsWhole) && moved[^1].IsAt((230, 20)) && moved.All(x => x.IsAt((0, 20)) || x.IsAt((230, 20))), Told(moved));

            Ui(() =>
            {
                (one, two) = (Page(true, 20), Page(false, 200));
                Set(left = Around(one.Presenter.Element, 0, 0, 210, 400), right = Around(two.Presenter.Element, 210, 0, 200, 400, 220));
                left.FlowDirection = right.FlowDirection = FlowDirection.RightToLeft;
            });
            Settled();
            Flies("an item flies the same way in a window from right to left", Film(() => { one.View.Give("on", false); two.View.Give("on", true); }), (170, 20), (370, 200));
            Shot("flying");
            Ui(() => Set());
        }
    }
}
