#include "Content.h"

#include "Box.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace loom
{
    namespace
    {
        D2D1_POINT_2F At(LoomPoint const& point)
        {
            return { float(point.x), float(point.y) };
        }

        D2D1_CAP_STYLE CapOf(LoomLineEnd end)
        {
            switch (end)
            {
            case LOOM_LINE_END_ROUND:
                return D2D1_CAP_STYLE_ROUND;
            case LOOM_LINE_END_SQUARE:
                return D2D1_CAP_STYLE_SQUARE;
            default:
                return D2D1_CAP_STYLE_FLAT;
            }
        }

        D2D1_LINE_JOIN JoinOf(LoomLineJoin join)
        {
            switch (join)
            {
            case LOOM_LINE_JOIN_ROUND:
                return D2D1_LINE_JOIN_ROUND;
            case LOOM_LINE_JOIN_FLAT:
                return D2D1_LINE_JOIN_BEVEL;
            default:
                return D2D1_LINE_JOIN_MITER_OR_BEVEL;
            }
        }
    }

    bool PathLook::Stroked() const
    {
        return (line >> 24) != 0 && width > 0 && to > from;
    }

    bool PathLook::Trimmed() const
    {
        return from > 0 || to < 1;
    }

    bool PathLook::Dashed() const
    {
        return dash > 0 && gap > 0;
    }

    bool PathLook::operator==(PathLook const& other) const
    {
        return steps == other.steps && points.size() == other.points.size() &&
            std::equal(points.begin(), points.end(), other.points.begin(),
                [](LoomPoint const& a, LoomPoint const& b) { return a.x == b.x && a.y == b.y; }) &&
            even_odd == other.even_odd && fill == other.fill && line == other.line && width == other.width && end == other.end &&
            join == other.join && from == other.from && to == other.to && dash == other.dash && gap == other.gap &&
            dash_start == other.dash_start;
    }

    Edges EdgesOf(LoomRect const& bounds, LoomRect const& frame)
    {
        auto even = [](double value) { return std::round(value * 1024) / 1024; };
        return { even(bounds.x), even(bounds.y), even(frame.width - bounds.x - bounds.width), even(frame.height - bounds.y - bounds.height) };
    }

    ImageLook ImageOf(LoomImage const& image, LoomRect const& frame)
    {
        return { std::string(image.name.data, image.name.size), image.fit, image.tint, EdgesOf(image.bounds, frame) };
    }

    PathLook PathOf(LoomPath const& path)
    {
        PathLook look;
        look.steps.assign(path.steps, path.steps + path.step_count);
        look.points.assign(path.points, path.points + path.point_count);
        look.even_odd = path.even_odd;
        look.fill = path.fill;
        look.line = path.line;
        look.width = path.line_width;
        look.end = path.line_end;
        look.join = path.line_join;
        look.from = path.line_from;
        look.to = path.line_to;
        look.dash = path.dash;
        look.gap = path.gap;
        look.dash_start = path.dash_start;
        return look;
    }

    std::string Describe(ImageLook const& image)
    {
        char text[64];
        std::snprintf(text, sizeof text, " fit %u tint %08x", image.fit, image.tint);
        return image.name + text;
    }

    std::string Describe(PathLook const& path)
    {
        uint64_t hash = 14695981039346656037ull;
        auto mix = [&](void const* data, size_t size) {
            auto const* bytes = static_cast<unsigned char const*>(data);
            for (size_t i = 0; i < size; ++i)
            {
                hash = (hash ^ bytes[i]) * 1099511628211ull;
            }
        };
        mix(path.steps.data(), path.steps.size());
        mix(path.points.data(), path.points.size() * sizeof(LoomPoint));
        char text[256];
        std::snprintf(text, sizeof text, "%zu steps %016llx%s fill %08x line %08x %g ends %u joins %u from %g to %g dash %g %g %g",
            path.steps.size(), (unsigned long long)hash, path.even_odd ? " even-odd" : "", path.fill, path.line, path.width, path.end,
            path.join, path.from, path.to, path.dash, path.gap, path.dash_start);
        return text;
    }

    D2D1_RECT_F Placed(LoomFit fit, double width, double height, Bitmap const& bitmap)
    {
        double w = bitmap.width;
        double h = bitmap.height;
        if (fit == LOOM_FIT_STRETCH || w <= 0 || h <= 0)
        {
            return D2D1::RectF(0, 0, float(width), float(height));
        }
        if (fit != LOOM_FIT_CENTER)
        {
            double k = fit == LOOM_FIT_FILL ? std::max(width / w, height / h) : std::min(width / w, height / h);
            w *= k;
            h *= k;
        }
        double x = (width - w) / 2;
        double y = (height - h) / 2;
        return D2D1::RectF(float(x), float(y), float(x + w), float(y + h));
    }

    double GlyphSide(LoomFit fit, double width, double height)
    {
        if (!(width > 0) || !(height > 0))
        {
            return 0;
        }
        Bitmap square;
        square.width = square.height = 1;
        auto place = Placed(fit == LOOM_FIT_CENTER ? LOOM_FIT_INSIDE : fit, width, height, square);
        return std::max(double(place.right - place.left), double(place.bottom - place.top));
    }

    winrt::com_ptr<ID2D1PathGeometry> GeometryOf(ID2D1Factory* factory, PathLook const& path)
    {
        winrt::com_ptr<ID2D1PathGeometry> geometry;
        winrt::check_hresult(factory->CreatePathGeometry(geometry.put()));
        winrt::com_ptr<ID2D1GeometrySink> sink;
        winrt::check_hresult(geometry->Open(sink.put()));
        sink->SetFillMode(path.even_odd ? D2D1_FILL_MODE_ALTERNATE : D2D1_FILL_MODE_WINDING);
        bool open = false;
        LoomPoint start{};
        LoomPoint now{};
        size_t at = 0;
        auto begin = [&] {
            if (!open)
            {
                sink->BeginFigure(At(now), D2D1_FIGURE_BEGIN_FILLED);
                open = true;
            }
        };
        for (auto step : path.steps)
        {
            size_t count = step == LOOM_PATH_CURVE ? 3 : step == LOOM_PATH_CLOSE ? 0 : 1;
            if (at + count > path.points.size())
            {
                break;
            }
            switch (step)
            {
            case LOOM_PATH_MOVE:
                if (open)
                {
                    sink->EndFigure(D2D1_FIGURE_END_OPEN);
                    open = false;
                }
                now = start = path.points[at];
                break;
            case LOOM_PATH_LINE:
                begin();
                now = path.points[at];
                sink->AddLine(At(now));
                break;
            case LOOM_PATH_CURVE:
                begin();
                now = path.points[at + 2];
                sink->AddBezier(D2D1::BezierSegment(At(path.points[at]), At(path.points[at + 1]), At(now)));
                break;
            case LOOM_PATH_CLOSE:
                if (open)
                {
                    sink->EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
                now = start;
                break;
            default:
                break;
            }
            at += count;
        }
        if (open)
        {
            sink->EndFigure(D2D1_FIGURE_END_OPEN);
        }
        winrt::check_hresult(sink->Close());
        return geometry;
    }

    double LengthOf(ID2D1Geometry* geometry)
    {
        float length = 0;
        winrt::check_hresult(geometry->ComputeLength(nullptr, &length));
        return length;
    }

    double PathPad(PathLook const& path)
    {
        return path.Stroked() ? path.width * (path.join == LOOM_LINE_JOIN_SHARP ? 5 : 1) : 0;
    }

    void DrawPath(ID2D1RenderTarget* target, ID2D1Factory* factory, PathLook const& path)
    {
        auto geometry = GeometryOf(factory, path);
        winrt::com_ptr<ID2D1SolidColorBrush> brush;
        if (path.fill >> 24)
        {
            winrt::check_hresult(target->CreateSolidColorBrush(ColorOf(path.fill), brush.put()));
            target->FillGeometry(geometry.get(), brush.get());
        }
        if (path.Stroked())
        {
            brush = nullptr;
            winrt::check_hresult(target->CreateSolidColorBrush(ColorOf(path.line), brush.put()));
            auto stroke = StrokeOf(factory, path, LengthOf(geometry.get()));
            target->DrawGeometry(geometry.get(), brush.get(), float(path.width), stroke.get());
        }
    }

    winrt::com_ptr<ID2D1StrokeStyle> StrokeOf(ID2D1Factory* factory, PathLook const& path, double length)
    {
        auto cap = CapOf(path.end);
        D2D1_STROKE_STYLE_PROPERTIES properties =
            D2D1::StrokeStyleProperties(cap, cap, cap, JoinOf(path.join), 10.0f, D2D1_DASH_STYLE_SOLID, 0.0f);
        std::vector<float> dashes;
        if (path.Trimmed())
        {
            double big = 4 * length / path.width + 4;
            dashes = { float((path.to - path.from) * length / path.width), float(big) };
            properties.dashOffset = float(-path.from * length / path.width);
        }
        else if (path.Dashed())
        {
            dashes = { float(path.dash / path.width), float(path.gap / path.width) };
            properties.dashOffset = float(path.dash_start / path.width);
        }
        if (!dashes.empty())
        {
            properties.dashStyle = D2D1_DASH_STYLE_CUSTOM;
        }
        winrt::com_ptr<ID2D1StrokeStyle> style;
        winrt::check_hresult(factory->CreateStrokeStyle(properties, dashes.empty() ? nullptr : dashes.data(), UINT32(dashes.size()), style.put()));
        return style;
    }
}
