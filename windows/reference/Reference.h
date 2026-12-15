#pragma once

#include "Content.h"
#include "Text.h"
#include "loom.h"

#include <cstdint>
#include <unordered_map>
#include <vector>

namespace loom
{
    struct Picture
    {
        uint32_t width = 0;
        uint32_t height = 0;
        std::vector<uint32_t> pixels;
    };

    using Scrolled = std::unordered_map<LoomId, double>;

    Picture DrawReference(
        LoomUpdate const& update, uint32_t width, uint32_t height, double scale, LoomColor background, Images const& images = {},
        Texts* texts = nullptr, LoomUpdate const* rest = nullptr, Scrolled const& scrolled = {});
}
