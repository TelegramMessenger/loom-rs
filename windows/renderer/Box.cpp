#include "Box.h"

#include <algorithm>

namespace loom
{
    namespace
    {
        struct Rounded
        {
            double x0, y0, x1, y1;
            double rx[4];
            double ry[4];
        };

        Rounded Clamped(Box const& box)
        {
            Rounded shape{ 0, 0, box.width, box.height, {}, {} };
            double most = std::min(box.width, box.height) / 2;
            for (int i = 0; i < 4; ++i)
            {
                shape.rx[i] = shape.ry[i] = std::clamp(box.corners[i], 0.0, std::max(0.0, most));
            }
            return shape;
        }

        Rounded Inset(Rounded const& outer, double left, double top, double right, double bottom)
        {
            Rounded inner{ outer.x0 + left, outer.y0 + top, outer.x1 - right, outer.y1 - bottom, {}, {} };
            double const xs[4] = { left, right, right, left };
            double const ys[4] = { top, top, bottom, bottom };
            for (int i = 0; i < 4; ++i)
            {
                inner.rx[i] = std::max(0.0, outer.rx[i] - xs[i]);
                inner.ry[i] = std::max(0.0, outer.ry[i] - ys[i]);
                if (inner.rx[i] == 0 || inner.ry[i] == 0)
                {
                    inner.rx[i] = inner.ry[i] = 0;
                }
            }
            return inner;
        }

        Rounded Inner(Box const& box)
        {
            auto outer = Clamped(box);
            auto inner = Inset(outer, box.border[0], box.border[1], box.border[2], box.border[3]);
            if (inner.x1 <= inner.x0 || inner.y1 <= inner.y0)
            {
                double x = (outer.x0 + outer.x1) / 2;
                double y = (outer.y0 + outer.y1) / 2;
                return { x, y, x, y, {}, {} };
            }
            return inner;
        }

        struct Outline
        {
            ID2D1GeometrySink* sink;
            double x;
            double y;
            bool stable;

            void Line(double toX, double toY)
            {
                if (stable || toX != x || toY != y)
                {
                    sink->AddLine(D2D1::Point2F(float(toX), float(toY)));
                    x = toX;
                    y = toY;
                }
            }

            void Arc(double toX, double toY, double cornerX, double cornerY)
            {
                if (stable || (toX != x && toY != y))
                {
                    constexpr double k = 0.5522847498307936;
                    sink->AddBezier(D2D1::BezierSegment(D2D1::Point2F(float(x + k * (cornerX - x)), float(y + k * (cornerY - y))),
                        D2D1::Point2F(float(toX + k * (cornerX - toX)), float(toY + k * (cornerY - toY))),
                        D2D1::Point2F(float(toX), float(toY))));
                    x = toX;
                    y = toY;
                }
            }
        };

        void Figure(ID2D1GeometrySink* sink, bool stable, Rounded const& r)
        {
            sink->BeginFigure(D2D1::Point2F(float(r.x0 + r.rx[0]), float(r.y0)), D2D1_FIGURE_BEGIN_FILLED);
            Outline outline{ sink, r.x0 + r.rx[0], r.y0, stable };
            outline.Line(r.x1 - r.rx[1], r.y0);
            outline.Arc(r.x1, r.y0 + r.ry[1], r.x1, r.y0);
            outline.Line(r.x1, r.y1 - r.ry[2]);
            outline.Arc(r.x1 - r.rx[2], r.y1, r.x1, r.y1);
            outline.Line(r.x0 + r.rx[3], r.y1);
            outline.Arc(r.x0, r.y1 - r.ry[3], r.x0, r.y1);
            outline.Line(r.x0, r.y0 + r.ry[0]);
            outline.Arc(r.x0 + r.rx[0], r.y0, r.x0, r.y0);
            sink->EndFigure(D2D1_FIGURE_END_CLOSED);
        }

        template <typename... Shapes>
        winrt::com_ptr<ID2D1PathGeometry> Path(ID2D1Factory* factory, bool stable, Shapes const&... shapes)
        {
            winrt::com_ptr<ID2D1PathGeometry> path;
            winrt::check_hresult(factory->CreatePathGeometry(path.put()));
            winrt::com_ptr<ID2D1GeometrySink> sink;
            winrt::check_hresult(path->Open(sink.put()));
            sink->SetFillMode(D2D1_FILL_MODE_ALTERNATE);
            (Figure(sink.get(), stable, shapes), ...);
            winrt::check_hresult(sink->Close());
            return path;
        }
    }

    bool Box::Rounded() const
    {
        return corners[0] > 0 || corners[1] > 0 || corners[2] > 0 || corners[3] > 0;
    }

    bool Box::Bordered() const
    {
        return (shaded || (line >> 24) != 0) && (border[0] > 0 || border[1] > 0 || border[2] > 0 || border[3] > 0);
    }

    bool Box::Inside() const
    {
        return inside && (border[0] > 0 || border[1] > 0 || border[2] > 0 || border[3] > 0);
    }

    bool Box::Solid() const
    {
        return (background >> 24) == 255 && (!Inside() || ((line >> 24) == 255 && !shaded && !Dashed()));
    }

    bool Box::UniformCorners() const
    {
        return corners[0] == corners[1] && corners[1] == corners[2] && corners[2] == corners[3];
    }

    bool Box::UniformBorder() const
    {
        return border[0] == border[1] && border[1] == border[2] && border[2] == border[3];
    }

    bool Box::Dashed() const
    {
        return dash > 0 && gap > 0 && border[0] > 0 && UniformBorder();
    }

    bool Box::Plain() const
    {
        return !Rounded() && !Bordered() && !Inside() && !clips;
    }

    Box BoxOf(LoomItem const& item)
    {
        Box box;
        box.width = item.frame.width;
        box.height = item.frame.height;
        if (auto const* style = item.style)
        {
            box.background = (style->background >> 24) ? style->background : 0;
            std::copy(std::begin(style->corners), std::end(style->corners), box.corners);
            box.clips = style->clips;
            if (auto const* border = style->border)
            {
                box.line = border->color;
                box.border[0] = border->left;
                box.border[1] = border->top;
                box.border[2] = border->right;
                box.border[3] = border->bottom;
                box.inside = border->background_inside;
                box.dash = border->dash;
                box.gap = border->gap;
                box.dash_start = border->dash_start;
                box.shaded = border->gradient && border->gradient->stop_count > 0;
            }
        }
        return box;
    }

    bool SameLook(Box const& a, Box const& b)
    {
        return a.width == b.width && a.height == b.height && std::equal(a.corners, a.corners + 4, b.corners) &&
            std::equal(a.border, a.border + 4, b.border) && a.background == b.background && a.line == b.line && a.clips == b.clips &&
            a.inside == b.inside && a.shaded == b.shaded && a.dash == b.dash && a.gap == b.gap && a.dash_start == b.dash_start;
    }

    winrt::com_ptr<ID2D1PathGeometry> OuterPath(ID2D1Factory* factory, Box const& box, bool stable)
    {
        return Path(factory, stable, Clamped(box));
    }

    winrt::com_ptr<ID2D1PathGeometry> InnerPath(ID2D1Factory* factory, Box const& box, bool stable)
    {
        return Path(factory, stable, Inner(box));
    }

    winrt::com_ptr<ID2D1PathGeometry> RingPath(ID2D1Factory* factory, Box const& box, bool stable)
    {
        auto outer = Clamped(box);
        auto inner = Inner(box);
        if (!stable && inner.x1 == inner.x0)
        {
            return Path(factory, false, outer);
        }
        return Path(factory, stable, outer, inner);
    }

    winrt::com_ptr<ID2D1PathGeometry> AroundPath(ID2D1Factory* factory, Box const& box, bool inner, double reach, bool stable)
    {
        return Path(factory, stable, Rounded{ -reach, -reach, box.width + reach, box.height + reach, {}, {} }, inner ? Inner(box) : Clamped(box));
    }

    winrt::com_ptr<ID2D1PathGeometry> MiddlePath(ID2D1Factory* factory, Box const& box, bool stable)
    {
        double half = box.border[0] / 2;
        return Path(factory, stable, Inset(Clamped(box), half, half, half, half));
    }

    winrt::com_ptr<ID2D1StrokeStyle> DashStroke(ID2D1Factory* factory, Box const& box)
    {
        double width = box.border[0];
        float const dashes[2] = { float(box.dash / width), float(box.gap / width) };
        auto properties = D2D1::StrokeStyleProperties(D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
            D2D1_LINE_JOIN_MITER_OR_BEVEL, 10.0f, D2D1_DASH_STYLE_CUSTOM, float(box.dash_start / width));
        winrt::com_ptr<ID2D1StrokeStyle> style;
        winrt::check_hresult(factory->CreateStrokeStyle(properties, dashes, 2, style.put()));
        return style;
    }

    D2D1_COLOR_F ColorOf(LoomColor color)
    {
        return { float((color >> 16) & 255) / 255.0f, float((color >> 8) & 255) / 255.0f, float(color & 255) / 255.0f,
            float(color >> 24) / 255.0f };
    }

    void DrawBox(ID2D1RenderTarget* target, ID2D1Factory* factory, ID2D1SolidColorBrush* brush, Box const& box)
    {
        if (box.background)
        {
            brush->SetColor(ColorOf(box.background));
            if (box.Inside())
            {
                target->FillGeometry(InnerPath(factory, box).get(), brush);
            }
            else if (box.Rounded())
            {
                target->FillGeometry(OuterPath(factory, box).get(), brush);
            }
            else
            {
                target->FillRectangle(D2D1::RectF(0, 0, float(box.width), float(box.height)), brush);
            }
        }
        if (box.Dashed())
        {
            brush->SetColor(ColorOf(box.line));
            target->DrawGeometry(MiddlePath(factory, box).get(), brush, float(box.border[0]), DashStroke(factory, box).get());
        }
        else if (box.Bordered())
        {
            brush->SetColor(ColorOf(box.line));
            target->FillGeometry(RingPath(factory, box).get(), brush);
        }
    }
}
