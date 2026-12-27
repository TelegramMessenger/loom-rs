#pragma once

#include <array>
#include <memory>
#include <string>
#include <vector>

#include "Box.h"
#include "Content.h"
#include "Text.h"
#include "loom.h"

namespace loom
{
    using Matrix = std::array<double, 16>;

    struct Gradient
    {
        LoomGradientKind kind = LOOM_GRADIENT_LINEAR;
        LoomPoint start{};
        LoomPoint end{};
        std::vector<LoomStop> stops;

        bool operator==(Gradient const& other) const;
    };

    struct Along
    {
        double share = 0;
        double points = 0;

        double At(double size) const;
    };

    struct Shade
    {
        LoomEdge from = LOOM_EDGE_TOP;
        double length = 0;
        bool share = false;
        std::vector<LoomStop> stops;

        bool Upright() const;
        Along Start() const;
        Along End() const;
        bool operator==(Shade const& other) const;
    };

    struct Shadow
    {
        LoomColor color = 0;
        double opacity = 0;
        double radius = 0;
        double x = 0;
        double y = 0;

        bool operator==(Shadow const& other) const = default;
    };

    struct Extra
    {
        Matrix matrix{};
        Gradient fill;
        Shade shade;
        std::string material;
        Shadow cast;
        ImageLook image;
        PathLook path;
        TextLook text;
    };

    struct Rare
    {
        std::shared_ptr<Extra const> extra;

        Matrix const& Transform() const;
        Gradient const& Fill() const;
        Shade const& Edge() const;
        std::string const& Material() const;
        Shadow const& Cast() const;
        ImageLook const& Image() const;
        PathLook const& Path() const;
        TextLook const& Text() const;
    };

    enum class Holds
    {
        Nothing,
        Image,
        Path,
        Text,
    };

    struct Look : Rare
    {
        Box box;
        Holds holds = Holds::Nothing;
        double opacity = 1;
        LoomPoint offset{};
        double blur = 0;
        bool gradient = false;
        bool shadow = false;
        bool turned = false;
        bool moved = false;
        bool hides_back = false;

        bool Solid() const;
    };

    Look LookOf(LoomItem const& item);
    bool NeedsVisual(LoomItem const& item, bool first, Look const& look);

    Matrix Identity();
    Matrix Translation(double x, double y);
    LoomPoint ScaleOf(Matrix const& m);
    Matrix Multiply(Matrix const& a, Matrix const& b);
    bool IsIdentity(Matrix const& m);
    bool IsAffine(Matrix const& m);
    bool FacesFront(Matrix const& m, double width, double height);

    void DrawConic(Gradient const& gradient, uint32_t width, uint32_t height, uint32_t* pixels);
    uint32_t Premultiplied(LoomColor color);
}
