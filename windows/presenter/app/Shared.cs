using System;
using System.Collections.Generic;
using System.Threading;
using Loom.Views;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Loom
{
    internal sealed partial class Check
    {
        public void Shared()
        {
            var page = Ui(() => LoomPage.Compile("Pages/shared.loom"));
            var localize = LoomView.Localize;
            LoomPresenter first = null, second = null;
            TestView left = null, right = null;
            Grid side = null;

            string Shows(LoomPresenter presenter) => Ui(() =>
            {
                FrameworkElementAutomationPeer.CreatePeerForElement(presenter.Element).GetChildren();
                return string.Join(" | ", Says(presenter.Handle));
            });

            void Put(LoomPresenter presenter, int column)
            {
                Grid.SetColumn(presenter.Element, column);
                side.Children.Add(presenter.Element);
                presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
            }

            Ui(() =>
            {
                _window.Hide();
                side = new Grid { ColumnDefinitions = { new ColumnDefinition(), new ColumnDefinition() } };
                _window.Put(side);
                (first, second) = (new LoomPresenter(_window.Loom), new LoomPresenter(_window.Loom));
                Put(first, 0);
                Put(second, 1);
                (left, right) = (new TestView(page, null), new TestView(page, null));
                first.Open(left);
                second.Open(right);
            });
            Right("two pages of a window share its root", Ui(() => left.Engine.Root == right.Engine.Root && left.Engine.Port != right.Engine.Port), "they don't");
            Ui(() => { left.Give("name", "one"); right.Give("name", "two"); });
            Right("and each shows its own values", Comes(() => Shows(first).Contains("name one") && Shows(second).Contains("name two")), $"{Shows(first)} and {Shows(second)}");
            Shot("shared");

            Ui(() => { second.Element.Width = 0; second.Open(right = new TestView(page, null)); });
            Thread.Sleep(300);
            Ui(() => left.Give("name", "alone"));
            Right("a page without a size doesn't stop the other", Comes(() => Shows(first).Contains("name alone")), Shows(first));
            Ui(() => { right.Give("name", "sized"); second.Element.ClearValue(FrameworkElement.WidthProperty); });
            Right("and shows once it has one", Comes(() => Shows(second).Contains("name sized")), Shows(second));

            var asked = 0;
            Action inside = null;
            LoomView.Localize = (key, count) => { asked++; Interlocked.Exchange(ref inside, null)?.Invoke(); return $"{key} {asked}"; };
            Ui(() =>
            {
                inside = () => { left.Give("name", "kept"); left.Give("name", "kept later"); right.Give("told", "from the left"); };
                left.Give("on", true);
            });
            Right("values given inside a call of the engine's arrive, in order", Comes(() => Shows(first).Contains("name kept later") && Shows(second).Contains("told from the left")), $"{Shows(first)} and {Shows(second)}");
            Right("and the call had its answer", Shows(first).Contains("shared.words 1"), Shows(first));

            string refused = null, posted = null;
            bool wasOpen = true;
            Ui(() =>
            {
                LoomView.Localize = (key, count) => key;
                left.LocaleChanged();
                LoomView.Localize = (key, count) => { Interlocked.Exchange(ref inside, null)?.Invoke(); return key; };
                left.LocaleChanged();
                inside = () =>
                {
                    second.Close();
                    wasOpen = right.IsOpen || second.View != null;
                    refused = Refusal(() => second.Open(new TestView(page, null)));
                    DispatcherQueue.GetForCurrentThread().TryEnqueue(() => posted = Refusal(() => second.Open(right = new TestView(page, null))) ?? "opened");
                };
                left.Give("name", "closes the other");
            });
            Right("a page closed inside a call of the engine's is closed at once", Comes(() => Ui(() => inside == null)) && !wasOpen, $"it's open, asked: {inside == null}");
            Right("a page can't open there, and the error says what to do", refused?.Contains("TryEnqueue") == true, refused);
            Right("and the other page goes on", Comes(() => Shows(first).Contains("name closes the other")), Shows(first));
            Right("and it opens when that is posted right there", Comes(() => Ui(() => posted != null)) && posted == "opened" && Comes(() => Shows(second).Contains("name none")), posted);

            Ui(() => { left.Give("told", "typed"); first.ScrollTo(440); });
            Right("a page scrolls", Comes(() => Ui(() => Math.Abs(first.ScrollPosition - 440) < 1)), $"{Ui(() => first.ScrollPosition)}");
            System.Drawing.Color Mark() => Pixels(30, 13, 30, 13)[0];
            Right("a mark is blue", Comes(() => Blue(Mark())), Mark().ToString());
            Ui(() => side.Children.Remove(first.Element));
            Thread.Sleep(200);
            Ui(() => left.Give("far", true));
            Ui(() => { for (int i = 0; i < 5; i++) left.Give("name", $"hidden {i}"); right.Give("name", "seen"); });
            Right("the other page goes on while one is out of the window", Comes(() => Shows(second).Contains("name seen")), Shows(second));
            Ui(() => side.Children.Add(first.Element));
            Right("a page that comes back shows what it was given", Comes(() => Shows(first).Contains("name hidden 4") && Shows(first).Contains("typed")), Shows(first));
            Right("where it was scrolled", Ui(() => Math.Abs(first.ScrollPosition - 440) < 1), $"{Ui(() => first.ScrollPosition)}");
            Right("and what changed meanwhile is there at once", Comes(() => Mark() is { R: > 250, B: < 5 }), Mark().ToString());
            Ui(() => left.Give("far", false));
            Thread.Sleep(500);
            Right("where a change that is seen takes its time", Mark() is { R: > 100, B: > 0 }, Mark().ToString());
            Shot("shared-back");

            var failures = new List<string>();
            var ended = Ui(() =>
            {
                right.UpdateFailed += failures.Add;
                var root = left.Engine.Root;
                left.Engine.EndRoot();
                first.Open(left = new TestView(page, null));
                left.Give("name", "new");
                return root;
            });
            Right("a page opens after the window's root has ended", Comes(() => Shows(first).Contains("name new")) && Ui(() => left.Engine.Root != ended), Shows(first));
            Right("the other page is told once", Comes(() => Ui(() => failures.Count > 0)) && Ui(() => failures.Count == 1), Ui(() => string.Join(" | ", failures)));
            Ui(() => { second.Open(right = new TestView(page, null)); right.Give("name", "new too"); });
            Right("and opens again beside the first", Comes(() => Shows(second).Contains("name new too")) && Ui(() => left.Engine.Root == right.Engine.Root), Shows(second));

            Ui(() => { first.Close(); second.Close(); side.Children.Clear(); });
            LoomView.Localize = localize;

            var late = Ui(() =>
            {
                var libraries = new LoomLibraries();
                var presenter = new LoomPresenter(new LoomWindow(libraries));
                var none = Refusal(() => presenter.Open(new LibraryLoom(new LibraryViewModel())));
                Refusal(() => libraries.Implement("people.greet", arguments => "late"));
                return (None: none, Told: Refusal(() => presenter.Open(new LibraryLoom(new LibraryViewModel()))), Own: Refusal(() => new LoomPresenter().Open(new TestView(page, null))));
            });
            Right("a page whose functions are missing doesn't open", late.None?.Contains("people.") == true, late.None);
            Right("and the error tells of one that came too late", late.Told?.Contains("only after the first page") == true, late.Told);
            Right("a presenter without a window has one of its own", late.Own == null, late.Own);
        }

        private static string Refusal(Action act)
        {
            try
            {
                act();
                return null;
            }
            catch (InvalidOperationException error)
            {
                return error.Message;
            }
        }
    }
}
