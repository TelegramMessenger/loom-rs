#pragma once

#include "EngineView.h"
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
        Pointers(EngineView view, Renderer& renderer, PointerRules const& rules = PointerRules::System());

        LoomPointerResult Take(LoomPointer pointer, Redirect const& redirect = {});
        bool Cancel(double time);
        void Wheel(LoomPointer const& pointer);
        void Tick(double now);
        void Keeps(LoomUpdate const& update, double now);
        bool Ripens(double before);

        bool Kept() const
        {
            return m_kept;
        }

        double Next() const
        {
            return m_held ? m_repeats : std::numeric_limits<double>::infinity();
        }

        bool OnBar() const
        {
            return m_on_bar;
        }

        LoomCursor Cursor() const
        {
            return m_cursor;
        }

        LoomStatus Status() const
        {
            return m_status;
        }

        void Choosing(std::function<void(LoomId)> choose)
        {
            m_choose = std::move(choose);
        }

    private:
        struct Grip
        {
            LoomId item = 0;
            uint32_t pointer = 0;
            bool moves = false;
            double x = 0;
            double along = 0;
            double part = 0;
            double by = 0;
            double before = 0;
            double value = 0;
            int title = -1;
        };

        struct Over
        {
            LoomId list = 0;
            double x = 0;
            double y = 0;
        };

        struct Lent
        {
            LoomId list = 0;
            uint32_t pointer = 0;
            double time = 0;
            bool kept = false;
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
        LoomPointerResult Route(LoomPointer pointer, Redirect const& redirect);
        bool Within(LoomPointer const& pointer, LoomId item, double width, double height, LoomPoint& at) const;
        bool Within(LoomPointer const& pointer, LoomId item, ControlPicture const& control, LoomPoint& at) const;
        bool Place(LoomPointer const& pointer, Over& over) const;
        void Grab(LoomPointer const& pointer, LoomPointerResult& result);
        void Hold(LoomPointer const& pointer);
        void Turn(ControlPicture& control, double part, double time);
        void Change(ControlPicture& control, double next, double time);
        void Tell(LoomValue const& value, double time);
        void Title(LoomPointer const& pointer, LoomId item);
        void Hover(bool mouse);
        void Leave();
        uint32_t Count(LoomPointer const& pointer);
        bool Stop();
        void Scroll(LoomPointer const& pointer, LoomPointerResult const& result, Redirect const& redirect);
        void Return(uint32_t pointer);

        EngineView m_view;
        Renderer& m_renderer;
        LoomCursor m_cursor = LOOM_CURSOR_ARROW;
        LoomStatus m_status = LOOM_OK;
        PointerRules m_rules;
        std::vector<LoomId> m_lists;
        std::vector<Over> m_over;
        std::vector<Over> m_before;
        Click m_click;
        std::vector<LoomPointer> m_down;
        std::vector<Lent> m_lent;
        bool m_kept = false;
        double m_ripe = 0;
        LoomId m_held = 0;
        uint32_t m_holder = 0;
        double m_repeats = 0;
        bool m_on_bar = false;
        std::function<void(LoomId)> m_choose;
        int m_pressed = 0;
        bool m_swallows = false;
        uint32_t m_swallowed = 0;
        Grip m_grip;
        LoomId m_titled = 0;
    };
}
