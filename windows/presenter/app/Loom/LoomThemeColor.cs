#nullable enable

using System;
using System.Linq;
#if LOOM_LEGACY
using Windows.UI.Xaml.Media;
#else
using Microsoft.UI.Xaml.Media;
#endif

namespace Loom
{
    public enum LoomEdge : uint
    {
        Top,
        Bottom,
        Left,
        Right
    }

    public sealed class LoomEdgeGradient(LoomEdge from, double length, bool share, params (double At, uint Color)[] stops)
    {
        public LoomEdge From { get; } = from;

        public double Length { get; } = length;

        public bool Share { get; } = share;

        public (double At, uint Color)[] Stops { get; } = stops;
    }

    public enum LoomMaterialKind : uint
    {
        Acrylic,
        Blur
    }

    public sealed class LoomMaterial(uint tint, double tintOpacity, double? luminosityOpacity = null)
    {
        public LoomMaterialKind Kind { get; private set; }

        public uint Tint { get; } = tint;

        public double TintOpacity { get; } = tintOpacity;

        public double? LuminosityOpacity { get; } = luminosityOpacity;

        public double Saturation { get; private set; } = 1;

        public static LoomMaterial Blur(uint tint, double saturation = 1)
        {
            if (double.IsNaN(saturation) || double.IsInfinity(saturation))
            {
                throw new ArgumentOutOfRangeException(nameof(saturation), saturation, "The saturation of a blur is a number from 0 to 2.");
            }

            return new LoomMaterial(tint, 1) { Kind = LoomMaterialKind.Blur, Saturation = saturation };
        }
    }

    public readonly struct LoomThemeColor(string name, uint color, LoomEdgeGradient? gradient = null, LoomMaterial? material = null)
    {
        public string Name { get; } = name;

        public uint Color { get; } = color;

        public LoomEdgeGradient? Gradient { get; } = gradient;

        public LoomMaterial? Material { get; } = material;

        public static implicit operator LoomThemeColor((string Name, uint Color) color) => new(color.Name, color.Color);

        public static LoomThemeColor From(string name, Brush brush)
        {
            if (brush is AcrylicBrush acrylic)
            {
                var material = acrylic.AlwaysUseFallback ? null : new LoomMaterial(Argb(acrylic.TintColor, 1), acrylic.TintOpacity, acrylic.TintLuminosityOpacity);
                return new LoomThemeColor(name, Argb(acrylic.FallbackColor, acrylic.Opacity), material: material);
            }

            if (brush is SolidColorBrush solid)
            {
                return new LoomThemeColor(name, Argb(solid.Color, solid.Opacity));
            }

            if (brush is not LinearGradientBrush linear || linear.GradientStops.Count == 0)
            {
                throw new ArgumentException($"The brush of {name} is neither one color, an acrylic nor a linear gradient.", nameof(brush));
            }

            var stops = linear.GradientStops.OrderBy(x => x.Offset).Select(x => (x.Offset, Argb(x.Color, linear.Opacity))).ToArray();
            return new LoomThemeColor(name, stops[stops.Length - 1].Item2, EdgeOf(linear, stops));
        }

        private static LoomEdgeGradient? EdgeOf(LinearGradientBrush brush, (double, uint)[] stops)
        {
            bool upright = brush.StartPoint.X == brush.EndPoint.X;
            bool share = brush.MappingMode == BrushMappingMode.RelativeToBoundingBox;
            double start = upright ? brush.StartPoint.Y : brush.StartPoint.X;
            double end = upright ? brush.EndPoint.Y : brush.EndPoint.X;
            bool far = share && start == 1 && end < 1;

            if ((!upright && brush.StartPoint.Y != brush.EndPoint.Y) || (!far && (start != 0 || end <= 0)))
            {
                return null;
            }

            if (brush.RelativeTransform is ScaleTransform flip && (upright ? flip.ScaleY == -1 && flip.CenterY == 0.5 : flip.ScaleX == -1 && flip.CenterX == 0.5))
            {
                far = !far;
            }
            else if (brush.RelativeTransform != null)
            {
                return null;
            }

            var from = upright ? far ? LoomEdge.Bottom : LoomEdge.Top : far ? LoomEdge.Right : LoomEdge.Left;
            return new LoomEdgeGradient(from, Math.Abs(end - start), share, stops);
        }

        private static uint Argb(Windows.UI.Color color, double opacity)
        {
            return ((uint)Math.Round(color.A * opacity) << 24) | ((uint)color.R << 16) | ((uint)color.G << 8) | color.B;
        }
    }
}
