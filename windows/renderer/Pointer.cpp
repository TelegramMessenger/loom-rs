#include <windows.h>
#include <unknwn.h>

#include "Pointer.h"

#include <algorithm>
#include <cmath>
#include <utility>

namespace loom
{
    namespace
    {
        constexpr double RepeatsAfter = 0.5;
        constexpr double RepeatsEvery = 0.05;
    }

    PointerRules PointerRules::System()
    {
        PointerRules rules;
        rules.double_click = GetDoubleClickTime() / 1000.0;
        rules.double_wide = std::max(1, GetSystemMetricsForDpi(SM_CXDOUBLECLK, 96)) / 2.0;
        rules.double_high = std::max(1, GetSystemMetricsForDpi(SM_CYDOUBLECLK, 96)) / 2.0;
        return rules;
    }

    Pointers::Pointers(LoomView* view, Renderer& renderer, PointerRules const& rules) : m_view(view), m_renderer(renderer), m_rules(rules)
    {
    }

    LoomPointerResult Pointers::Send(LoomPointer const& pointer)
    {
        LoomPointerResult result{};
        loom_view_pointer(m_view, &pointer, &result);
        return result;
    }

    bool Pointers::Place(LoomPointer const& pointer, Over& over) const
    {
        auto const* scroller = m_renderer.ScrollerOf(over.list);
        LoomPoint corners[4];
        if (!scroller || !loom_view_corners(m_view, pointer.time, over.list, corners))
        {
            return false;
        }
        LoomPoint wide{ corners[1].x - corners[0].x, corners[1].y - corners[0].y };
        LoomPoint high{ corners[3].x - corners[0].x, corners[3].y - corners[0].y };
        LoomPoint from{ pointer.position.x - corners[0].x, pointer.position.y - corners[0].y };
        double area = wide.x * high.y - wide.y * high.x;
        if (std::abs(area) < 0.001)
        {
            return false;
        }
        over.x = (from.x * high.y - from.y * high.x) / area * scroller->Size().x;
        over.y = (wide.x * from.y - wide.y * from.x) / area * scroller->Size().y;
        return true;
    }

    void Pointers::Find(LoomPointer const& pointer)
    {
        m_lists.clear();
        m_renderer.ListsOver(loom_view_at(m_view, pointer.time, pointer.position), m_lists);
        std::swap(m_over, m_before);
        m_over.clear();
        for (auto list : m_lists)
        {
            Over over{ list };
            if (Place(pointer, over))
            {
                m_over.push_back(over);
            }
        }
    }

    void Pointers::Hover()
    {
        for (auto const& before : m_before)
        {
            bool stays = std::any_of(m_over.begin(), m_over.end(), [&](Over const& over) { return over.list == before.list; });
            if (auto* scroller = stays ? nullptr : m_renderer.ScrollerOf(before.list))
            {
                scroller->Leave();
            }
        }
        m_before.clear();
        for (auto const& over : m_over)
        {
            auto* scroller = m_renderer.ScrollerOf(over.list);
            scroller->TakeWheel();
            scroller->Hover(over.x, over.y);
        }
    }

    void Pointers::Leave()
    {
        m_before.clear();
        std::swap(m_over, m_before);
        Hover();
        m_on_bar = false;
    }

    uint32_t Pointers::Count(LoomPointer const& pointer)
    {
        bool touch = pointer.kind != LOOM_POINTER_MOUSE;
        double wide = touch ? m_rules.double_touch : m_rules.double_wide;
        double high = touch ? m_rules.double_touch : m_rules.double_high;
        bool again = pointer.kind == m_click.kind && pointer.button == m_click.button && pointer.time - m_click.time <= m_rules.double_click &&
            std::abs(pointer.position.x - m_click.position.x) <= wide && std::abs(pointer.position.y - m_click.position.y) <= high;
        m_click = { pointer.kind, pointer.button, pointer.position, pointer.time, again ? m_click.count + 1 : 1 };
        return m_click.count;
    }

    bool Pointers::Stop()
    {
        bool stopped = false;
        for (auto list : m_lists)
        {
            auto* scroller = m_renderer.ScrollerOf(list);
            stopped |= scroller && scroller->Stop();
        }
        return stopped;
    }

    void Pointers::Scroll(LoomPointerResult const& result, Redirect const& redirect)
    {
        if (!redirect || result.flags & LOOM_POINTER_KEEPS)
        {
            return;
        }
        m_lists.clear();
        m_renderer.ListsOver(result.scroll, m_lists);
        bool across = false;
        bool down = false;
        for (auto list : m_lists)
        {
            auto const* scroller = m_renderer.ScrollerOf(list);
            LoomPointerFlags kept = scroller->Across() ? LOOM_POINTER_KEEPS_ACROSS : LOOM_POINTER_KEEPS_DOWN;
            bool& taken = scroller->Across() ? across : down;
            if (scroller->Source() && !(result.flags & kept) && !std::exchange(taken, true))
            {
                redirect(list, scroller->Source());
            }
        }
    }

    LoomPointerResult Pointers::Take(LoomPointer pointer, Redirect const& redirect)
    {
        bool touch = pointer.kind == LOOM_POINTER_TOUCH;
        bool ends = pointer.action == LOOM_POINTER_UP || pointer.action == LOOM_POINTER_CANCEL;
        if (m_held && pointer.id == m_holder)
        {
            auto* scroller = m_renderer.ScrollerOf(m_held);
            Over over{ m_held };
            if (scroller && pointer.action != LOOM_POINTER_CANCEL && pointer.action != LOOM_POINTER_LEAVE && Place(pointer, over))
            {
                scroller->Hover(over.x, over.y);
                scroller->Drag(over.x, over.y);
            }
            if (scroller && !(ends && pointer.button == LOOM_BUTTON_LEFT))
            {
                return { LOOM_POINTER_USED, 0, 0 };
            }
            if (scroller)
            {
                scroller->Release();
            }
            m_held = 0;
            if (pointer.action == LOOM_POINTER_CANCEL)
            {
                Leave();
                return { LOOM_POINTER_USED, 0, 0 };
            }
            if (ends)
            {
                pointer.action = LOOM_POINTER_MOVE;
                ends = false;
            }
        }
        if (m_swallows && pointer.id == m_swallowed)
        {
            if (ends)
            {
                m_swallows = false;
            }
            if (touch || pointer.action == LOOM_POINTER_CANCEL)
            {
                return { LOOM_POINTER_USED, 0, 0 };
            }
            if (ends)
            {
                pointer.action = LOOM_POINTER_MOVE;
                ends = false;
            }
        }
        if (pointer.action == LOOM_POINTER_LEAVE)
        {
            Leave();
            return Send(pointer);
        }
        if (pointer.action == LOOM_POINTER_CANCEL)
        {
            m_pressed = touch ? std::max(0, m_pressed - 1) : 0;
            return Send(pointer);
        }
        if (!touch)
        {
            Find(pointer);
            Hover();
            auto over = m_pressed ? m_over.end() : std::find_if(m_over.begin(), m_over.end(), [&](Over const& over) {
                return m_renderer.ScrollerOf(over.list)->Over(over.x, over.y);
            });
            if (over != m_over.end())
            {
                if (!m_on_bar)
                {
                    LoomPointer leave = pointer;
                    leave.action = LOOM_POINTER_LEAVE;
                    Send(leave);
                }
                m_on_bar = true;
                if (pointer.action == LOOM_POINTER_DOWN && pointer.button == LOOM_BUTTON_LEFT &&
                    m_renderer.ScrollerOf(over->list)->Press(over->x, over->y))
                {
                    m_held = over->list;
                    m_holder = pointer.id;
                    m_repeats = pointer.time + RepeatsAfter;
                }
                return { LOOM_POINTER_USED, 0, 0 };
            }
            m_on_bar = false;
        }
        if (pointer.action != LOOM_POINTER_DOWN)
        {
            if (ends)
            {
                pointer.clicks = m_click.count;
                m_pressed = std::max(0, m_pressed - 1);
            }
            return Send(pointer);
        }
        if (touch)
        {
            m_lists.clear();
            m_renderer.ListsOver(loom_view_at(m_view, pointer.time, pointer.position), m_lists);
        }
        if (!m_pressed && Stop())
        {
            m_swallows = true;
            m_swallowed = pointer.id;
            m_click = {};
            if (touch && !m_lists.empty())
            {
                Scroll({ 0, 0, m_lists.front() }, redirect);
            }
            return { LOOM_POINTER_USED, 0, 0 };
        }
        pointer.clicks = Count(pointer);
        ++m_pressed;
        auto result = Send(pointer);
        if (touch)
        {
            Scroll(result, redirect);
        }
        return result;
    }

    void Pointers::Wheel(LoomPointer const& pointer)
    {
        auto result = Send(pointer);
        auto* scroller = result.flags & LOOM_POINTER_USED ? nullptr : m_renderer.ScrollerOf(result.scroll);
        if (scroller && !pointer.precise)
        {
            scroller->Notch(scroller->Across() && pointer.wheel.x != 0 ? pointer.wheel.x : pointer.wheel.y);
        }
    }

    void Pointers::Tick(double now)
    {
        if (!m_held || now < m_repeats)
        {
            return;
        }
        auto* scroller = m_renderer.ScrollerOf(m_held);
        m_repeats = scroller && scroller->Repeat() ? std::max(m_repeats + RepeatsEvery, now) : std::numeric_limits<double>::infinity();
    }
}
