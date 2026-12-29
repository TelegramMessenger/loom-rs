using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    internal sealed partial class Check
    {
        private static double Drawn(LoomPresenter presenter)
        {
            var root = ElementCompositionPreview.GetElementChildVisual(presenter.Element.Children[0]) as ContainerVisual;
            return root?.Children.FirstOrDefault()?.Size.Y ?? 0;
        }

        private static bool Fits(LoomPresenter presenter) => Math.Abs(Drawn(presenter) - presenter.Element.ActualHeight) < 1;

        public void Fitting()
        {
            const int Several = 12;
            var (page, around) = Ui(() => (LoomPage.Compile("Pages/fitting.loom"), LoomPage.Compile("Pages/around.loom")));
            var pages = new List<(LoomPresenter Presenter, TestView View)>();
            var late = new List<string>();
            var (frames, layouts) = (0, 0);
            StackPanel stack = null;

            void Watched(object sender, object e)
            {
                frames++;
                foreach (var (presenter, _) in pages.Where(x => !Fits(x.Presenter)))
                {
                    late.Add($"{frames}: {Drawn(presenter)} drawn, {presenter.Element.ActualHeight} high");
                }
            }

            void Add()
            {
                var presenter = new LoomPresenter(_window.Loom);
                presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                var view = new TestView(page, null);
                presenter.Open(view);
                pages.Add((presenter, view));
                stack.Children.Add(presenter.Element);
            }

            void InTime(string what, Action act)
            {
                Ui(() => { late.Clear(); act(); });
                Thread.Sleep(300);
                Right(what, Ui(() => late.Count == 0 && pages.All(x => Fits(x.Presenter) && x.Presenter.Element.ActualHeight > 0)),
                    Ui(() => $"late in {string.Join(" | ", late.Take(6))}; at the end {string.Join(" | ", pages.Select(x => $"{Drawn(x.Presenter)} of {x.Presenter.Element.ActualHeight}"))}"));
            }

            void Rests(string what)
            {
                var before = Ui(() => layouts);
                Thread.Sleep(500);
                var after = Ui(() => layouts);
                Right(what, after == before, $"{after - before} layouts in half a second");
            }

            Ui(() =>
            {
                _window.Hide();
                stack = new StackPanel { Width = 300, HorizontalAlignment = HorizontalAlignment.Left };
                _window.Put(stack);
                stack.LayoutUpdated += (sender, e) => layouts++;
                CompositionTarget.Rendering += Watched;
            });
            InTime("a page's first picture has its items and its height", Add);
            InTime("a change of the page's comes with its height", () => pages[0].View.Give("rows", 6));
            InTime("so does one that XAML lays out first", () => { pages[0].View.Give("rows", 9); pages[0].Presenter.Element.InvalidateMeasure(); });
            InTime("and another width", () => stack.Width = 160);
            InTime("and both at once", () => { pages[0].View.Give("rows", 2); stack.Width = 340; });

            var measured = Ui(() =>
            {
                var presenter = pages[0].Presenter;
                var said = new List<bool>();
                foreach (var rows in new[] { 4, 7 })
                {
                    var before = presenter.Element.ActualHeight;
                    pages[0].View.Give("rows", rows);
                    presenter.Element.InvalidateMeasure();
                    _window.Root.UpdateLayout();
                    said.Add(presenter.Element.ActualHeight > before && Fits(presenter));
                }

                return said;
            });
            Right("a layout that the app asks for has the height at once", measured.All(x => x), string.Join(", ", measured));

            InTime("several pages come together", () => { for (int i = pages.Count; i < Several; i++) Add(); });
            InTime("and change together", () => { for (int i = 0; i < pages.Count; i++) pages[i].View.Give("rows", i + 1); });
            InTime("and turn together", () => stack.Width = 200);
            Rests("then nothing is laid out any more");

            var full = Ui(() => pages[0].Presenter.Element.ActualHeight);
            Ui(() => pages[0].View.Give("shown", false));
            Right("a page that becomes empty has no height", Comes(() => Ui(() => pages[0].Presenter.Element.ActualHeight == 0 && Fits(pages[0].Presenter))), $"{Ui(() => pages[0].Presenter.Element.ActualHeight)}");
            Rests("and rests while it is empty");
            Ui(() => pages[0].View.Give("shown", true));
            Right("and has the same as before once it has items again", Comes(() => Ui(() => pages[0].Presenter.Element.ActualHeight == full && Fits(pages[0].Presenter))), $"{Ui(() => pages[0].Presenter.Element.ActualHeight)} of {full}");

            Ui(() => pages[0].Presenter.Element.MinWidth = 260);
            Thread.Sleep(300);
            Rests("nor for a page that is arranged wider than it was measured");
            Ui(() => pages[0].Presenter.Element.ClearValue(FrameworkElement.MinWidthProperty));

            const int Most = 40;
            var grown = 0;
            void Grows(object sender, SizeChangedEventArgs e)
            {
                if (grown < Most)
                {
                    pages[0].View.Give("rows", ++grown);
                    pages[0].Presenter.Element.InvalidateMeasure();
                }
            }

            Ui(() => { pages[0].Presenter.Element.SizeChanged += Grows; pages[0].View.Give("rows", 0); });
            Right("a page that grows whenever its size changes gets there", Comes(() => Ui(() => grown == Most && Fits(pages[0].Presenter))), $"{Ui(() => grown)} of {Most}");
            Rests("and rests then");
            Ui(() =>
            {
                CompositionTarget.Rendering -= Watched;
                pages.ForEach(x => x.Presenter.Dispose());
                pages.Clear();
                stack.Children.Clear();
            });

            Nested nested = null;
            LoomPresenter outer = null;
            Ui(() =>
            {
                nested = new Nested(page);
                outer = new LoomPresenter(_window.Loom);
                outer.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                outer.Open(nested.Around = new TestView(around, nested));
                stack.Children.Add(outer.Element);
            });
            bool Holds() => nested.Page != null && nested.Page.Element.ActualHeight > 0 && Fits(outer) && Fits(nested.Page) && Math.Abs(outer.Element.ActualHeight - nested.Page.Element.ActualHeight - 40) < 1;
            string Heights() => Ui(() => $"{Drawn(outer)} of {outer.Element.ActualHeight} around {(nested.Page == null ? "nothing" : $"{Drawn(nested.Page)} of {nested.Page.Element.ActualHeight}")}");
            Right("a page measures another one inside it", Comes(() => Ui(Holds)), Heights());
            Right("which has the same window", Ui(() => nested.Page.View is TestView inner && inner.Engine.Root == nested.Around.Engine.Root), "it hasn't");
            Ui(() => nested.Rows(8));
            Right("and grows with it", Comes(() => Ui(() => Holds() && nested.Page.Element.ActualHeight > 200)), Heights());
            Shot("fitting");
            var asked = Ui(() => nested.Asked);
            Rests("and rests");
            Right("without being asked again", Ui(() => nested.Asked) == asked, $"{Ui(() => nested.Asked) - asked} times");
            Ui(() => outer.Dispose());

            var (whole, plain) = Ui(() => (Wished(page, new LoomTextSize(120, 40) { Baseline = 15, LastBaseline = 35, Lines = 2, LineEnd = 64 }), Wished(page, new LoomTextSize(30, 20))));
            Right("the engine gets all of a text's size that the app gives", whole == "120 x 40, 15 and 35, 2 lines to 64", whole);
            Right("and none of it for what has no text", plain == "30 x 20, 0 and 0, 0 lines to 0", plain);
            LongLists();
        }

        private void LongLists()
        {
            const int Closed = 5;
            var page = Ui(() => LoomPage.Compile("Pages/long.loom"));
            var (fits, sized) = (new LoomPresenter[2], (LoomPresenter)null);
            StackPanel stack = null;
            var updates = 0;
            LoomPresenter Made(TestView view, Panel into)
            {
                var presenter = new LoomPresenter(_window.Loom);
                presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                presenter.Open(view);
                into.Children.Add(presenter.Element);
                return presenter;
            }

            double Window() => _window.Root.XamlRoot.Size.Height;
            string Heights() => Ui(() => $"{string.Join(" and ", fits.Select(x => $"{Drawn(x)} of {x.Element.ActualHeight}"))} in a window of {Window()}");
            void Are(string what, Func<double> first, Func<double> second) => Right(what,
                Comes(() => Ui(() => fits.All(Fits) && Math.Abs(fits[0].Element.ActualHeight - first()) < 1 && Math.Abs(fits[1].Element.ActualHeight - second()) < 1)), Heights());

            Ui(() =>
            {
                _window.Resize(700, 700);
                stack = new StackPanel { Width = 300, HorizontalAlignment = HorizontalAlignment.Left };
                _window.Put(stack);
                fits[0] = Made(new TestView(page, null), stack);
                fits[1] = Made(new TestView(page, null), stack);
            });
            Are("a short list in a page without a height is as high as its rows", () => 60, () => 60);
            Ui(() => ((TestView)fits[0].View).Give("rows", 5000));
            Are("a long one is as high as the window", Window, () => 60);
            Ui(() => ((TestView)fits[1].View).Give("rows", 5000));
            Are("and so is another", Window, Window);
            var before = Ui(Window);
            Ui(() => _window.Resize(700, 500));
            Right("the window gets lower", Comes(() => Ui(Window) < before - 100), $"{Ui(Window)}, and {before} before");
            Are("and both lists with it", Window, Window);
            Ui(() => _window.Resize(700, 800));
            Right("the window gets higher", Comes(() => Ui(Window) > before), $"{Ui(Window)}, and {before} before");
            Are("and both lists with it again", Window, Window);
            Ui(() => fits[1].Largest = new Windows.Foundation.Size(0, 200));
            Are("the app limits one of them", Window, () => 200);
            Ui(() => { fits[1].Close(); fits[1].Open(new TestView(page, null)); ((TestView)fits[1].View).Give("rows", 5000); });
            Are("also for the page that it opens there next", Window, () => 200);
            Ui(() => fits[1].Largest = default);
            Are("and takes the limit back", Window, Window);
            Right("a limit below zero is refused", Ui(() =>
            {
                try
                {
                    fits[1].Largest = new Windows.Foundation.Size(0, double.NaN);
                    return false;
                }
                catch (ArgumentException)
                {
                    return true;
                }
            }), "it isn't");

            var ages = new List<WeakReference>();
            Ui(() =>
            {
                fits[0].Dispose();
                fits[1].Dispose();
                stack.Children.Clear();
                stack.Height = 200;
                var place = new Grid { Height = 200 };
                stack.Children.Add(place);
                sized = Made(new TestView(page, null) { Starting = view => updates++ }, place);
                ((TestView)sized.View).Give("rows", 5000);
            });
            Thread.Sleep(500);
            var updated = Ui(() => updates);
            for (int i = 0; i < 10; i++)
            {
                Ui(() => _window.Resize(700, 500 + i * 20));
                Thread.Sleep(50);
            }

            Right("a page with a height of its own does nothing for the window's", Ui(() => updates) == updated && updated > 0, $"{Ui(() => updates) - updated} updates after {updated}");
            Ui(() => { sized.Dispose(); stack.Children.Clear(); });

            for (int i = 0; i < Closed; i++)
            {
                Ui(() =>
                {
                    var presenter = Made(new TestView(page, null), stack);
                    ((TestView)presenter.View).Give("rows", 5000);
                    ages.Add(new WeakReference(presenter));
                });
                Thread.Sleep(50);
                Ui(() => _window.Resize(700, 500 + i * 20));
                Thread.Sleep(100);
                Ui(() => { ((LoomPresenter)ages[^1].Target).Dispose(); stack.Children.Clear(); });
            }

            Right("closed pages are freed", Comes(() =>
            {
                Ui(() => { GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect(); });
                return ages.Count(x => x.IsAlive) <= 1;
            }), $"{ages.Count(x => x.IsAlive)} of {Closed} live");
        }

        private unsafe string Wished(LoomPage page, LoomTextSize wishes)
        {
            using var presenter = new LoomPresenter(_window.Loom);
            var view = new TestView(page, new Wishing(wishes));
            presenter.Open(view);
            var handle = GCHandle.Alloc(view);
            LoomApp app;
            LoomPresenterAssets assets;
            LoomView.Answer(&app, &assets);
            var caller = new LoomCaller { Tag = (ulong)GCHandle.ToIntPtr(handle) };
            LoomMeasure what;
            LoomTextSize size;
            new Span<byte>(&what, sizeof(LoomMeasure)).Clear();
            new Span<byte>(&size, sizeof(LoomTextSize)).Fill(0xff);
            var answers = ((delegate* unmanaged[Cdecl]<void*, LoomCaller*, LoomMeasure*, LoomTextSize*, byte>)app.Measure)(null, &caller, &what, &size);
            handle.Free();
            return answers == 0 ? "no answer" : $"{size.Width} x {size.Height}, {size.Baseline} and {size.LastBaseline}, {size.Lines} lines to {size.LineEnd}";
        }

        private sealed unsafe class Wishing(LoomTextSize wishes) : ILoomContents
        {
            public nint Make(LoomView view, LoomItem* item) => 0;

            public bool Change(LoomView view, LoomItem* item) => true;

            public void Drop(LoomView view, ulong item)
            {
            }

            public void Playable(LoomView view, ulong item, bool playable)
            {
            }

            public bool Measure(LoomMeasure* what, out LoomTextSize size)
            {
                size = wishes;
                return true;
            }
        }

        private sealed unsafe class Nested(LoomPage page) : ILoomContents
        {
            private readonly Grid _place = new();
            private ulong _item;

            public LoomPresenter Page { get; private set; }

            public TestView Around { get; set; }

            public int Asked { get; private set; }

            public void Rows(int count)
            {
                ((TestView)Page.View).Give("rows", count);
                Page.Element.InvalidateMeasure();
                Around.SizeChanged(_item);
            }

            public nint Make(LoomView view, LoomItem* item)
            {
                _item = item->Id;
                return LoomView.ToNative(_place);
            }

            public bool Change(LoomView view, LoomItem* item) => true;

            public void Drop(LoomView view, ulong item)
            {
            }

            public void Playable(LoomView view, ulong item, bool playable)
            {
            }

            public bool Measure(LoomMeasure* what, out LoomTextSize size)
            {
                size = default;
                if (what->Kind != LoomItemKind.Content)
                {
                    return false;
                }

                Asked++;
                if (Page == null)
                {
                    Page = new LoomPresenter();
                    Page.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                    Page.Open(new TestView(page, null));
                    _place.Children.Add(Page.Element);
                }

                Page.Element.Measure(new Windows.Foundation.Size(what->MaxWidth, double.PositiveInfinity));
                size = new LoomTextSize(Page.Element.DesiredSize.Width, Page.Element.DesiredSize.Height);
                return true;
            }
        }
    }
}
