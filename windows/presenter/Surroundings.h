#pragma once

#include "loom_presenter.h"

#include <deque>
#include <string>
#include <vector>

namespace loom
{
    struct Surroundings
    {
        LoomEnvironment environment{};

        bool Has(LoomEnvironmentParts part) const
        {
            return environment.parts & part;
        }
    };

    struct OwnedSurroundings
    {
        std::deque<std::string> strings;
        std::vector<LoomNamedColor> colors;
        std::deque<LoomEdgeGradient> gradients;
        std::deque<std::vector<LoomStop>> stops;
        std::vector<LoomNamedFont> fonts;
        Surroundings now;

        void Set(LoomEnvironment const& environment);
        bool Is(LoomEnvironment const& environment) const;

    private:
        LoomString Own(LoomString text);
    };

    struct WholeSurroundings
    {
        WholeSurroundings(LoomEnvironment const& near, LoomEnvironment const* around);

        WholeSurroundings(WholeSurroundings const&) = delete;
        WholeSurroundings& operator=(WholeSurroundings const&) = delete;

        std::vector<LoomNamedColor> colors;
        std::vector<LoomNamedFont> fonts;
        LoomEnvironment environment;
    };
}
