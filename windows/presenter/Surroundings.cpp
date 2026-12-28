#include "Surroundings.h"

#include <algorithm>
#include <string_view>

namespace loom
{
    namespace
    {
        bool Same(LoomString a, LoomString b)
        {
            return std::string_view(a.data, a.size) == std::string_view(b.data, b.size);
        }

        bool Same(LoomEdgeGradient const* a, LoomEdgeGradient const* b)
        {
            if (!a || !b)
            {
                return a == b;
            }
            return a->from == b->from && a->share == b->share && a->length == b->length &&
                std::equal(a->stops, a->stops + a->stop_count, b->stops, b->stops + b->stop_count,
                    [](LoomStop const& one, LoomStop const& other) { return one.at == other.at && one.color == other.color; });
        }

        bool Same(LoomNamedColor const& a, LoomNamedColor const& b)
        {
            return a.color == b.color && Same(a.name, b.name) && Same(a.material, b.material) && Same(a.gradient, b.gradient);
        }

        bool Same(LoomNamedFont const& a, LoomNamedFont const& b)
        {
            return a.line_height == b.line_height && a.font.size == b.font.size && a.font.weight == b.font.weight && a.font.flags == b.font.flags &&
                Same(a.name, b.name) && Same(a.font.family, b.font.family);
        }

        template <typename Named> void Join(std::vector<Named>& names, Named const* around, size_t count)
        {
            auto own = names.size();
            for (size_t i = 0; i < count; ++i)
            {
                if (std::none_of(names.begin(), names.begin() + own, [&](Named const& one) { return Same(one.name, around[i].name); }))
                {
                    names.push_back(around[i]);
                }
            }
        }
    }

    LoomString OwnedSurroundings::Own(LoomString text)
    {
        auto const& kept = strings.emplace_back(text.data, text.size);
        return { kept.data(), kept.size() };
    }

    void OwnedSurroundings::Set(LoomEnvironment const& from)
    {
        strings.clear();
        gradients.clear();
        stops.clear();
        colors.assign(from.colors, from.colors + from.color_count);
        fonts.assign(from.fonts, from.fonts + from.font_count);
        for (auto& color : colors)
        {
            color.name = Own(color.name);
            color.material = color.material.size ? Own(color.material) : LoomString{};
            if (color.gradient)
            {
                auto& gradient = gradients.emplace_back(*color.gradient);
                gradient.stops = stops.emplace_back(gradient.stops, gradient.stops + gradient.stop_count).data();
                color.gradient = &gradient;
            }
        }
        for (auto& font : fonts)
        {
            font.name = Own(font.name);
            font.font.family = Own(font.font.family);
        }
        now = { from };
        now.environment.colors = colors.data();
        now.environment.fonts = fonts.data();
        now.environment.values = nullptr;
        now.environment.value_count = 0;
        now.environment.language = Own(from.language);
    }

    bool OwnedSurroundings::Is(LoomEnvironment const& other) const
    {
        auto const& own = now.environment;
        return own.parts == other.parts && own.dark == other.dark && own.high_contrast == other.high_contrast &&
            own.right_to_left == other.right_to_left && own.reduced_motion == other.reduced_motion && own.power_saving == other.power_saving &&
            own.text_scale == other.text_scale && Same(own.language, other.language) &&
            std::equal(colors.begin(), colors.end(), other.colors, other.colors + other.color_count,
                [](auto const& one, auto const& two) { return Same(one, two); }) &&
            std::equal(fonts.begin(), fonts.end(), other.fonts, other.fonts + other.font_count,
                [](auto const& one, auto const& two) { return Same(one, two); });
    }

    OwnedValues::OwnedValues(LoomField const* fields, size_t count) : m_all(Own(fields, count)), m_count(count)
    {
    }

    LoomString OwnedValues::Own(LoomString text)
    {
        auto const& kept = m_strings.emplace_back(text.data, text.size);
        return { kept.data(), kept.size() };
    }

    LoomValue OwnedValues::Own(LoomValue const& value)
    {
        auto own = value;
        switch (value.kind)
        {
        case LOOM_VALUE_STRING:
            own.as.string = Own(value.as.string);
            break;
        case LOOM_VALUE_ITEMS:
        {
            std::vector<LoomValue> items;
            items.reserve(value.as.items.size);
            for (size_t i = 0; i < value.as.items.size; ++i)
            {
                items.push_back(Own(value.as.items.data[i]));
            }
            own.as.items.data = m_items.emplace_back(std::move(items)).data();
            break;
        }
        case LOOM_VALUE_RECORD:
            own.as.record.data = Own(value.as.record.data, value.as.record.size);
            break;
        default:
            break;
        }
        return own;
    }

    LoomField const* OwnedValues::Own(LoomField const* fields, size_t count)
    {
        std::vector<LoomField> own;
        own.reserve(count);
        for (size_t i = 0; i < count; ++i)
        {
            own.push_back({ Own(fields[i].name), Own(fields[i].value) });
        }
        return m_fields.emplace_back(std::move(own)).data();
    }

    WholeSurroundings::WholeSurroundings(LoomEnvironment const& near, LoomEnvironment const* around) :
        colors(near.colors, near.colors + near.color_count), fonts(near.fonts, near.fonts + near.font_count), environment(near)
    {
        if (around && around->colors != near.colors)
        {
            Join(colors, around->colors, around->color_count);
            Join(fonts, around->fonts, around->font_count);
        }
        environment.colors = colors.data();
        environment.color_count = colors.size();
        environment.fonts = fonts.data();
        environment.font_count = fonts.size();
    }
}
