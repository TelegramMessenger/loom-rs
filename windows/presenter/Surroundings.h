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

    class OwnedValues
    {
    public:
        OwnedValues() = default;
        OwnedValues(LoomField const* fields, size_t count);

        OwnedValues(OwnedValues&&) = default;
        OwnedValues& operator=(OwnedValues&&) = default;

        LoomField const* Data() const
        {
            return m_all;
        }

        size_t Size() const
        {
            return m_count;
        }

    private:
        LoomString Own(LoomString text);
        LoomValue Own(LoomValue const& value);
        LoomField const* Own(LoomField const* fields, size_t count);

        std::deque<std::string> m_strings;
        std::deque<std::vector<LoomValue>> m_items;
        std::deque<std::vector<LoomField>> m_fields;
        LoomField const* m_all = nullptr;
        size_t m_count = 0;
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
