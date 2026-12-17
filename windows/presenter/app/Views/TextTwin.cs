#if LOOM_LEGACY
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
#else
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
#endif

namespace Loom.Views
{
    internal static class TextTwin
    {
        public const int LineHeight = 60;
        public const int Aside = 220;

        private const string Icons = "ms-appx:///Views/icons.ttf#Loom Icons";

        public static readonly (string Text, string Family, double Size, int Weight)[] Lines =
        [
            ("\uE001", Icons, 24, 400),
            ("Notifications", "Segoe UI Variable Text", 14, 400),
            ("Notifications", "Segoe UI Variable Text", 14, 600),
            ("Notifications", "Segoe UI Variable Small", 12, 400),
            ("Notifications", "Segoe UI", 24, 400),
            ("\uE001 and \uE001", Icons + ", Segoe UI", 16, 400),
            ("\uE001 Typed", "Segoe UI, " + Icons, 16, 400)
        ];

        public static FrameworkElement Create()
        {
            var column = new StackPanel { Margin = new Thickness(Aside, 0, 0, 0) };
            foreach (var (text, family, size, weight) in Lines)
            {
                var line = new Grid { Height = LineHeight };
                line.Children.Add(new TextBlock
                {
                    Text = text,
                    FontFamily = new FontFamily(family),
                    FontSize = size,
                    FontWeight = new Windows.UI.Text.FontWeight { Weight = (ushort)weight },
                    VerticalAlignment = VerticalAlignment.Center
                });

                column.Children.Add(line);
            }

            return column;
        }
    }
}
