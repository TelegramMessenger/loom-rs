#pragma once

#include "Content.h"
#include "Engine.h"
#include "Text.h"
#include "loom.h"

#include <cstdint>
#include <string>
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

    struct ReferenceMaterial
    {
        LoomColor tint = 0;
        double blur = 0;
    };

    using ReferenceMaterials = std::unordered_map<std::string, ReferenceMaterial>;

    Picture DrawReference(
        PortUpdate const& update, uint32_t width, uint32_t height, double scale, LoomColor background, Images const& images = {},
        Texts* texts = nullptr, PortUpdate const* rest = nullptr, Scrolled const& scrolled = {}, ReferenceMaterials const& materials = {});
}
