using System;
using System.Threading.Tasks;

namespace Loom.Views
{
    internal static class KindsCheck
    {
        public static async Task RunAsync(LoomPresenter presenter, Action<string, bool, string> right)
        {
            var model = new KindsViewModel();
            var view = new KindsLoom(model);
            presenter.Open(view);

            async Task Says(string what, Action act, string expected)
            {
                act();
                await Task.Delay(200);
                view.Tell();
                await Task.Delay(200);
                right(what, model.Heard == expected, model.Heard);
            }

            await Says("every kind of value reaches the page and comes back", () => { },
                "Ann \"é\" 😀 none -3 1.5 4 secret 0.75 3 two 2.5 Bo 33 topLevel Rome 3 true 2 100 | Secret 4 0.75 none");
            await Says("a property that isn't said to have changed stays", () => model.Count = 5,
                "Ann \"é\" 😀 none -3 1.5 4 secret 0.75 3 two 2.5 Bo 33 topLevel Rome 3 true 2 100 | Secret 4 0.75 none");
            await Says("and is given once it is", () => model.Change("Count"),
                "Ann \"é\" 😀 none 5 1.5 4 secret 0.75 3 two 2.5 Bo 33 topLevel Rome 3 true 2 100 | Secret 4 0.75 none");
            await Says("the page changes properties", () => view.Flip("Cy", false),
                "Cy kept 5 1.5 7 topLevel 0.25 3 two 2.5 Bo 33 topLevel Rome 3 true 2 100 | TopLevel 7 0.25 kept");
            right("they are set", model is { Name: "Cy", Note: "kept", Small: 7, Kind: PersonKind.TopLevel, Level: 0.25 }, "they aren't");
            view.Flip("Di", true);
            await Task.Delay(200);
            right("also to nothing", model is { Name: "Di", Note: null, Small: null }, "they aren't");
            await Says("a list is replaced by another", () => { model.Lines = new() { "only" }; model.Change("Lines"); },
                "Di none 5 1.5 0 topLevel 0.25 3 two 2.5 Bo 33 topLevel Rome 3 true 2 1 | TopLevel none 0.25 none");
            await Says("and the new one is heard", () => model.Lines.Add("second"),
                "Di none 5 1.5 0 topLevel 0.25 3 two 2.5 Bo 33 topLevel Rome 3 true 2 2 | TopLevel none 0.25 none");

            async Task Replaced(string what, params string[][] all)
            {
                foreach (var lines in all)
                {
                    model.Lines = lines == null ? null : new(lines);
                    model.Change("Lines");
                }

                await Task.Delay(200);
                right(what, Array.TrueForAll(all[^1], x => view.Shows(x) && view.Shows($"all {x}")), "the old rows are there");
            }

            await Replaced("a list as long as the old one shows its own rows", ["a", "b"]);
            await Replaced("and so does the next one", ["a2", "b2"]);
            await Replaced("also by way of none", null, ["c", "d"]);
            await Replaced("by way of an empty one", [], ["e", "f"]);
            await Replaced("and by way of a longer one", ["g", "h", "i"], null, ["j", "k"]);
            presenter.Close();
            model.Lines.Add("third");
            model.Change(null);
        }
    }
}
