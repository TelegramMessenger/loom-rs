using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Effects;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Loom.Twin
{
    internal sealed partial class BlurBrush(Color tint, float saturation) : XamlCompositionBrushBase
    {
        protected override void OnConnected()
        {
            var blurred = new GaussianBlurEffect
            {
                BlurAmount = 30,
                BorderMode = EffectBorderMode.Hard,
                Optimization = EffectOptimization.Speed,
                Source = new CompositionEffectSourceParameter("Backdrop")
            };
            var tinted = new CompositeEffect { Mode = CanvasComposite.SourceOver };
            tinted.Sources.Add(new SaturationEffect { Saturation = saturation, Source = blurred });
            tinted.Sources.Add(new ColorSourceEffect { Color = tint });

            var compositor = CompositionTarget.GetCompositorForCurrentThread();
            var brush = compositor.CreateEffectFactory(tinted).CreateBrush();
            brush.SetSourceParameter("Backdrop", compositor.CreateBackdropBrush());
            CompositionBrush = brush;
        }

        protected override void OnDisconnected()
        {
            CompositionBrush?.Dispose();
            CompositionBrush = null;
        }
    }
}
