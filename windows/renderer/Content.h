#pragma once

#include <d2d1_1.h>
#include <winrt/base.h>

#include "loom.h"

#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace loom
{
    struct Bitmap
    {
        uint32_t width = 0;
        uint32_t height = 0;
        std::vector<uint32_t> pixels;
        std::string glyph;
        std::string family;
        double size = 0;
    };

    using Images = std::function<std::shared_ptr<Bitmap const>(std::string const& name)>;

    inline constexpr LoomColor UntintedGlyph = 0xff000000u;

    struct Edges
    {
        double left = 0;
        double top = 0;
        double right = 0;
        double bottom = 0;

        bool operator==(Edges const& other) const = default;
    };

    Edges EdgesOf(LoomRect const& bounds, LoomRect const& frame);

    struct ImageLook
    {
        std::string name;
        LoomFit fit = LOOM_FIT_INSIDE;
        LoomColor tint = 0;
        Edges edges;

        bool operator==(ImageLook const& other) const = default;
    };

    struct PathLook
    {
        std::vector<LoomPathStep> steps;
        std::vector<LoomPoint> points;
        bool even_odd = false;
        LoomColor fill = 0;
        LoomColor line = 0;
        double width = 0;
        LoomLineEnd end = LOOM_LINE_END_FLAT;
        LoomLineJoin join = LOOM_LINE_JOIN_SHARP;
        double from = 0;
        double to = 1;
        double dash = 0;
        double gap = 0;
        double dash_start = 0;

        bool Stroked() const;
        bool Trimmed() const;
        bool Dashed() const;
        bool operator==(PathLook const& other) const;
    };

    ImageLook ImageOf(LoomImage const& image, LoomRect const& frame);
    PathLook PathOf(LoomPath const& path);
    std::string Describe(ImageLook const& image);
    std::string Describe(PathLook const& path);

    D2D1_RECT_F Placed(LoomFit fit, double width, double height, Bitmap const& bitmap);
    double GlyphSide(LoomFit fit, double width, double height);
    winrt::com_ptr<ID2D1PathGeometry> GeometryOf(ID2D1Factory* factory, PathLook const& path);
    winrt::com_ptr<ID2D1StrokeStyle> StrokeOf(ID2D1Factory* factory, PathLook const& path, double length);
    double LengthOf(ID2D1Geometry* geometry);
    void DrawPath(ID2D1RenderTarget* target, ID2D1Factory* factory, PathLook const& path);
    double PathPad(PathLook const& path);
}
