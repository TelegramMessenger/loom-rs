#nullable enable

using System;

namespace Loom
{
    internal readonly unsafe ref struct LoomWrittenTheme
    {
        private readonly LoomArena _arena = new();

        public LoomWrittenTheme(bool dark, ReadOnlySpan<LoomThemeColor> colors, ReadOnlySpan<LoomTextStyle> fonts, bool rightToLeft)
        {
            var arena = _arena;
            var named = (LoomNamedColor*)arena.Alloc((nuint)(colors.Length * sizeof(LoomNamedColor)));
            var styles = (LoomNamedFont*)arena.Alloc((nuint)(fonts.Length * sizeof(LoomNamedFont)));
            Materials = (LoomPresenterMaterial*)arena.Alloc((nuint)(colors.Length * sizeof(LoomPresenterMaterial)));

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
                    Materials[MaterialCount++] = new LoomPresenterMaterial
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

            Environment = new LoomEnvironment
            {
                Colors = named,
                ColorCount = (nuint)colors.Length,
                Fonts = styles,
                FontCount = (nuint)fonts.Length,
                Parts = LoomEnvironmentParts.Dark | LoomEnvironmentParts.RightToLeft,
                Dark = dark ? (byte)1 : (byte)0,
                RightToLeft = rightToLeft ? (byte)1 : (byte)0
            };
        }

        public LoomEnvironment Environment { get; }

        public LoomPresenterMaterial* Materials { get; }

        public nuint MaterialCount { get; }

        public void Dispose() => _arena.Dispose();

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
