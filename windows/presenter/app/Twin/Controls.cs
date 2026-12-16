using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Loom.Twin
{
    public sealed partial class SettingsButton : Button
    {
        public SettingsButton()
        {
            DefaultStyleKey = typeof(Button);
        }

        public string Glyph { get => (string)GetValue(GlyphProperty); set => SetValue(GlyphProperty, value); }

        public static readonly DependencyProperty GlyphProperty = DependencyProperty.Register(nameof(Glyph), typeof(string), typeof(SettingsButton), new PropertyMetadata(null));

        public object Description { get => GetValue(DescriptionProperty); set => SetValue(DescriptionProperty, value); }

        public static readonly DependencyProperty DescriptionProperty = DependencyProperty.Register(nameof(Description), typeof(object), typeof(SettingsButton), new PropertyMetadata(null));

        public object Badge { get => GetValue(BadgeProperty); set => SetValue(BadgeProperty, value); }

        public static readonly DependencyProperty BadgeProperty = DependencyProperty.Register(nameof(Badge), typeof(object), typeof(SettingsButton), new PropertyMetadata(null));

        public VerticalAlignment VerticalBadgeAlignment { get => (VerticalAlignment)GetValue(VerticalBadgeAlignmentProperty); set => SetValue(VerticalBadgeAlignmentProperty, value); }

        public static readonly DependencyProperty VerticalBadgeAlignmentProperty = DependencyProperty.Register(nameof(VerticalBadgeAlignment), typeof(VerticalAlignment), typeof(SettingsButton), new PropertyMetadata(VerticalAlignment.Center));

        public string ChevronGlyph { get => (string)GetValue(ChevronGlyphProperty); set => SetValue(ChevronGlyphProperty, value); }

        public static readonly DependencyProperty ChevronGlyphProperty = DependencyProperty.Register(nameof(ChevronGlyph), typeof(string), typeof(SettingsButton), new PropertyMetadata("\ue76c"));

        public bool IsChevronVisible { get; set; }

        protected override void OnApplyTemplate()
        {
            if (Description != null && GetTemplateChild("DescriptionPresenter") is UIElement description)
            {
                description.Visibility = Visibility.Visible;
            }

            if (IsChevronVisible && GetTemplateChild("Chevron") is UIElement chevron)
            {
                chevron.Visibility = Visibility.Visible;
            }

            base.OnApplyTemplate();
        }
    }

    public sealed partial class HeaderedControl : ItemsControl
    {
        private static readonly Thickness _border = new(1);
        private static readonly CornerRadius _corner = new(4);

        public string Header { get => (string)GetValue(HeaderProperty); set => SetValue(HeaderProperty, value); }

        public static readonly DependencyProperty HeaderProperty = DependencyProperty.Register(nameof(Header), typeof(string), typeof(HeaderedControl), new PropertyMetadata(null));

        public string Footer { get => (string)GetValue(FooterProperty); set => SetValue(FooterProperty, value); }

        public static readonly DependencyProperty FooterProperty = DependencyProperty.Register(nameof(Footer), typeof(string), typeof(HeaderedControl), new PropertyMetadata(null));

        protected override void OnApplyTemplate()
        {
            if (Header != null && GetTemplateChild("HeaderLabel") is UIElement header)
            {
                header.Visibility = Visibility.Visible;
            }

            if (Footer != null && GetTemplateChild("FooterRoot") is UIElement footer)
            {
                footer.Visibility = Visibility.Visible;
            }

            base.OnApplyTemplate();
        }

        protected override void PrepareContainerForItemOverride(DependencyObject element, object item)
        {
            if (element is Control control)
            {
                control.BorderThickness = _border;
                control.CornerRadius = _corner;
            }

            base.PrepareContainerForItemOverride(element, item);
        }
    }

    public partial class SpacedPanel : Panel
    {
        public double Spacing { get; set; }

        public double Top { get; set; }

        protected override Size MeasureOverride(Size available)
        {
            var width = 0d;
            var height = Top;

            foreach (var child in Children)
            {
                child.Measure(new Size(available.Width, double.PositiveInfinity));
                width = Math.Max(width, child.DesiredSize.Width);
                height += child.DesiredSize.Height + Spacing;
            }

            return new Size(width, Math.Max(0, height - Spacing));
        }

        protected override Size ArrangeOverride(Size size)
        {
            var top = Top;

            foreach (var child in Children)
            {
                child.Arrange(new Rect(0, top, size.Width, child.DesiredSize.Height));
                top += child.DesiredSize.Height + Spacing;
            }

            return size;
        }
    }

    public sealed partial class HeaderedControlPanel : SpacedPanel
    {
        public HeaderedControlPanel()
        {
            Spacing = 3;
        }
    }
}
