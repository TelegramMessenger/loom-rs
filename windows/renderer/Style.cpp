#include "Style.h"

#include <algorithm>
#include <cmath>
#include <numbers>

namespace loom
{
    namespace
    {
        double Radians(double degrees)
        {
            return degrees * std::numbers::pi / 180.0;
        }

        Matrix Turn(double degrees)
        {
            double c = std::cos(Radians(degrees));
            double s = std::sin(Radians(degrees));
            auto m = Identity();
            m[0] = c;
            m[1] = s;
            m[4] = -s;
            m[5] = c;
            return m;
        }

        Matrix TiltX(double degrees)
        {
            double c = std::cos(Radians(degrees));
            double s = std::sin(Radians(degrees));
            auto m = Identity();
            m[5] = c;
            m[6] = s;
            m[9] = -s;
            m[10] = c;
            return m;
        }

        Matrix TiltY(double degrees)
        {
            double c = std::cos(Radians(degrees));
            double s = std::sin(Radians(degrees));
            auto m = Identity();
            m[0] = c;
            m[2] = -s;
            m[8] = s;
            m[10] = c;
            return m;
        }

        uint8_t Channel(double value)
        {
            return uint8_t(std::clamp(std::lround(value), 0l, 255l));
        }
    }

    namespace
    {
        Extra const& Plain()
        {
            static Extra const plain{ Identity(), {}, {}, {}, {}, {} };
            return plain;
        }
    }

    Matrix const& Rare::Transform() const
    {
        return (extra ? *extra : Plain()).matrix;
    }

    Gradient const& Rare::Fill() const
    {
        return (extra ? *extra : Plain()).fill;
    }

    Shade const& Rare::Edge() const
    {
        return (extra ? *extra : Plain()).shade;
    }

    std::string const& Rare::Material() const
    {
        return (extra ? *extra : Plain()).material;
    }

    Shadow const& Rare::Cast() const
    {
        return (extra ? *extra : Plain()).cast;
    }

    ImageLook const& Rare::Image() const
    {
        return (extra ? *extra : Plain()).image;
    }

    PathLook const& Rare::Path() const
    {
        return (extra ? *extra : Plain()).path;
    }

    TextLook const& Rare::Text() const
    {
        return (extra ? *extra : Plain()).text;
    }

    bool Look::Solid() const
    {
        auto opaque = [](LoomStop const& stop) { return (stop.color >> 24) == 255; };
        bool filled = (box.background >> 24) == 255 || (gradient && std::ranges::all_of(Fill().stops, opaque));
        return filled && (!box.Inside() || ((box.line >> 24) == 255 && !box.shaded && !box.Dashed()));
    }

    bool Gradient::operator==(Gradient const& other) const
    {
        return kind == other.kind && start.x == other.start.x && start.y == other.start.y && end.x == other.end.x &&
            end.y == other.end.y && stops.size() == other.stops.size() &&
            std::equal(stops.begin(), stops.end(), other.stops.begin(),
                [](LoomStop const& a, LoomStop const& b) { return a.at == b.at && a.color == b.color; });
    }

    double Along::At(double size) const
    {
        return share * size + points;
    }

    bool Shade::Upright() const
    {
        return from == LOOM_EDGE_TOP || from == LOOM_EDGE_BOTTOM;
    }

    Along Shade::Start() const
    {
        return { from == LOOM_EDGE_BOTTOM || from == LOOM_EDGE_RIGHT ? 1.0 : 0.0, 0 };
    }

    Along Shade::End() const
    {
        auto end = Start();
        double way = end.share == 1 ? -length : length;
        (share ? end.share : end.points) += way;
        return end;
    }

    bool Shade::operator==(Shade const& other) const
    {
        return from == other.from && length == other.length && share == other.share && stops.size() == other.stops.size() &&
            std::equal(stops.begin(), stops.end(), other.stops.begin(),
                [](LoomStop const& a, LoomStop const& b) { return a.at == b.at && a.color == b.color; });
    }

    Matrix Identity()
    {
        return { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
    }

    Matrix Multiply(Matrix const& a, Matrix const& b)
    {
        Matrix m{};
        for (int row = 0; row < 4; ++row)
        {
            for (int column = 0; column < 4; ++column)
            {
                double sum = 0;
                for (int k = 0; k < 4; ++k)
                {
                    sum += a[row * 4 + k] * b[k * 4 + column];
                }
                m[row * 4 + column] = sum;
            }
        }
        return m;
    }

    Matrix Translation(double x, double y)
    {
        auto m = Identity();
        m[12] = x;
        m[13] = y;
        return m;
    }

    LoomPoint ScaleOf(Matrix const& m)
    {
        auto length = [](double a, double b, double c) {
            double l = std::sqrt(a * a + b * b + c * c);
            return l > 0.01 && std::isfinite(l) ? l : 1.0;
        };
        return { length(m[0], m[1], m[2]), length(m[4], m[5], m[6]) };
    }

    bool FacesFront(Matrix const& m, double width, double height)
    {
        auto project = [&](double x, double y) {
            double w = x * m[3] + y * m[7] + m[15];
            return LoomPoint{ (x * m[0] + y * m[4] + m[12]) / w, (x * m[1] + y * m[5] + m[13]) / w };
        };
        auto a = project(0, 0);
        auto b = project(std::max(width, 1.0), 0);
        auto c = project(0, std::max(height, 1.0));
        return (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x) >= 0;
    }

    bool IsIdentity(Matrix const& m)
    {
        return m == Identity();
    }

    bool IsAffine(Matrix const& m)
    {
        return m[2] == 0 && m[3] == 0 && m[6] == 0 && m[7] == 0 && m[8] == 0 && m[9] == 0 && m[10] == 1 && m[11] == 0 && m[14] == 0 &&
            m[15] == 1;
    }

    Look LookOf(LoomItem const& item)
    {
        Look look;
        look.box = BoxOf(item);
        std::shared_ptr<Extra> extra;
        auto rare = [&]() -> Extra& {
            if (!extra)
            {
                extra = std::make_shared<Extra>();
                extra->matrix = Identity();
            }
            return *extra;
        };
        if (item.kind == LOOM_ITEM_IMAGE && item.as.image && item.as.image->name.size > 0)
        {
            look.holds = Holds::Image;
            rare().image = ImageOf(*item.as.image, item.frame);
        }
        else if (item.kind == LOOM_ITEM_PATH && item.as.path && item.as.path->step_count > 0)
        {
            look.holds = Holds::Path;
            rare().path = PathOf(*item.as.path);
        }
        else if (item.kind == LOOM_ITEM_TEXT && item.as.text && item.as.text->run_count > 0)
        {
            look.holds = Holds::Text;
            rare().text = TextOf(*item.as.text);
        }
        auto const* style = item.style;
        if (!style)
        {
            look.extra = std::move(extra);
            return look;
        }
        if (auto const* gradient = style->gradient; gradient && gradient->stop_count > 0)
        {
            look.gradient = true;
            auto& fill = rare().fill;
            fill.kind = gradient->kind;
            fill.start = gradient->start;
            fill.end = gradient->end;
            fill.stops.assign(gradient->stops, gradient->stops + gradient->stop_count);
        }
        if (look.box.shaded)
        {
            auto const& gradient = *style->border->gradient;
            auto& shade = rare().shade;
            shade.from = gradient.from;
            shade.length = gradient.length;
            shade.share = gradient.share;
            shade.stops.assign(gradient.stops, gradient.stops + gradient.stop_count);
        }
        if (style->material.size > 0)
        {
            rare().material.assign(style->material.data, style->material.size);
        }
        auto fades = [&] {
            return std::any_of(item.animations, item.animations + item.animation_count,
                [](LoomAnimation const& animation) { return animation.property == LOOM_PROPERTY_SHADOW; });
        };
        if (auto const* shadow = style->shadow; shadow && (shadow->color >> 24) && (shadow->opacity > 0 || fades()))
        {
            look.shadow = true;
            rare().cast = { shadow->color, shadow->opacity, shadow->radius, shadow->x, shadow->y };
        }
        look.opacity = style->opacity * style->fade;
        look.offset = { style->offset.x + style->shift.x, style->offset.y + style->shift.y };
        look.moved = look.offset.x != 0 || look.offset.y != 0;
        look.hides_back = style->hides_back;
        look.blur = style->blur > 0 ? style->blur : 0;

        auto m = Identity();
        if (style->matrix)
        {
            std::copy(style->matrix, style->matrix + 16, m.begin());
        }
        if (style->tilt.x != 0)
        {
            m = Multiply(m, TiltX(style->tilt.x));
        }
        if (style->tilt.y != 0)
        {
            m = Multiply(m, TiltY(style->tilt.y));
        }
        if (style->perspective > 0)
        {
            auto p = Identity();
            p[11] = -1.0 / style->perspective;
            m = Multiply(m, p);
        }
        if (style->rotation != 0)
        {
            m = Multiply(m, Turn(style->rotation));
        }
        double sx = style->scale.x * style->grow.x;
        double sy = style->scale.y * style->grow.y;
        if (sx != 1 || sy != 1)
        {
            auto s = Identity();
            s[0] = sx;
            s[5] = sy;
            m = Multiply(m, s);
        }
        if (!IsIdentity(m) || style->mirrored)
        {
            double ax = style->anchor.x * item.frame.width;
            double ay = style->anchor.y * item.frame.height;
            m = Multiply(Multiply(Translation(-ax, -ay), m), Translation(ax, ay));
            if (style->mirrored)
            {
                auto mirror = Translation(item.frame.width, 0);
                mirror[0] = -1;
                m = Multiply(mirror, m);
            }
            look.turned = true;
            rare().matrix = m;
        }
        look.extra = std::move(extra);
        return look;
    }

    bool NeedsVisual(LoomItem const& item, Look const& look)
    {
        return item.parent == LOOM_NO_INDEX || item.kind != LOOM_ITEM_GROUP || look.box.background || look.box.Bordered() ||
            look.box.clips || look.gradient || !look.Material().empty() || look.shadow || look.opacity != 1 || look.moved ||
            look.turned || look.hides_back || look.blur > 0 || item.animation_count > 0 || item.sticky || item.lift ||
            (item.flags & (LOOM_IS_LEAVING | LOOM_IS_LANDING));
    }

    uint32_t Premultiplied(LoomColor color)
    {
        uint32_t a = color >> 24;
        auto scale = [a](uint32_t c) { return (c * a + 127) / 255; };
        return (a << 24) | (scale((color >> 16) & 255) << 16) | (scale((color >> 8) & 255) << 8) | scale(color & 255);
    }

    void DrawConic(Gradient const& gradient, uint32_t width, uint32_t height, uint32_t* pixels)
    {
        double cx = gradient.start.x * width;
        double cy = gradient.start.y * height;
        double from = std::atan2((gradient.end.y - gradient.start.y) * height, (gradient.end.x - gradient.start.x) * width);
        auto const& stops = gradient.stops;
        for (uint32_t y = 0; y < height; ++y)
        {
            for (uint32_t x = 0; x < width; ++x)
            {
                double turn = (std::atan2(y + 0.5 - cy, x + 0.5 - cx) - from) / (2 * std::numbers::pi);
                turn -= std::floor(turn);
                LoomColor color = stops.back().color;
                if (turn <= stops.front().at)
                {
                    color = stops.front().color;
                }
                else
                {
                    for (size_t i = 1; i < stops.size(); ++i)
                    {
                        if (turn <= stops[i].at)
                        {
                            auto const& a = stops[i - 1];
                            auto const& b = stops[i];
                            double t = b.at > a.at ? (turn - a.at) / (b.at - a.at) : 1;
                            auto mix = [&](int shift) {
                                return Channel(((a.color >> shift) & 255) * (1 - t) + ((b.color >> shift) & 255) * t);
                            };
                            color = (uint32_t(mix(24)) << 24) | (uint32_t(mix(16)) << 16) | (uint32_t(mix(8)) << 8) | mix(0);
                            break;
                        }
                    }
                }
                pixels[size_t(y) * width + x] = Premultiplied(color);
            }
        }
    }
}
