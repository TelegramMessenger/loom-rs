#pragma once

#include "Renderer.h"
#include "loom.h"

#include <functional>
#include <limits>
#include <vector>

namespace loom
{
    using Redirect = std::function<void(LoomId list, winrt::UIInteractions::VisualInteractionSource const& source)>;

    struct PointerRules
    {
        double double_click = 0.5;
        double double_wide = 2;
        double double_high = 2;
        double double_touch = 24;

        static PointerRules System();
    };

    class Pointers
    {
    public:
        Pointers(LoomView* view, Renderer& renderer, PointerRules const& rules = PointerRules::System());

        LoomPointerResult Take(LoomPointer pointer, Redirect const& redirect = {});
        void Wheel(LoomPointer const& pointer);
        void Tick(double now);

        double Next() const
        {
            return m_held ? m_repeats : std::numeric_limits<double>::infinity();
        }

        bool OnBar() const
        {
            return m_on_bar;
        }

    private:
        struct Over
        {
            LoomId list = 0;
            double x = 0;
            double y = 0;
        };

        struct Click
        {
            LoomPointerKind kind = 0;
            LoomButton button = 0;
            LoomPoint position{};
            double time = -std::numeric_limits<double>::infinity();
            uint32_t count = 0;
        };

        LoomPointerResult Send(LoomPointer const& pointer);
        void Find(LoomPointer const& pointer);
        bool Place(LoomPointer const& pointer, Over& over) const;
        void Hover();
        void Leave();
        uint32_t Count(LoomPointer const& pointer);
        bool Stop();
        void Scroll(LoomPointerResult const& result, Redirect const& redirect);

        LoomView* m_view;
        Renderer& m_renderer;
        PointerRules m_rules;
        std::vector<LoomId> m_lists;
        std::vector<Over> m_over;
        std::vector<Over> m_before;
        Click m_click;
        LoomId m_held = 0;
        uint32_t m_holder = 0;
        double m_repeats = 0;
        bool m_on_bar = false;
        int m_pressed = 0;
        bool m_swallows = false;
        uint32_t m_swallowed = 0;
    };
}
