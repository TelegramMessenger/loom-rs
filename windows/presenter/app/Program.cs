using System;
using System.Collections.Generic;
using System.Threading;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace Loom
{
    public static class Program
    {
        [STAThread]
        private static void Main(string[] args)
        {
            WinRT.ComWrappersSupport.InitializeComWrappers();
            Application.Start(_ =>
            {
                SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
                new App(args);
            });
        }
    }

    public partial class App : Application
    {
        private readonly IReadOnlyList<string> _arguments;
        private MainWindow _window;

        public App(IReadOnlyList<string> arguments)
        {
            _arguments = arguments;
            InitializeComponent();
            UnhandledException += OnUnhandledException;
        }

        protected override void OnLaunched(LaunchActivatedEventArgs args)
        {
            LoomPages.UseFonts("Views/icons.ttf");

            var check = _arguments.Count > 0 ? _arguments[0] : string.Empty;
            var named = check is "--controls" or "--fields" or "--contents" or "--lists" or "--rows" or "--turned" or "--touch" or "--bubbles" ? check[2..] : check == "--moving" ? "contents" : check == "--open" && _arguments.Count > 2 ? _arguments[2] : "trial";
            var measures = check == "--measure";
            var pages = check == "--pages";
            if (check == "--entering")
            {
                Check.StartAsAfterAClick();
            }

            if (check == "--losing")
            {
                Check.GiveDevice(_arguments.Count > 1 ? _arguments[1] : "late");
            }

            var settings = check is "--settings" or "--reload" or "--text" or "--materials" or "--access" || named == "settings" || measures || pages;
            _window = new MainWindow(check.StartsWith("--") || check.Length == 0 ? named == "rows" ? "Views/Rows.loom" : $"Pages/{named}.loom" : check, settings, measures || pages || named == "bubbles" || check == "--losing" && _arguments.Count > 1 && _arguments[1] == "refused");
            _window.Activate();

            if (measures)
            {
                var twin = _arguments[1] == "xaml";
                if (twin)
                {
                    Resources.MergedDictionaries.Add(new ResourceDictionary { Source = new Uri("ms-appx:///Twin/Styles.xaml") });
                }
                else
                {
                    LoomPages.Get("Views/Notifications.loom", "Pages/unigram.prelude.loom");
                    LoomPages.Get("Views/Exceptions.loom", "Pages/unigram.prelude.loom");
                }

                new Check(_window).Start(new Twin.Measure(_window, twin, _arguments.Count > 2 && _arguments[2] == "reader").Run);
            }
            else if (pages)
            {
                LoomPages.Get("Views/Notifications.loom", "Pages/unigram.prelude.loom");
                new Check(_window).Start(new Twin.Pages(_window, int.Parse(_arguments[1]), _arguments.Count > 2 ? _arguments[2] : null).Run);
            }
            else if (check == "--check")
            {
                new Check(_window).Start(check => check.Trial());
            }
            else if (check == "--shared")
            {
                new Check(_window).Start(check => check.Shared());
            }
            else if (check == "--around")
            {
                new Check(_window).Start(check => check.Around());
            }
            else if (check == "--flying")
            {
                new Check(_window).Start(check => check.Flying());
            }
            else if (check == "--fitting")
            {
                new Check(_window).Start(check => check.Fitting());
            }
            else if (check == "--losing")
            {
                new Check(_window).Start(check => check.Losing(_arguments.Count > 1 ? _arguments[1] : "late"));
            }
            else if (check == "--controls")
            {
                new Check(_window).Start(check => check.Controls());
            }
            else if (check == "--fields")
            {
                new Check(_window).Start(check => check.Fields());
            }
            else if (check == "--entering")
            {
                new Check(_window).Start(check => check.Entering());
            }
            else if (check == "--swipes")
            {
                new Check(_window).Start(check => check.Swiping());
            }
            else if (check == "--turned")
            {
                new Check(_window).Start(check => check.Turned());
            }
            else if (check == "--contents")
            {
                new Check(_window).Start(check => check.Contents());
            }
            else if (check == "--lists")
            {
                new Check(_window).Start(check => check.Lists(_arguments.Count > 1 ? _arguments[1] : null));
            }
            else if (check == "--touch")
            {
                new Check(_window).Start(check => check.Touches(_arguments.Count > 1 ? _arguments[1] : null));
            }
            else if (check == "--moving")
            {
                new Check(_window).Start(check => check.Moving(), 60);
            }
            else if (check == "--text")
            {
                new Check(_window).Start(check => check.Text());
            }
            else if (check == "--rows")
            {
                new Check(_window).Start(check => check.SettingsRows());
            }
            else if (check == "--materials")
            {
                new Check(_window).Start(check => check.Materials());
            }
            else if (check == "--bubbles")
            {
                new Check(_window).Start(check => check.Bubbles(_arguments.Count > 1 ? _arguments[1] : "blur"));
            }
            else if (check == "--settings")
            {
                new Check(_window).Start(check => check.Settings());
            }
            else if (check == "--faults")
            {
                new Check(_window).Start(check => check.Faults());
            }
            else if (check == "--fault")
            {
                new Check(_window).Start(check => check.Fault(_arguments[1]));
            }
            else if (check == "--access")
            {
                new Check(_window).Start(check => check.Access());
            }
#if DEBUG
            else if (check == "--reload")
            {
                new Check(_window).Start(check => check.Reload());
            }
#endif
            else if (check == "--open")
            {
                var times = int.Parse(_arguments[1]);
                new Check(_window).Start(check => check.Openings(times, named switch { "controls" => "flip", "fields" => "set", "contents" => "name button", _ => "tap 1" }));
            }
        }

        private void OnUnhandledException(object sender, Microsoft.UI.Xaml.UnhandledExceptionEventArgs e)
        {
            Check.Log("UNHANDLED " + e.Exception);
        }
    }
}
