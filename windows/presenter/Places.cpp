#include "Places.h"

#include <algorithm>
#include <vector>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIControls;

    using winrt::UIMedia::VisualTreeHelper;

    namespace
    {
        constexpr double Slack = 0.5;

        FrameworkElement Above(DependencyObject const& element)
        {
            return VisualTreeHelper::GetParent(element).try_as<FrameworkElement>();
        }

        std::vector<UIElement> Branch(FrameworkElement const& element)
        {
            std::vector<UIElement> branch;
            for (auto at = element; at; at = Above(at))
            {
                branch.push_back(at);
            }
            return branch;
        }

        bool IsRound(CornerRadius const& corners)
        {
            return corners.TopLeft > 0 || corners.TopRight > 0 || corners.BottomRight > 0 || corners.BottomLeft > 0;
        }

        CornerRadius CornersOf(FrameworkElement const& element)
        {
            if (auto border = element.try_as<Border>())
            {
                return border.CornerRadius();
            }
            if (auto grid = element.try_as<Grid>())
            {
                return grid.CornerRadius();
            }
            if (auto stack = element.try_as<StackPanel>())
            {
                return stack.CornerRadius();
            }
            if (auto panel = element.try_as<RelativePanel>())
            {
                return panel.CornerRadius();
            }
            if (auto presenter = element.try_as<ContentPresenter>())
            {
                return presenter.CornerRadius();
            }
            return {};
        }

        bool Overflows(FrameworkElement const& element)
        {
            auto slot = Primitives::LayoutInformation::GetLayoutSlot(element);
            auto margin = element.Margin();
            return element.ActualWidth() > slot.Width - margin.Left - margin.Right + Slack ||
                element.ActualHeight() > slot.Height - margin.Top - margin.Bottom + Slack;
        }

        bool Clips(FrameworkElement const& element)
        {
            return element.Clip() || IsRound(CornersOf(element)) || Overflows(element);
        }

        bool HasWindow(XamlRoot const& root, FrameworkElement const& element)
        {
            for (auto const& popup : VisualTreeHelper::GetOpenPopupsForXamlRoot(root))
            {
                if (popup.Child() == element)
                {
                    return !popup.IsConstrainedToRootBounds();
                }
            }
            return false;
        }

        LoomRect Bounds(FrameworkElement const& element, winrt::Windows::Foundation::Rect const& inside)
        {
            auto at = element.TransformToVisual(nullptr).TransformBounds(inside);
            return { at.X, at.Y, at.Width, at.Height };
        }

        winrt::Windows::Foundation::Rect Whole(FrameworkElement const& element)
        {
            return { 0, 0, float(element.ActualWidth()), float(element.ActualHeight()) };
        }

        int OrderOf(Panel const& panel, UIElement const& child)
        {
            uint32_t index = 0;
            return panel.Children().IndexOf(child, index) ? int(index) : -1;
        }
    }

    bool IsInWindow(FrameworkElement const& element)
    {
        if (element.IsLoaded())
        {
            return true;
        }
        auto top = element;
        while (auto above = Above(top))
        {
            top = above;
        }
        return top != element && top.IsLoaded();
    }

    bool IsScrolled(FrameworkElement const& element)
    {
        auto root = element.XamlRoot();
        auto content = root ? root.Content() : nullptr;
        for (auto at = element; at && at != content; at = Above(at))
        {
            if (at.try_as<ScrollContentPresenter>() || at.try_as<Primitives::ScrollPresenter>())
            {
                return true;
            }
        }
        return false;
    }

    LoomRect PlaceOf(FrameworkElement const& element)
    {
        return Bounds(element, Whole(element));
    }

    Clipper ClipperOf(FrameworkElement const& element)
    {
        auto root = element.XamlRoot();
        auto content = root ? root.Content() : nullptr;
        for (auto at = element; at && at != content; at = Above(at))
        {
            if (Clips(at))
            {
                auto clip = at.Clip();
                return { at, Bounds(at, clip ? clip.Rect() : Whole(at)) };
            }
            auto above = Above(at);
            if (above && !Above(above) && HasWindow(root, at))
            {
                return { at, Bounds(at, Whole(at)) };
            }
        }
        return {};
    }

    bool IsInside(FrameworkElement const& element, FrameworkElement const& around)
    {
        for (auto at = element; at; at = Above(at))
        {
            if (at == around)
            {
                return true;
            }
        }
        return false;
    }

    bool IsInside(LoomRect const& place, LoomRect const& around)
    {
        return place.x >= around.x - Slack && place.y >= around.y - Slack && place.x + place.width <= around.x + around.width + Slack &&
            place.y + place.height <= around.y + around.height + Slack;
    }

    void Raised::Above(FrameworkElement const& element, FrameworkElement const& other)
    {
        auto mine = Branch(element);
        auto theirs = Branch(other);
        while (mine.size() > 1 && theirs.size() > 1 && mine[mine.size() - 2] == theirs[theirs.size() - 2])
        {
            mine.pop_back();
            theirs.pop_back();
        }
        if (mine.size() < 2 || theirs.size() < 2 || mine.back() != theirs.back())
        {
            return;
        }
        auto panel = mine.back().try_as<Panel>();
        auto branch = mine[mine.size() - 2];
        auto covers = theirs[theirs.size() - 2];
        if (!panel)
        {
            return;
        }
        int over = Canvas::GetZIndex(covers);
        int now = Canvas::GetZIndex(branch);
        if (now > over || (now == over && OrderOf(panel, branch) > OrderOf(panel, covers)))
        {
            return;
        }
        if (m_branch.get() != branch)
        {
            Lower();
            m_before = branch.ReadLocalValue(Canvas::ZIndexProperty());
            m_branch = branch;
        }
        m_order = over + 1;
        Canvas::SetZIndex(branch, m_order);
    }

    void Raised::Lower()
    {
        auto branch = std::exchange(m_branch, nullptr).get();
        auto before = std::exchange(m_before, nullptr);
        if (!branch || Canvas::GetZIndex(branch) != m_order)
        {
            return;
        }
        if (before == DependencyProperty::UnsetValue())
        {
            branch.ClearValue(Canvas::ZIndexProperty());
        }
        else
        {
            branch.SetValue(Canvas::ZIndexProperty(), before);
        }
    }
}
