#pragma once

#include "Engine.h"
#include "loom.h"

#include <array>
#include <deque>
#include <memory>
#include <vector>

namespace loom
{
    struct Track
    {
        uint64_t id = 0;
        LoomProperty property = 0;
        uint8_t components = 0;
        bool reverses = false;
        bool holds = false;
        double start = 0;
        double duration = 0;
        double times = 1;
        std::vector<LoomKeyFrame> keys;

        double End() const;
        bool Resizes() const;
        bool operator==(Track const& other) const;
    };

    using Tracks = std::shared_ptr<std::vector<Track> const>;

    Tracks TracksOf(LoomItem const& item);
    bool SameTracks(Tracks const& a, Tracks const& b);
    bool ValueAt(Track const& track, double now, std::array<double, 4>& value);
    double KeyValue(Track const& track, double x, int component);
    double EndPoint(Track const& track);

    class Sampled
    {
    public:
        Sampled(PortUpdate const& update, double now);

        Sampled(Sampled const&) = delete;
        Sampled& operator=(Sampled const&) = delete;

        PortUpdate const& Update() const;

    private:
        PortUpdate m_update;
        std::vector<LoomPlace> m_places;
        std::deque<LoomItem> m_items;
        std::deque<LoomStyle> m_styles;
        std::deque<LoomBorder> m_borders;
        std::deque<LoomShadow> m_shadows;
        std::deque<LoomPath> m_paths;
        std::deque<LoomImage> m_images;
        std::deque<LoomText> m_texts;
        std::deque<std::vector<LoomRun>> m_runs;
    };

    LoomColor ColorFrom(double const* argb);
    std::array<double, 4> ArgbOf(LoomColor color);
}
