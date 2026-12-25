using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Numerics;
using System.Threading;
using Loom.Twin;
using Loom.Views;
using Microsoft.UI.Composition.Interactions;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Brush = Microsoft.UI.Xaml.Media.Brush;

namespace Loom
{
    internal sealed partial class Check
    {
        private const uint BubbleFallback = 0x667a8a96;
        private const uint BubbleTint = 0x34000000;
        private const double BubbleSaturation = 1.7;

        public void Bubbles(string drawn)
        {
            Ui(() => { _window.Resize(960, 960); _window.Root.Background = new ImageBrush { ImageSource = Wallpaper(), Stretch = Stretch.UniformToFill }; return 0; });
            Thread.Sleep(2000);
            foreach (var across in new[] { 1, 3 })
            {
                Ui(() => { ShowBubbles(drawn, across); return 0; });
                Thread.Sleep(2000);
                Shot($"{drawn} {across} across", 940, 920);
                _input.Move(400, 400);
                Timed($"{drawn}, {across} across, at rest", () => Thread.Sleep(5000));
                Timed($"{drawn}, {across} across, scrolling", () =>
                {
                    for (int i = 0; i < 80; i++)
                    {
                        _input.Spin(i / 4 % 2 == 0 ? -4 : 4, 100);
                    }
                });
                Ui(() => { HideBubbles(drawn); return 0; });
                Thread.Sleep(1000);
            }
        }

        private void Timed(string name, Action act)
        {
            var frames = name.EndsWith("scrolling", StringComparison.Ordinal) ? Ui(() => new Frames()) : null;
            using var process = Process.GetCurrentProcess();
            var (began, busy) = (DateTime.UtcNow, process.TotalProcessorTime);
            act();
            var ended = DateTime.UtcNow;
            process.Refresh();
            var drawn = frames == null ? 0 : Ui(frames.Stop);
            var share = (process.TotalProcessorTime - busy) / (ended - began) * 100;
            Log($"{name}: from {began:HH:mm:ss.fff} to {ended:HH:mm:ss.fff}, {share:0.0}% of a processor, {process.PrivateMemorySize64 / 1048576.0:0.0} MB, {drawn / (ended - began).TotalSeconds:0} frames a second");
        }

        private void ShowBubbles(string drawn, int across)
        {
            if (drawn == "xaml")
            {
                var brush = new BlurBrush(Windows.UI.Color.FromArgb(0x34, 0, 0, 0), (float)BubbleSaturation);
                var rows = new ItemsRepeater { ItemsSource = Enumerable.Range(0, 300 / across).ToList(), Layout = new StackLayout { Spacing = 6 }, ItemTemplate = new BubbleRows(across, brush) };
                _window.Put(new ScrollViewer { Content = rows });
                return;
            }

            _window.Show();
            var material = drawn switch
            {
                "blur" => LoomMaterial.Blur(BubbleTint, BubbleSaturation),
                "acrylic" => new LoomMaterial(0xff2c2c2c, 0.15, 0.5),
                _ => null
            };
            _window.Presenter.Theme(false, [.. Look.Colors(false), new("bubble", BubbleFallback, material: material)], Look.Fonts);
            ((TestView)_window.Presenter.View).Give("across", across);
        }

        private void HideBubbles(string drawn)
        {
            if (drawn == "xaml")
            {
                _window.Root.Children.RemoveAt(1);
            }
            else
            {
                _window.Hide();
            }
        }

        private static BitmapImage Wallpaper()
        {
            var random = new Random(7);
            using var bitmap = new Bitmap(960, 960);
            using (var graphics = Graphics.FromImage(bitmap))
            {
                graphics.Clear(Color.FromArgb(0x5b, 0x8d, 0xb8));
                graphics.SmoothingMode = SmoothingMode.AntiAlias;
                for (int i = 0; i < 160; i++)
                {
                    using var brush = new SolidBrush(Color.FromArgb(random.Next(120, 256), random.Next(256), random.Next(256), random.Next(256)));
                    var side = random.Next(30, 180);
                    graphics.FillEllipse(brush, random.Next(-60, 960), random.Next(-60, 960), side, side);
                }
            }

            var stream = new MemoryStream();
            bitmap.Save(stream, ImageFormat.Png);
            stream.Position = 0;
            var image = new BitmapImage();
            image.SetSource(stream.AsRandomAccessStream());
            return image;
        }

        private sealed partial class Frames : IInteractionTrackerOwner
        {
            private readonly InteractionTracker _tracker;
            private int _count;

            public Frames()
            {
                var compositor = CompositionTarget.GetCompositorForCurrentThread();
                _tracker = InteractionTracker.CreateWithOwner(compositor, this);
                _tracker.MaxPosition = new Vector3(1000000, 0, 0);
                var moving = compositor.CreateVector3KeyFrameAnimation();
                moving.InsertKeyFrame(1, _tracker.MaxPosition, compositor.CreateLinearEasingFunction());
                moving.Duration = TimeSpan.FromMinutes(1);
                _tracker.TryUpdatePositionWithAnimation(moving);
            }

            public int Stop()
            {
                _tracker.Dispose();
                return _count;
            }

            public void ValuesChanged(InteractionTracker sender, InteractionTrackerValuesChangedArgs args) => _count++;

            public void CustomAnimationStateEntered(InteractionTracker sender, InteractionTrackerCustomAnimationStateEnteredArgs args)
            {
            }

            public void IdleStateEntered(InteractionTracker sender, InteractionTrackerIdleStateEnteredArgs args)
            {
            }

            public void InertiaStateEntered(InteractionTracker sender, InteractionTrackerInertiaStateEnteredArgs args)
            {
            }

            public void InteractingStateEntered(InteractionTracker sender, InteractionTrackerInteractingStateEnteredArgs args)
            {
            }

            public void RequestIgnored(InteractionTracker sender, InteractionTrackerRequestIgnoredArgs args)
            {
            }
        }

        private sealed partial class BubbleRows(int across, Brush brush) : IElementFactory
        {
            private readonly Stack<UIElement> _free = new();

            public UIElement GetElement(ElementFactoryGetArgs args)
            {
                if (_free.TryPop(out var free))
                {
                    return free;
                }

                var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                for (int i = 0; i < across; i++)
                {
                    var text = new TextBlock { Text = "Bubble", Foreground = new SolidColorBrush(Microsoft.UI.Colors.White), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
                    row.Children.Add(new Border { Width = 200, Height = 30, CornerRadius = new CornerRadius(15), Background = brush, Child = text });
                }

                return row;
            }

            public void RecycleElement(ElementFactoryRecycleArgs args) => _free.Push(args.Element);
        }
    }
}
