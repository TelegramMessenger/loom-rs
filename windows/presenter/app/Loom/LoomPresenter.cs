using System;
using System.Runtime.InteropServices;
using Microsoft.UI.Xaml.Controls;

namespace Loom
{
    public readonly record struct LoomTextStyle(string Name, string Family, double Size, uint Weight = 400, double LineHeight = 0);

    public sealed unsafe partial class LoomPresenter : IDisposable
    {
        private LoomView _view;

        public LoomPresenter()
        {
            nint presenter, element;
            if (LoomNative.loom_presenter_create(&presenter, &element) != LoomStatus.Ok)
            {
                throw new InvalidOperationException("The presenter could not be made.");
            }

            Handle = presenter;
            Element = WinRT.MarshalInspectable<Panel>.FromAbi(element);
            Marshal.Release(element);
        }

        internal nint Handle { get; }

        public Panel Element { get; }

        public LoomView View => _view;

        public void Open(LoomView view)
        {
            Close();
            view.Open(this);
            _view = view;
        }

        public void Close()
        {
            var view = _view;
            _view = null;
            view?.Close();
        }

        public void Dispose() => Close();

        public void Theme(bool dark, ReadOnlySpan<(string Name, uint Color)> colors, ReadOnlySpan<LoomTextStyle> fonts = default)
        {
            using var arena = new LoomArena();
            var named = (LoomNamedColor*)arena.Alloc((nuint)(colors.Length * sizeof(LoomNamedColor)));
            var styles = (LoomNamedFont*)arena.Alloc((nuint)(fonts.Length * sizeof(LoomNamedFont)));

            for (int i = 0; i < colors.Length; i++)
            {
                named[i] = new LoomNamedColor { Name = arena.String(colors[i].Name), Color = colors[i].Color };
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

            var theme = new LoomTheme
            {
                Colors = named,
                ColorCount = (nuint)colors.Length,
                Fonts = styles,
                FontCount = (nuint)fonts.Length,
                Dark = dark ? (byte)1 : (byte)0
            };

            LoomNative.loom_presenter_theme(Handle, &theme);
        }
    }
}
