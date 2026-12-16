#include <windows.h>
#include <unknwn.h>

#include "Ring.h"

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.UI.h>

#include <algorithm>
#include <cmath>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::Numerics::float2;
    using winrt::Windows::Foundation::Numerics::float3;

    namespace
    {
        constexpr double Outer = 2;
        constexpr double Inner = 1;

        double Whole(double width, double scale)
        {
            return std::max(1.0, std::round(width * scale)) / scale;
        }

        winrt::Windows::UI::Color ColorFor(LoomColor color)
        {
            return { uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) };
        }
    }

    double Ring::Around(double scale)
    {
        return Whole(Outer, scale) + Whole(Inner, scale);
    }

    Ring::Ring(Compositor const& compositor, ID2D1Factory1* factory, Paths paths)
        : m_compositor(compositor), m_factory(factory), m_paths(std::move(paths))
    {
        m_root = compositor.CreateShapeVisual();
        m_outer = compositor.CreateColorBrush();
        m_inner = compositor.CreateColorBrush();
    }

    void Ring::Color(RingLook const& look)
    {
        m_outer.Color(ColorFor(look.outer));
        m_inner.Color(ColorFor(look.inner));
    }

    void Ring::Follow(Visual const& anchor)
    {
        if (anchor != m_anchor)
        {
            if (m_sized)
            {
                m_root.StopAnimation(L"Size");
            }
            m_root.ParentForTransform(anchor);
            m_anchor = anchor;
            m_sized = false;
            m_boxes.clear();
        }
    }

    void Ring::Set(std::vector<RingBox> const& boxes, double scale, bool sized)
    {
        if (boxes == m_boxes && scale == m_scale && sized == m_sized)
        {
            return;
        }
        if (m_sized)
        {
            m_root.StopAnimation(L"Size");
        }
        if (sized || m_sized || m_lines.size() != 2 * boxes.size())
        {
            m_root.Shapes().Clear();
            m_lines.assign(2 * boxes.size(), {});
        }
        m_boxes = boxes;
        m_scale = scale;
        m_sized = sized;
        double left = INFINITY;
        double top = INFINITY;
        double right = -INFINITY;
        double bottom = -INFINITY;
        for (auto const& box : boxes)
        {
            left = std::min(left, box.x);
            top = std::min(top, box.y);
            right = std::max(right, box.x + box.width);
            bottom = std::max(bottom, box.y + box.height);
        }
        m_root.Offset({ float(left), float(top), 0 });
        float2 size{ float(right - left), float(bottom - top) };
        if (sized)
        {
            auto grow = m_compositor.CreateExpressionAnimation(L"a.Size+by");
            grow.SetReferenceParameter(L"a", m_anchor);
            grow.SetVector2Parameter(L"by", float2{ size.x, size.y } - m_anchor.Size());
            m_root.StartAnimation(L"Size", grow);
        }
        else
        {
            m_root.Size(size);
        }
        double thick = Whole(Outer, scale);
        double thin = Whole(Inner, scale);
        for (size_t i = 0; i < boxes.size(); ++i)
        {
            auto box = boxes[i];
            box.x -= left;
            box.y -= top;
            Draw(m_lines[2 * i], box, thick, m_outer);
            for (double& corner : box.corners)
            {
                corner = std::max(0.0, corner - thick);
            }
            box.x += thick;
            box.y += thick;
            box.width -= 2 * thick;
            box.height -= 2 * thick;
            Draw(m_lines[2 * i + 1], box, thin, m_inner);
        }
    }

    void Ring::Draw(Line& line, RingBox const& box, double width, CompositionColorBrush const& brush)
    {
        bool even = std::all_of(box.corners, box.corners + 4, [&](double corner) { return corner == box.corners[0]; });
        if (!line.shape)
        {
            line.shape = m_compositor.CreateSpriteShape();
            m_root.Shapes().Append(line.shape);
        }
        if (!even)
        {
            Box shape;
            shape.width = std::max(0.0, box.width);
            shape.height = std::max(0.0, box.height);
            std::copy(box.corners, box.corners + 4, shape.corners);
            std::fill(shape.border, shape.border + 4, width);
            line.shape.Geometry(m_compositor.CreatePathGeometry(m_paths(RingPath(m_factory, shape))));
            line.shape.Offset({ float(box.x), float(box.y) });
            line.shape.FillBrush(brush);
            line.shape.StrokeBrush(nullptr);
            line.box = nullptr;
            return;
        }
        if (!line.box)
        {
            line.box = m_compositor.CreateRoundedRectangleGeometry();
            line.shape.Geometry(line.box);
            line.shape.Offset({});
            line.shape.FillBrush(nullptr);
            line.shape.StrokeBrush(brush);
        }
        line.shape.StrokeThickness(float(width));
        line.box.Offset({ float(box.x + width / 2), float(box.y + width / 2) });
        float2 size{ float(std::max(0.0, box.width - width)), float(std::max(0.0, box.height - width)) };
        float corner = float(std::max(0.0, box.corners[0] - width / 2));
        line.box.CornerRadius({ corner, corner });
        if (m_sized)
        {
            auto grow = m_compositor.CreateExpressionAnimation(L"a.Size+by");
            grow.SetReferenceParameter(L"a", m_anchor);
            grow.SetVector2Parameter(L"by", size - m_anchor.Size());
            line.box.StartAnimation(L"Size", grow);
        }
        else
        {
            line.box.Size(size);
        }
    }
}
