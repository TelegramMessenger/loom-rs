#nullable enable

using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml.Controls;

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
            using var arena = new LoomArena();
            var named = (LoomNamedColor*)arena.Alloc((nuint)(colors.Length * sizeof(LoomNamedColor)));
            var styles = (LoomNamedFont*)arena.Alloc((nuint)(fonts.Length * sizeof(LoomNamedFont)));
            var materials = (LoomPresenterMaterial*)arena.Alloc((nuint)(colors.Length * sizeof(LoomPresenterMaterial)));
            var materialCount = 0;

            for (int i = 0; i < colors.Length; i++)
            {
                named[i] = new LoomNamedColor { Name = arena.String(colors[i].Name), Color = colors[i].Color };

                if (colors[i].Gradient is { } gradient)
                {
                    named[i].Gradient = Copy(arena, gradient);
                }

                if (colors[i].Material is { } material)
                {
                    named[i].Material = named[i].Name;
                    materials[materialCount++] = new LoomPresenterMaterial
                    {
                        Name = named[i].Name,
                        Tint = material.Tint,
                        TintOpacity = material.TintOpacity,
                        LuminosityOpacity = material.LuminosityOpacity ?? -1,
                        Fallback = colors[i].Color,
                        Kind = material.Kind,
                        Saturation = material.Saturation
                    };
                }
            }

            for (int i = 0; i < fonts.Length; i++)
            {
                styles[i] = new LoomNamedFont
                {
                    Name = arena.String(fonts[i].Name),
                    Font = new LoomFont { Family = arena.String(fonts[i].Family), Size = fonts[i].Size, Weight = fonts[i].Weight },
                    LineHeight = fonts[i].LineHeight
                };
            }

            var environment = new LoomEnvironment
            {
                Colors = named,
                ColorCount = (nuint)colors.Length,
                Fonts = styles,
                FontCount = (nuint)fonts.Length,
                Parts = LoomEnvironmentParts.Dark | LoomEnvironmentParts.RightToLeft,
                Dark = dark ? (byte)1 : (byte)0,
                RightToLeft = rightToLeft ? (byte)1 : (byte)0
            };

            LoomNative.loom_presenter_materials(Handle, materials, (nuint)materialCount);
            LoomNative.loom_presenter_environment(Handle, &environment);
        }

        private static LoomNativeGradient* Copy(LoomArena arena, LoomEdgeGradient gradient)
        {
            var copy = (LoomNativeGradient*)arena.Alloc((nuint)sizeof(LoomNativeGradient));
            var stops = (LoomStop*)arena.Alloc((nuint)(gradient.Stops.Length * sizeof(LoomStop)));

            for (int i = 0; i < gradient.Stops.Length; i++)
            {
                stops[i] = new LoomStop { At = gradient.Stops[i].At, Color = gradient.Stops[i].Color };
            }

            *copy = new LoomNativeGradient
            {
                From = gradient.From,
                Share = gradient.Share ? (byte)1 : (byte)0,
                Length = gradient.Length,
                Stops = stops,
                StopCount = (nuint)gradient.Stops.Length
            };

            return copy;
        }
    }
}
