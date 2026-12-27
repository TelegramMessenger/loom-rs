#pragma once

#include "Renderer.h"

#include <algorithm>
#include <cstdio>
#include <string>

namespace loom
{
    inline constexpr uint32_t BoxBits = (1u << LOOM_PROPERTY_BACKGROUND) | (1u << LOOM_PROPERTY_BORDER_COLOR) |
        (1u << LOOM_PROPERTY_BORDER_WIDTH) | (1u << LOOM_PROPERTY_CORNERS);
    inline constexpr uint32_t SizeBit = 1u << LOOM_PROPERTY_FRAME;

    inline winrt::Windows::UI::Color ToColor(LoomColor color)
    {
        return { uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) };
    }

    inline void* Identity(winrt::Windows::Foundation::IInspectable const& object)
    {
        return winrt::get_abi(object.as<winrt::Windows::Foundation::IUnknown>());
    }

    template <typename Value>
    void Put(std::string& key, Value const& value)
    {
        key.append(reinterpret_cast<char const*>(&value), sizeof value);
    }

    inline std::string Describe(Box const& box)
    {
        char text[256];
        std::snprintf(text, sizeof text, "%g,%g corners %g,%g,%g,%g border %g,%g,%g,%g %08x %08x", box.width, box.height,
            box.corners[0], box.corners[1], box.corners[2], box.corners[3], box.border[0], box.border[1], box.border[2],
            box.border[3], box.background, box.line);
        std::string described = box.Inside() ? std::string(text) + " inside" : text;
        if (box.Dashed())
        {
            std::snprintf(text, sizeof text, " dashed %g,%g from %g", box.dash, box.gap, box.dash_start);
            described += text;
        }
        return described;
    }

    inline double Clamp(Box const& box, int corner)
    {
        return std::clamp(box.corners[corner], 0.0, std::max(0.0, std::min(box.width, box.height) / 2));
    }
}
