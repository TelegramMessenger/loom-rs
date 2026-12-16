#pragma once

#include <d2d1_1.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/base.h>

#include "Box.h"
#include "UIFlavor.h"
#include "loom.h"

#include <functional>
#include <vector>

namespace loom
{
    struct RingLook
    {
        LoomColor outer = 0xe4000000;
        LoomColor inner = 0xb3ffffff;

        static RingLook Dark()
        {
            return { 0xffffffff, 0xb3000000 };
        }
    };

    struct RingBox
    {
        double x = 0;
        double y = 0;
        double width = 0;
        double height = 0;
        double corners[4] = {};

        bool operator==(RingBox const&) const = default;
    };

    class Ring
    {
    public:
        using Paths = std::function<winrt::UIComposition::CompositionPath(winrt::com_ptr<ID2D1PathGeometry> const&)>;

        Ring(winrt::UIComposition::Compositor const& compositor, ID2D1Factory1* factory, Paths paths);

        winrt::UIComposition::ShapeVisual const& Root() const
        {
            return m_root;
        }

        static double Around(double scale);

        void Color(RingLook const& look);
        void Follow(winrt::UIComposition::Visual const& anchor);
        void Set(std::vector<RingBox> const& boxes, double scale, bool sized);

    private:
        struct Line
        {
            winrt::UIComposition::CompositionSpriteShape shape{ nullptr };
            winrt::UIComposition::CompositionRoundedRectangleGeometry box{ nullptr };
        };

        void Draw(Line& line, RingBox const& box, double width, winrt::UIComposition::CompositionColorBrush const& brush);

        winrt::UIComposition::Compositor m_compositor;
        ID2D1Factory1* m_factory;
        Paths m_paths;
        winrt::UIComposition::ShapeVisual m_root{ nullptr };
        winrt::UIComposition::CompositionColorBrush m_outer{ nullptr };
        winrt::UIComposition::CompositionColorBrush m_inner{ nullptr };
        winrt::UIComposition::Visual m_anchor{ nullptr };
        std::vector<Line> m_lines;
        std::vector<RingBox> m_boxes;
        double m_scale = 0;
        bool m_sized = false;
    };
}
