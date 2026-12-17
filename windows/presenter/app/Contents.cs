using System;
using System.Collections.Generic;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;

namespace Loom
{
    public sealed unsafe class Contents : ILoomContents
    {
        private readonly Dictionary<ulong, object> _made = new();
        private double _height = 32;
        private ulong _measured;

        public event Action<string> Pressed;

        public int Made { get; private set; }

        public int Alive => _made.Count;

        public object Make(LoomView view, LoomItem* item)
        {
            var content = item->Content;
            if (content != null && content->Name.Is("measured"u8))
            {
                _measured = item->Id;
            }

            object made = content == null ? Replaced(view, item) : content->Name.ToString() switch
            {
                "button" => Press(item->Name.ToString()),
                "pair" => Pair(),
                "measured" => new Slider { Width = double.NaN },
                "paint" => Paint(view, content->Tint),
                _ => null
            };

            if (made != null)
            {
                Made++;
                _made.Add(item->Id, made);
            }

            return made;
        }

        public void Change(LoomView view, LoomItem* item)
        {
            if (_made[item->Id] is SpriteVisual paint)
            {
                ((CompositionColorBrush)paint.Brush).Color = ColorOf(item->Content->Tint);
            }
            else if (_made[item->Id] is TextBox box && box.Text != item->Field->Text.ToString())
            {
                box.Text = item->Field->Text.ToString();
            }
        }

        public void Drop(LoomView view, ulong item)
        {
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
