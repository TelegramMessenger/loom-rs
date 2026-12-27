#include "Motion.h"

#include <algorithm>
#include <cmath>

namespace loom
{
    namespace
    {
        bool SameKey(LoomKeyFrame const& a, LoomKeyFrame const& b)
        {
            return a.at == b.at && std::equal(a.value, a.value + 4, b.value) && a.curve.kind == b.curve.kind &&
                std::equal(a.curve.values, a.curve.values + 4, b.curve.values);
        }

        std::array<double, 4> Sample(std::vector<LoomKeyFrame> const& keys, double x)
        {
            size_t next = 1;
            while (next < keys.size() - 1 && keys[next].at <= x)
            {
                ++next;
            }
            auto const& a = keys[next - 1];
            auto const& b = keys[next];
            double span = b.at - a.at;
            double progress = span > 0 ? loom_curve_at(&a.curve, (x - a.at) / span) : 1.0;
            std::array<double, 4> out{};
            for (int c = 0; c < 4; ++c)
            {
                out[c] = a.value[c] + (b.value[c] - a.value[c]) * progress;
            }
            return out;
        }

        LoomStyle Plain()
        {
            LoomStyle style{};
            style.opacity = 1;
            style.fade = 1;
            style.anchor = { 0.5, 0.5 };
            style.scale = { 1, 1 };
            style.grow = { 1, 1 };
            return style;
        }

        uint8_t Channel(double v)
        {
            return uint8_t(std::clamp(std::lround(v * 255.0), 0l, 255l));
        }
    }

    double Track::End() const
    {
        return start + duration * times;
    }

    bool Track::operator==(Track const& other) const
    {
        return id == other.id && property == other.property && components == other.components && reverses == other.reverses && holds == other.holds &&
            start == other.start && duration == other.duration && times == other.times &&
            std::equal(keys.begin(), keys.end(), other.keys.begin(), other.keys.end(), SameKey);
    }

    bool Track::Resizes() const
    {
        auto moves = [&](LoomKeyFrame const& key, int c) { return (components & (1 << c)) && std::abs(key.value[c]) > 1e-4; };
        return property == LOOM_PROPERTY_FRAME && std::ranges::any_of(keys, [&](LoomKeyFrame const& key) { return moves(key, 2) || moves(key, 3); });
    }

    Tracks TracksOf(LoomItem const& item)
    {
        if (item.animation_count == 0)
        {
            return nullptr;
        }
        auto tracks = std::make_shared<std::vector<Track>>();
        tracks->reserve(item.animation_count);
        for (size_t i = 0; i < item.animation_count; ++i)
        {
            auto const& a = item.animations[i];
            if (a.key_count < 2 || !(a.duration > 0) || !(a.times > 0))
            {
                continue;
            }
            Track track;
            track.id = a.id;
            track.property = a.property;
            track.components = a.components;
            track.reverses = a.reverses;
            track.holds = (item.flags & LOOM_IS_LEAVING) != 0;
            track.start = a.start;
            track.duration = a.duration;
            track.times = a.times;
            track.keys.assign(a.keys, a.keys + a.key_count);
            tracks->push_back(std::move(track));
        }
        if (tracks->empty())
        {
            return nullptr;
        }
        return tracks;
    }

    bool SameTracks(Tracks const& a, Tracks const& b)
    {
        if (a == b)
        {
            return true;
        }
        if (!a || !b)
        {
            return false;
        }
        return *a == *b;
    }

    bool ValueAt(Track const& track, double now, std::array<double, 4>& value)
    {
        if (now >= track.End())
        {
            if (!track.holds)
            {
                return false;
            }
            value = Sample(track.keys, EndPoint(track));
            return true;
        }
        if (now <= track.start)
        {
            std::copy(track.keys.front().value, track.keys.front().value + 4, value.begin());
            return true;
        }
        double t = (now - track.start) / track.duration;
        double cycle = std::floor(t);
        double x = t - cycle;
        if (track.reverses && std::fmod(cycle, 2.0) == 1.0)
        {
            x = 1.0 - x;
        }
        value = Sample(track.keys, x);
        return true;
    }

    double KeyValue(Track const& track, double x, int component)
    {
        return Sample(track.keys, x)[component];
    }

    double EndPoint(Track const& track)
    {
        double cycles = std::isinf(track.times) ? 1 : track.times;
        double cycle = std::ceil(cycles) - 1;
        double x = cycles - cycle;
        return track.reverses && std::fmod(cycle, 2.0) == 1.0 ? 1.0 - x : x;
    }

    LoomColor ColorFrom(double const* argb)
    {
        return (LoomColor(Channel(argb[0])) << 24) | (LoomColor(Channel(argb[1])) << 16) | (LoomColor(Channel(argb[2])) << 8) |
            LoomColor(Channel(argb[3]));
    }

    std::array<double, 4> ArgbOf(LoomColor color)
    {
        return { double(color >> 24) / 255.0, double((color >> 16) & 255) / 255.0, double((color >> 8) & 255) / 255.0,
            double(color & 255) / 255.0 };
    }

    Sampled::Sampled(PortUpdate const& update, double now) :
        m_update(update), m_places(update.frame.places, update.frame.places + update.frame.place_count)
    {
        for (auto& place : m_places)
        {
            auto tracks = TracksOf(*place.item);
            if (!tracks)
            {
                continue;
            }
            auto& item = m_items.emplace_back(*place.item);
            place.item = &item;
            LoomStyle* style = nullptr;
            auto restyle = [&]() -> LoomStyle& {
                if (!style)
                {
                    style = &m_styles.emplace_back(item.style ? *item.style : Plain());
                    item.style = style;
                }
                return *style;
            };
            LoomBorder* border = nullptr;
            auto reborder = [&]() -> LoomBorder& {
                if (!border)
                {
                    auto& s = restyle();
                    border = &m_borders.emplace_back(s.border ? *s.border : LoomBorder{});
                    s.border = border;
                }
                return *border;
            };
            LoomShadow* shadow = nullptr;
            auto reshadow = [&]() -> LoomShadow& {
                if (!shadow)
                {
                    auto& s = restyle();
                    shadow = &m_shadows.emplace_back(s.shadow ? *s.shadow : LoomShadow{});
                    s.shadow = shadow;
                }
                return *shadow;
            };
            LoomPath* path = nullptr;
            auto repath = [&]() -> LoomPath* {
                if (!path && item.kind == LOOM_ITEM_PATH && item.as.path)
                {
                    path = &m_paths.emplace_back(*item.as.path);
                    item.as.path = path;
                }
                return path;
            };
            LoomImage* image = nullptr;
            auto reimage = [&]() -> LoomImage* {
                if (!image && item.kind == LOOM_ITEM_IMAGE && item.as.image)
                {
                    image = &m_images.emplace_back(*item.as.image);
                    item.as.image = image;
                }
                return image;
            };
            LoomText* text = nullptr;
            auto retext = [&]() -> LoomText* {
                if (!text && item.kind == LOOM_ITEM_TEXT && item.as.text)
                {
                    auto& runs = m_runs.emplace_back(item.as.text->runs, item.as.text->runs + item.as.text->run_count);
                    text = &m_texts.emplace_back(*item.as.text);
                    text->runs = runs.data();
                    item.as.text = text;
                }
                return text;
            };
            for (auto const& track : *tracks)
            {
                std::array<double, 4> v{};
                if (!ValueAt(track, now, v))
                {
                    continue;
                }
                auto has = [&](int c) { return (track.components & (1 << c)) != 0; };
                auto put = [&](double& into, int c) {
                    if (has(c))
                    {
                        into = v[c];
                    }
                };
                switch (track.property)
                {
                case LOOM_PROPERTY_FRAME:
                    if (has(0)) item.frame.x += v[0];
                    if (has(1)) item.frame.y += v[1];
                    if (has(2)) item.frame.width += v[2];
                    if (has(3)) item.frame.height += v[3];
                    if (auto* i = has(2) || has(3) ? reimage() : nullptr)
                    {
                        i->bounds.width += has(2) ? v[2] : 0;
                        i->bounds.height += has(3) ? v[3] : 0;
                    }
                    break;
                case LOOM_PROPERTY_OPACITY:
                    put(restyle().opacity, 0);
                    break;
                case LOOM_PROPERTY_FADE:
                    put(restyle().fade, 0);
                    break;
                case LOOM_PROPERTY_OFFSET:
                    put(restyle().offset.x, 0);
                    put(restyle().offset.y, 1);
                    break;
                case LOOM_PROPERTY_SHIFT:
                    put(restyle().shift.x, 0);
                    put(restyle().shift.y, 1);
                    break;
                case LOOM_PROPERTY_SCALE:
                    put(restyle().scale.x, 0);
                    put(restyle().scale.y, 1);
                    break;
                case LOOM_PROPERTY_GROW:
                    put(restyle().grow.x, 0);
                    put(restyle().grow.y, 1);
                    break;
                case LOOM_PROPERTY_ROTATION:
                    put(restyle().rotation, 0);
                    break;
                case LOOM_PROPERTY_TILT:
                    put(restyle().tilt.x, 0);
                    put(restyle().tilt.y, 1);
                    break;
                case LOOM_PROPERTY_CORNERS:
                    for (int c = 0; c < 4; ++c)
                    {
                        put(restyle().corners[c], c);
                    }
                    break;
                case LOOM_PROPERTY_BACKGROUND:
                    if (auto* p = repath())
                    {
                        p->fill = ColorFrom(v.data());
                    }
                    else
                    {
                        restyle().background = ColorFrom(v.data());
                    }
                    break;
                case LOOM_PROPERTY_FOREGROUND:
                    if (auto* i = reimage())
                    {
                        i->tint = ColorFrom(v.data());
                    }
                    else if (auto* t = retext())
                    {
                        auto* runs = const_cast<LoomRun*>(t->runs);
                        for (size_t r = 0; r < t->run_count; ++r)
                        {
                            runs[r].color = ColorFrom(v.data());
                        }
                    }
                    break;
                case LOOM_PROPERTY_BORDER_COLOR:
                    if (auto* p = repath())
                    {
                        p->line = ColorFrom(v.data());
                    }
                    else
                    {
                        reborder().color = ColorFrom(v.data());
                    }
                    break;
                case LOOM_PROPERTY_BORDER_WIDTH:
                    if (!has(0))
                    {
                        break;
                    }
                    if (auto* p = repath())
                    {
                        p->line_width = v[0];
                    }
                    else
                    {
                        auto& b = reborder();
                        b.left = b.top = b.right = b.bottom = v[0];
                    }
                    break;
                case LOOM_PROPERTY_SHADOW:
                    put(reshadow().opacity, 0);
                    put(reshadow().radius, 1);
                    put(reshadow().x, 2);
                    put(reshadow().y, 3);
                    break;
                case LOOM_PROPERTY_BLUR:
                    put(restyle().blur, 0);
                    break;
                case LOOM_PROPERTY_STROKE:
                    if (auto* p = repath())
                    {
                        put(p->line_from, 0);
                        put(p->line_to, 1);
                    }
                    break;
                default:
                    break;
                }
            }
        }
        m_update.frame.places = m_places.data();
    }

    PortUpdate const& Sampled::Update() const
    {
        return m_update;
    }
}
