using System;
using System.Collections.Generic;
using Microsoft.UI;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    public sealed unsafe class Contents : ILoomContents
    {
        private readonly Dictionary<ulong, object> _made = new();
        private readonly HashSet<ulong> _playing = new();
        private double _height = 32;
        private ulong _measured;

        public event Action<string> Pressed;

        public Action Making { get; set; }

        public int Made { get; private set; }

        public int Alive => _made.Count;

        public bool Has(ulong item) => ElementOf(item) != null;

        public FrameworkElement ElementOf(ulong item) => _made.GetValueOrDefault(item) as FrameworkElement;

        public Button Kept { get; private set; }

        public int Playing => _playing.Count;

        public int Told { get; private set; }

        public nint Make(LoomView view, LoomItem* item)
        {
            Making?.Invoke();

            var content = item->Content;
            if (content != null && content->Name.Is("measured"u8))
            {
                _measured = item->Id;
            }

            object made = content == null ? Replaced(view, item) : content->Name.ToString() switch
            {
                "button" => Press(item->Name.ToString()),
                "pair" => Pair(),
                "kept" => Kept ??= Press("kept"),
                "touched" => Touched(),
                "rating" => new RatingControl(),
                "figure" => Figure(),
                "measured" => new Slider { Width = double.NaN },
                "paint" or "other paint" => Paint(view, content->Tint),
                _ => null
            };

            if (made != null)
            {
                Made++;
                _made.Add(item->Id, made);
            }

            return LoomView.ToNative(made);
        }

        public bool Change(LoomView view, LoomItem* item)
        {
            if (_made[item->Id] is SpriteVisual paint)
            {
                if (!item->Content->Name.Is("paint"u8) && !item->Content->Name.Is("other paint"u8))
                {
                    return false;
                }

                ((CompositionColorBrush)paint.Brush).Color = ColorOf(item->Content->Tint);
            }
            else if (_made[item->Id] is TextBox box && box.Text != item->Field->Text.ToString())
            {
                box.Text = item->Field->Text.ToString();
            }
            else if (_made[item->Id] is Button)
            {
                return item->Content->Name.Is("button"u8);
            }

            return true;
        }

        public void Playable(LoomView view, ulong item, bool playable)
        {
            Told++;

            if (playable ? !_made.ContainsKey(item) || !_playing.Add(item) : !_playing.Remove(item))
            {
                throw new InvalidOperationException($"{item} was told twice");
            }
        }

        public void Drop(LoomView view, ulong item)
        {
            _playing.Remove(item);

            if (_made.Remove(item, out var made) && made is Visual drawing)
            {
                drawing.Dispose();
            }
        }

        public bool Measure(LoomMeasure* what, out LoomPoint size)
        {
            size = new LoomPoint { X = 200, Y = _height };
            return what->Kind == LoomItemKind.Content && ((LoomContent*)what->As)->Name.Is("measured"u8);
        }

        public void Grow(LoomView view, double by)
        {
            _height += by;
            view.SizeChanged(_measured);
        }

        private static Windows.UI.Color ColorOf(uint color) => Windows.UI.Color.FromArgb((byte)(color >> 24), (byte)(color >> 16), (byte)(color >> 8), (byte)color);

        private static SpriteVisual Paint(LoomView view, uint tint)
        {
            var compositor = ElementCompositionPreview.GetElementVisual(view.Presenter.Element).Compositor;
            var paint = compositor.CreateSpriteVisual();
            paint.Brush = compositor.CreateColorBrush(ColorOf(tint));
            return paint;
        }

        private Button Press(string name)
        {
            var button = new Button { Content = name, HorizontalAlignment = HorizontalAlignment.Stretch, VerticalAlignment = VerticalAlignment.Stretch, Padding = default };
            button.Click += OnClick;
            return button;
        }

        private Button Touched()
        {
            var button = Press("touched");
            Canvas.SetLeft(button, 30);
            Canvas.SetTop(button, 30);
            button.FlowDirection = FlowDirection.RightToLeft;
            ElementCompositionPreview.SetIsTranslationEnabled(button, true);
            ElementCompositionPreview.GetElementVisual(button);
            return button;
        }

        private static SwapChainPanel Figure()
        {
            var figure = new SwapChainPanel { Children = { new Border { Background = new SolidColorBrush(Colors.Black) } } };
            var visual = ElementCompositionPreview.GetElementVisual(figure);
            var spring = visual.Compositor.CreateSpringVector3Animation();
            spring.FinalValue = new(0.5f, 0.5f, 1);
            visual.CenterPoint = new(60, 16, 0);
            visual.StartAnimation("Scale", spring);
            return figure;
        }

        private StackPanel Pair()
        {
            var pair = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            pair.Children.Add(Press("one"));
            pair.Children.Add(Press("two"));
            return pair;
        }

        private static TextBox Replaced(LoomView view, LoomItem* item)
        {
            if (!item->Name.Is("replaced"u8))
            {
                return null;
            }

            var id = item->Id;
            var box = new TextBox { Text = item->Field->Text.ToString(), PlaceholderText = "The app's own" };
            box.TextChanged += (sender, args) => view.Changed(id, ((TextBox)sender).Text, false);
            return box;
        }

        private void OnClick(object sender, RoutedEventArgs e)
        {
            Pressed?.Invoke($"pressed {((Button)sender).Content}");
        }
    }
}
