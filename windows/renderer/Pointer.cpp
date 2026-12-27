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
        constexpr double Moves = 4;
        constexpr double HeldByWindows = 0.45;
        constexpr double ThumbReach = 11;
        constexpr double ThumbTravel = 18;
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
        m_status = loom_view_pointer(m_view, &pointer, &result);
        m_cursor = result.cursor;
        return result;
    }

    bool Pointers::Within(LoomPointer const& pointer, LoomId item, double width, double height, LoomPoint& at) const
    {
        LoomPoint corners[4];
        if (!loom_view_corners(m_view, pointer.time, item, corners))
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
        at.x = (from.x * high.y - from.y * high.x) / area * width;
        at.y = (wide.x * from.y - wide.y * from.x) / area * height;
        return true;
    }

    bool Pointers::Within(LoomPointer const& pointer, LoomId item, ControlPicture const& control, LoomPoint& at) const
    {
        auto const& around = control.Around();
        auto size = control.Size();
        if (!Within(pointer, item, size.x + around.left + around.right, size.y + around.top + around.bottom, at))
        {
            return false;
        }
        at.x -= around.left;
        at.y -= around.top;
        return true;
    }

    bool Pointers::Place(LoomPointer const& pointer, Over& over) const
    {
        auto const* scroller = m_renderer.ScrollerOf(over.list);
        LoomPoint at{};
        if (!scroller || !Within(pointer, over.list, scroller->Size().x, scroller->Size().y, at))
        {
            return false;
        }
        over.x = at.x;
        over.y = at.y;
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

    void Pointers::Hover(bool mouse)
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
            if (mouse)
            {
                scroller->TakeWheel();
            }
            scroller->Hover(over.x, over.y);
        }
    }

    void Pointers::Leave()
    {
        m_before.clear();
        std::swap(m_over, m_before);
        Hover(false);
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

    void Pointers::Scroll(LoomPointer const& pointer, LoomPointerResult const& result, Redirect const& redirect)
    {
        if (!redirect || pointer.kind == LOOM_POINTER_MOUSE || pointer.button != LOOM_BUTTON_LEFT || result.flags & LOOM_POINTER_KEEPS)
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
                m_lent.push_back({ list, pointer.id, pointer.time });
            }
        }
    }

    void Pointers::Return(uint32_t pointer)
    {
        std::erase_if(m_lent, [&](Lent const& lent) {
            auto* scroller = lent.pointer == pointer && lent.kept ? m_renderer.ScrollerOf(lent.list) : nullptr;
            if (scroller)
            {
                scroller->Take();
            }
            return lent.pointer == pointer;
        });
    }

    bool Pointers::Ripens(double before)
    {
        bool ripens = std::any_of(m_down.begin(), m_down.end(), [&](LoomPointer const& down) { return down.time > m_ripe && down.time <= before; });
        m_ripe = std::max(m_ripe, before);
        return ripens;
    }

    void Pointers::Keeps(LoomUpdate const& update, double now)
    {
        m_kept = update.keeps_pointer;
        for (auto& lent : m_lent)
        {
            bool keeps = update.keeps_pointer && update.kept_pointer == lent.pointer;
            auto* scroller = std::exchange(lent.kept, keeps) != keeps ? m_renderer.ScrollerOf(lent.list) : nullptr;
            if (scroller && keeps)
            {
                scroller->LetGo(std::none_of(m_lent.begin(), m_lent.end(),
                    [&](Lent const& other) { return other.list == lent.list && now - other.time >= HeldByWindows; }));
            }
            else if (scroller)
            {
                scroller->Take();
            }
        }
    }

    void Pointers::Tell(LoomValue const& value, double time)
    {
        loom_view_changed(m_view, time, m_grip.item, &value, false);
    }

    void Pointers::Turn(ControlPicture& control, double part, double time)
    {
        if (control.Steps() || control.Dragged())
        {
            control.Drag(part);
        }
        Change(control, control.ValueOf(part), time);
    }

    void Pointers::Change(ControlPicture& control, double next, double time)
    {
        if (next == m_grip.value)
        {
            return;
        }
        m_grip.value = next;
        if (control.Dragged())
        {
            m_renderer.Expect(m_grip.item);
        }
        else
        {
            m_renderer.Expect(m_grip.item, control.PartOf(next));
        }
        LoomValue value{};
        value.kind = LOOM_VALUE_NUMBER;
        value.as.number = next;
        Tell(value, time);
    }

    void Pointers::Grab(LoomPointer const& pointer, LoomPointerResult& result)
    {
        auto* control = m_grip.item || pointer.button != LOOM_BUTTON_LEFT ? nullptr : m_renderer.ControlOf(result.item);
        LoomPoint at{};
        if (!control || !control->Changes() || !Within(pointer, result.item, *control, at))
        {
            return;
        }
        result.flags |= LOOM_POINTER_USED | LOOM_POINTER_KEEPS_ACROSS;
        m_grip = {};
        m_grip.item = result.item;
        m_grip.pointer = pointer.id;
        m_grip.x = at.x;
        m_grip.along = control->Along(at.x);
        m_grip.part = control->Part();
        m_grip.before = m_grip.value = control->Value();
        m_grip.title = control->Titled(at.x);
        control->Press(control->Kind() == LOOM_CONTROL_SEGMENTS ? m_grip.title : 0);
        if (control->Kind() != LOOM_CONTROL_SLIDER)
        {
            return;
        }
        double by = m_grip.part - m_grip.along;
        m_grip.by = std::abs(by) * (control->Size().x - ThumbTravel) <= ThumbReach ? by : 0;
        if (pointer.kind != LOOM_POINTER_TOUCH)
        {
            m_grip.moves = true;
            Turn(*control, m_grip.along + m_grip.by, pointer.time);
        }
    }

    void Pointers::Hold(LoomPointer const& pointer)
    {
        auto* control = m_renderer.ControlOf(m_grip.item);
        bool ends = pointer.action == LOOM_POINTER_UP && pointer.button == LOOM_BUTTON_LEFT;
        bool cancels = pointer.action == LOOM_POINTER_CANCEL;
        LoomPoint at{};
        if (control && control->Changes() && !cancels && !Within(pointer, m_grip.item, *control, at))
        {
            cancels = true;
        }
        if (!control || !control->Changes() || cancels)
        {
            if (control)
            {
                control->Press(-1);
                if (control->Kind() == LOOM_CONTROL_SLIDER && control->Changes())
                {
                    Change(*control, control->Held(m_grip.before), pointer.time);
                    m_renderer.Drop(m_grip.item, m_grip.value);
                }
                else
                {
                    if (control->Kind() == LOOM_CONTROL_SLIDER)
                    {
                        m_renderer.Drop(m_grip.item, m_grip.value);
                    }
                    m_renderer.Expect(m_grip.item, control->Part());
                }
            }
            m_grip = {};
            return;
        }
        double along = control->Along(at.x);
        m_grip.moves |= std::abs(at.x - m_grip.x) >= Moves;
        auto const& around = control->Around();
        bool inside = at.x >= -around.left && at.y >= -around.top && at.x < control->Size().x + around.right && at.y < control->Size().y + around.bottom;
        LoomValue value{};
        if (control->Kind() == LOOM_CONTROL_SLIDER)
        {
            if (m_grip.moves || ends)
            {
                Turn(*control, along + m_grip.by, pointer.time);
            }
            if (ends)
            {
                m_renderer.Drop(m_grip.item, m_grip.value);
            }
        }
        else if (control->Flips())
        {
            bool slides = m_grip.moves && !control->Follows();
            double part = std::clamp(m_grip.part + along - m_grip.along, 0.0, 1.0);
            bool was = m_grip.part >= 0.5;
            if (ends)
            {
                bool on = slides ? part >= 0.5 : control->Kind() == LOOM_CONTROL_RADIO_BUTTON ? inside || was : inside != was;
                m_renderer.Expect(m_grip.item, on);
                if (on != was)
                {
                    value.kind = LOOM_VALUE_BOOL;
                    value.as.boolean = on;
                    Tell(value, pointer.time);
                }
            }
            else if (slides)
            {
                control->Drag(part);
            }
            else if (control->Follows())
            {
                control->Press(inside ? 0 : -1);
            }
        }
        else if (control->Kind() == LOOM_CONTROL_COMBO_BOX)
        {
            control->Press(inside && !ends ? 0 : -1);
            if (ends && inside && m_choose)
            {
                m_choose(m_grip.item);
            }
        }
        else
        {
            int title = inside ? control->Titled(at.x) : -1;
            bool stays = title == m_grip.title && title >= 0;
            if (ends && stays && title != int(std::lround(control->Value())))
            {
                m_renderer.Expect(m_grip.item, control->PartOf(title));
                value.kind = LOOM_VALUE_INT;
                value.as.integer = title;
                Tell(value, pointer.time);
            }
            else
            {
                control->Press(stays ? title : -1);
            }
        }
        if (ends)
        {
            control->Press(-1);
            m_grip = {};
        }
    }

    void Pointers::Title(LoomPointer const& pointer, LoomId item)
    {
        auto* control = m_renderer.ControlOf(item);
        if (control && control->Kind() != LOOM_CONTROL_SEGMENTS)
        {
            control = nullptr;
        }
        if (m_titled && (!control || item != m_titled))
        {
            if (auto* before = m_renderer.ControlOf(m_titled))
            {
                before->Hover(-1);
            }
        }
        m_titled = control ? item : 0;
        LoomPoint at{};
        if (control && Within(pointer, item, *control, at))
        {
            control->Hover(control->Titled(at.x));
        }
    }

    bool Pointers::Cancel(double time)
    {
        auto pressed = m_down;
        for (auto& pointer : pressed)
        {
            pointer.action = LOOM_POINTER_CANCEL;
            pointer.time = time;
            Take(pointer);
        }
        m_kept = false;
        return !pressed.empty();
    }

    LoomPointerResult Pointers::Take(LoomPointer pointer, Redirect const& redirect)
    {
        auto down = std::find_if(m_down.begin(), m_down.end(), [&](LoomPointer const& down) { return down.id == pointer.id; });
        if (pointer.action == LOOM_POINTER_DOWN && down == m_down.end())
        {
            m_down.push_back(pointer);
        }
        else if (down != m_down.end() &&
            (pointer.action == LOOM_POINTER_CANCEL || (pointer.action == LOOM_POINTER_UP && pointer.button == down->button)))
        {
            m_down.erase(down);
            Return(pointer.id);
        }
        else if (pointer.action == LOOM_POINTER_CANCEL && pointer.kind != LOOM_POINTER_MOUSE)
        {
            return { LOOM_POINTER_USED, 0, 0 };
        }
        auto result = Route(pointer, redirect);
        if (m_grip.item && pointer.id == m_grip.pointer && pointer.action != LOOM_POINTER_DOWN)
        {
            Hold(pointer);
            result.flags |= LOOM_POINTER_USED;
        }
        if (pointer.kind != LOOM_POINTER_TOUCH)
        {
            Title(pointer, pointer.action == LOOM_POINTER_LEAVE ? 0 : result.item);
        }
        return result;
    }

    LoomPointerResult Pointers::Route(LoomPointer pointer, Redirect const& redirect)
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
            Hover(pointer.kind == LOOM_POINTER_MOUSE);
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
            if (!m_lists.empty())
            {
                Scroll(pointer, { 0, 0, m_lists.front() }, redirect);
            }
            return { LOOM_POINTER_USED, 0, 0 };
        }
        pointer.clicks = Count(pointer);
        ++m_pressed;
        auto result = Send(pointer);
        Grab(pointer, result);
        Scroll(pointer, result, redirect);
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
