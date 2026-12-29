#nullable enable

using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Loom
{
    public readonly struct LoomTextStyle(string name, string family, double size, uint weight = 400, double lineHeight = 0)
    {
        public string Name { get; } = name;

        public string Family { get; } = family;

        public double Size { get; } = size;

        public uint Weight { get; } = weight;

        public double LineHeight { get; } = lineHeight;
    }

    public sealed unsafe partial class LoomPresenter : IDisposable
    {
        private LoomView? _view;
        private Size _largest;

        public LoomPresenter() : this(LoomContext.Shared.Around ?? new LoomWindow())
        {
        }

        public LoomPresenter(LoomWindow window)
        {
            Window = window;
            if (LoomNative.Create(window.Handle, out var presenter, out var element) != LoomStatus.Ok)
            {
                throw new InvalidOperationException("The presenter could not be made.");
            }

            if (LoomNative.Scroll(presenter, out var scroll) != LoomStatus.Ok)
            {
                throw new InvalidOperationException("The presenter has no scroll position.");
            }

            Handle = presenter;
            Element = (Panel)element!;
            Scroll = (CompositionPropertySet)scroll!;
        }

        internal LoomWindow Window { get; }

        internal nint Handle { get; }

        public Panel Element { get; }

        public LoomView? View => _view;

        internal bool IsClosing { get; set; }

        public CompositionPropertySet Scroll { get; }

        public double ScrollPosition => LoomNative.loom_presenter_scrolled(Handle);

        public void ScrollTo(double position) => LoomNative.loom_presenter_scroll_to(Handle, position);

        public Size Largest
        {
            get => _largest;
            set
            {
                if (LoomNative.loom_presenter_largest(Handle, value.Width, value.Height) != LoomStatus.Ok)
                {
                    throw new ArgumentOutOfRangeException(nameof(value), "The largest size isn't a size.");
                }

                _largest = value;
            }
        }

        public void Open(LoomView view)
        {
            Window.Context.IsReady(0);
            if (Window.Context.IsAsking || IsClosing || view.IsClosing || _view is { MayClose: false })
            {
                throw new InvalidOperationException("A page can't open here, inside a call that the engine or a page waits for, such as Localize, a row, LoomView.UnhandledException or LoomView.PageFault. Post it with DispatcherQueue.TryEnqueue.");
            }

            Close();
            try
            {
                view.Open(this);
                _view = view;
            }
            finally
            {
                if (_view != view && view.IsOpen)
                {
                    try
                    {
                        view.Close();
                    }
                    catch (Exception error)
                    {
                        Debug.WriteLine(error);
                    }
                }
            }
        }

        public void Close()
        {
            var view = _view;
            _view = null;
            view?.Close();
        }

        public void Dispose() => Close();

        public void Theme(bool dark, ReadOnlySpan<LoomThemeColor> colors, ReadOnlySpan<LoomTextStyle> fonts = default, bool rightToLeft = false)
        {
            using var theme = new LoomWrittenTheme(dark, colors, fonts, rightToLeft);
            var environment = theme.Environment;
            LoomNative.loom_presenter_materials(Handle, theme.Materials, theme.MaterialCount);
            LoomNative.loom_presenter_environment(Handle, &environment);
        }
    }
}
