using System;
using System.Threading;
using System.Threading.Tasks;

namespace Loom.Views
{
    internal static class LibraryCheck
    {
        public static async Task RunAsync(MainWindow window, Action<string, bool, string> right)
        {
            var model = new LibraryViewModel();
            var libraries = new LoomLibraries();
            string noted = null;
            LoomPresenter presenter = null;
            Action<string> note = text => noted = text;
            Action<LoomCall> wait = null;
            LoomCall finding = null;
            var waitCancelled = false;
            var ended = 0;
            Action<LoomArgument> pushed = null;

            libraries.Implement("people.greet", arguments => "Hello, " + arguments[0].ToText());
            libraries.ImplementAction("people.note", (arguments, call) => note(arguments[0].ToText()));
            libraries.ImplementAsync("people.find", (arguments, call) => finding = call);
            libraries.ImplementAsync("people.wait", (arguments, call) => wait(call));
            libraries.ImplementSource("people.ticks", (arguments, call, push) =>
            {
                var start = arguments[0].ToInt64();
                push(start);
                pushed = push;
                return () => ended++;
            });

            wait = call => call.OnCancel(() => waitCancelled = true);
            window.Use(libraries);
            presenter = window.Presenter;
            var view = new LibraryLoom(model);
            presenter.Open(view);
            string refused = null;
            try
            {
                libraries.Implement("people.greet", arguments => "late");
            }
            catch (InvalidOperationException error)
            {
                refused = error.Message;
            }

            right("a function after the first page is refused", refused?.Contains("people.greet") == true, refused);

            async Task Says(string what, Action act, string expected)
            {
                act();
                await Task.Delay(200);
                view.Tell();
                await Task.Delay(200);
                right(what, model.Heard == expected, model.Heard);
            }

            await Says("a source's first value and the app's formats reach the page", () => { },
                "Hello, Ann 10   1,234.5 1.5 MB 1:05");
            await Says("a value pushed from another thread arrives on the UI thread", () => new Thread(() => pushed(11)).Start(),
                "Hello, Ann 11   1,234.5 1.5 MB 1:05");
            view.Note("hi");
            await Task.Delay(200);
            right("an action reaches the app", noted == "hi", noted);

            view.Search("Bo");
            await Task.Delay(200);
            right("an await reaches the app", finding is { Id: not 0 }, "it doesn't");
            await Says("an await is answered from another thread", () => new Thread(() => finding.Reply("Bo Smith")).Start(),
                "Hello, Ann 11 Bo Smith  1,234.5 1.5 MB 1:05");
            view.Search("Cy");
            await Task.Delay(200);
            await Says("and fails into the page's catch", () => finding.Fail("no Cy"),
                "Hello, Ann 11 Bo Smith no Cy 1,234.5 1.5 MB 1:05");

            var old = pushed;
            await Says("new arguments subscribe again", () => view.Restart(20),
                "Hello, Ann 20 Bo Smith no Cy 1,234.5 1.5 MB 1:05");
            right("and end the old subscription", ended == 1, $"{ended}");
            await Says("a value for the old one is dropped", () => old(99),
                "Hello, Ann 20 Bo Smith no Cy 1,234.5 1.5 MB 1:05");

            view.Hang();
            view.Search("Di");
            await Task.Delay(200);
            var late = finding;
            presenter.Close();
            right("closing ends the sources", ended == 2, $"{ended}");
            right("and cancels the awaits", waitCancelled && late.IsCancelled, "it doesn't");
            late.Reply("too late");
            pushed(30);
            await Task.Delay(200);
            right("an answer after closing is dropped", !view.IsOpen, "the view is open");

            note = text => presenter.Close();
            view = new LibraryLoom(model);
            presenter.Open(view);
            view.Note("close");
            await Task.Delay(200);
            right("an action closes its own page", !view.IsOpen, "the view is open");

            wait = call => call.OnCancel(presenter.Close);
            view = new LibraryLoom(model);
            presenter.Open(view);
            view.Hang();
            await Task.Delay(200);
            finding.Reply("enough");
            await Task.Delay(200);
            right("a cancelled await closes its own page", !view.IsOpen, "the view is open");

            note = text => presenter.Open(view);
            view = new LibraryLoom(model);
            presenter.Open(view);
            view.Note("open");
            await Says("an action opens its own page again", () => { }, "Hello, Ann 10   1,234.5 1.5 MB 1:05");
            presenter.Close();
        }
    }
}
