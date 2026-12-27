#nullable enable

#if DEBUG
using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Threading;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    internal static class LoomReload
    {
        private const int Settles = 150;

        private static readonly object _lock = new();
        private static readonly List<LoomPage> _pages = new();
        private static readonly List<LoomView> _views = new();
        private static readonly HashSet<string> _changed = new(StringComparer.OrdinalIgnoreCase);
        private static readonly Dictionary<string, FileSystemWatcher> _watchers = new(StringComparer.OrdinalIgnoreCase);
        private static readonly Timer _timer = new(OnSettled);

        public static void Add(LoomPage page)
        {
            lock (_lock)
            {
                _pages.Add(page);
                Watch(page.Source!);

                if (page.Common != null)
                {
                    Watch(page.Common);
                }
            }
        }

        public static void Add(LoomView view)
        {
            lock (_lock)
            {
                _views.Add(view);
            }
        }

        public static void Remove(LoomView view)
        {
            lock (_lock)
            {
                _views.Remove(view);
            }
        }

        public static string SourceOf(string path)
        {
            foreach (var data in typeof(LoomReload).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>())
            {
                if (data.Key == "LoomSource" && File.Exists(Path.Combine(data.Value!, path)))
                {
                    return Path.GetFullPath(Path.Combine(data.Value!, path));
                }
            }

            return Path.GetFullPath(Path.Combine(LoomPages.Folder, path));
        }

        private static void Watch(string path)
        {
            var folder = Path.GetDirectoryName(path)!;
            if (_watchers.ContainsKey(folder))
            {
                return;
            }

            var watcher = new FileSystemWatcher(folder, "*.loom") { NotifyFilter = NotifyFilters.LastWrite | NotifyFilters.FileName };
            watcher.Changed += OnChanged;
            watcher.Created += OnChanged;
            watcher.Renamed += OnChanged;
            watcher.EnableRaisingEvents = true;
            _watchers.Add(folder, watcher);
        }

        private static void OnChanged(object sender, FileSystemEventArgs e)
        {
            lock (_lock)
            {
                _changed.Add(e.FullPath);
                _timer.Change(Settles, Timeout.Infinite);
            }
        }

        private static void OnSettled(object? state)
        {
            lock (_lock)
            {
                var again = false;

                foreach (var page in _pages)
                {
                    if (!_changed.Contains(page.Source!) && (page.Common == null || !_changed.Contains(page.Common)))
                    {
                        continue;
                    }

                    string? mistake = null;
                    try
                    {
                        page.Compile();
                    }
                    catch (InvalidDataException e)
                    {
                        mistake = e.Message;
                    }
                    catch (IOException)
                    {
                        again |= File.Exists(page.Source);
                        continue;
                    }

                    foreach (var view in _views)
                    {
                        view.Reload(page, mistake);
                    }
                }

                if (again)
                {
                    _timer.Change(Settles, Timeout.Infinite);
                }
                else
                {
                    _changed.Clear();
                }
            }
        }
    }

    public sealed partial class LoomPage
    {
        internal string? Source { get; private set; }

        internal string? Common { get; private set; }

        internal void Compile() => Handle = Build(Source!, Common);

        partial void OnCompiled(string path, string? prelude)
        {
            Source = LoomReload.SourceOf(path);
            Common = prelude == null ? null : LoomReload.SourceOf(prelude);
            LoomReload.Add(this);
        }
    }

    public abstract unsafe partial class LoomView
    {
        internal void Reload(LoomPage page, string? mistake) => _presenter?.Element.DispatcherQueue.TryEnqueue(() => Take(page, mistake));

        private void Take(LoomPage page, string? mistake)
        {
            if (!_view.IsOpen || Page != page)
            {
                return;
            }

            if (!_context.IsReady(0))
            {
                _context.Later(0, () => Take(page, mistake));
                return;
            }

            var presenter = _presenter!;
            if (mistake == null)
            {
                var next = page.Handle;
                var status = _view.Reload(_shown, next);
                if (status == LoomStatus.Ok)
                {
                    _shown = next;
                    Update();
                    Refresh();
                }
                else if (status == LoomStatus.Failed)
                {
                    presenter.Open(this);
                }
                else
                {
                    mistake = LoomNative.loom_error().ToString();
                }
            }

            presenter.Tell(mistake);
        }

        partial void Opened() => LoomReload.Add(this);

        partial void Closed()
        {
            LoomReload.Remove(this);
            _presenter!.Tell(null);
        }
    }

    public sealed unsafe partial class LoomPresenter
    {
        private Popup? _mistake;

        internal string? Mistake => _mistake is { IsOpen: true } ? ((TextBlock)((Border)_mistake.Child).Child).Text : null;

        internal void Tell(string? mistake)
        {
            if (mistake == null || Element.XamlRoot == null)
            {
                if (_mistake != null)
                {
                    _mistake.IsOpen = false;
                }

                return;
            }

            _mistake ??= new Popup
            {
                XamlRoot = Element.XamlRoot,
                Child = new Border
                {
                    Background = new SolidColorBrush(Windows.UI.Color.FromArgb(255, 160, 32, 32)),
                    Padding = new Thickness(12, 8, 12, 8),
                    IsHitTestVisible = false,
                    Child = new TextBlock
                    {
                        FontFamily = new FontFamily("Consolas"),
                        Foreground = new SolidColorBrush(Windows.UI.Color.FromArgb(255, 255, 255, 255)),
                        TextWrapping = TextWrapping.Wrap
                    }
                }
            };

            var at = Element.TransformToVisual(null).TransformPoint(default);
            var border = (Border)_mistake.Child;
            border.Width = Element.ActualWidth;
            ((TextBlock)border.Child).Text = mistake;
            _mistake.HorizontalOffset = at.X;
            _mistake.VerticalOffset = at.Y;
            _mistake.IsOpen = true;
        }
    }
}
#endif
