#include <windows.h>
#include <unknwn.h>

#include "Scroll.h"

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.Foundation.h>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>

namespace loom
{
    using namespace winrt::UIComposition;
    using namespace winrt::UIInteractions;
    using winrt::Windows::Foundation::Numerics::float3;
    using winrt::Windows::Foundation::Numerics::float4;

    namespace
    {
        constexpr double Notched = 0.15;
        constexpr double Unit = 32;
        constexpr double Decay = 2.995732;
        constexpr double Slowest = 30;
        constexpr double Farthest = 0.1;
        constexpr double Steep = 6.5;
        constexpr double Line = 16;
        constexpr double Nearly = 4;
        constexpr int Steps = 32;
        constexpr double Slope = 1e-4;
        constexpr double Longest = 86400;
        constexpr double Shortest = 0.001;

        double Past(double by, double length)
        {
            return (1 - 2 / (1 + std::exp(2 * Steep * std::max(0.0, by) / length))) * length * Farthest;
        }

        int Sign(double value)
        {
            return (value > 0) - (value < 0);
        }

        void Replace(std::string& text, std::string_view from, std::string_view to)
        {
            for (size_t at = 0; (at = text.find(from, at)) != std::string::npos; at += to.size())
            {
                text.replace(at, from.size(), to);
            }
        }
    }

    struct Scroller::Owner : winrt::implements<Owner, IInteractionTrackerOwner>
    {
        Scroller* scroller = nullptr;
        Side* side = nullptr;

        double Of(float3 const& value) const
        {
            return scroller->Across() ? value.x : value.y;
        }

        void CustomAnimationStateEntered(InteractionTracker const&, InteractionTrackerCustomAnimationStateEnteredArgs const& args)
        {
            if (scroller)
            {
                scroller->Entered(*side, args.RequestId(), true, side->rest);
            }
        }

        void IdleStateEntered(InteractionTracker const&, InteractionTrackerIdleStateEnteredArgs const& args)
        {
            if (scroller)
            {
                scroller->Entered(*side, args.RequestId(), false, side->at);
            }
        }

        void InertiaStateEntered(InteractionTracker const&, InteractionTrackerInertiaStateEnteredArgs const& args)
        {
            if (scroller)
            {
                auto modified = args.ModifiedRestingPosition();
                scroller->Entered(*side, args.RequestId(), true, Of(modified ? modified.Value() : args.NaturalRestingPosition()));
            }
        }

        void InteractingStateEntered(InteractionTracker const&, InteractionTrackerInteractingStateEnteredArgs const& args)
        {
            if (scroller)
            {
                scroller->Entered(*side, args.RequestId(), false, side->at);
                side->held = true;
                scroller->Show(false);
            }
        }

        void RequestIgnored(InteractionTracker const&, InteractionTrackerRequestIgnoredArgs const& args)
        {
            if (scroller)
            {
                scroller->Ignored(*side, args.RequestId());
            }
        }

        void ValuesChanged(InteractionTracker const&, InteractionTrackerValuesChangedArgs const& args)
        {
            if (scroller)
            {
                scroller->Moved(*side, args.RequestId(), Of(args.Position()));
            }
        }
    };

    Scroller::Scroller(Compositor const& compositor, std::function<void()> const* news) : m_compositor(compositor), m_news(news)
    {
        auto area = compositor.CreateSpriteVisual();
        area.Brush(compositor.CreateColorBrush({}));
        m_area = area;
        m_area.RelativeSizeAdjustment({ 1, 1 });
        m_content = compositor.CreateContainerVisual();
        m_area.Children().InsertAtTop(m_content);
    }

    Scroller::~Scroller()
    {
        try
        {
            End(m_wheel);
            End(m_touch);
        }
        catch (...)
        {
        }
    }

    float3 Scroller::Along(double value) const
    {
        return Across() ? float3{ float(value), 0, 0 } : float3{ 0, float(value), 0 };
    }

    double Scroller::Step() const
    {
        return m_look.length * Notched / Unit;
    }

    double Scroller::Total() const
    {
        return m_touch.at + m_wheel.at * Step();
    }

    double Scroller::At() const
    {
        double total = Total();
        double at = std::clamp(total, m_look.min, std::max(m_look.min, m_look.max));
        if (!m_touch.moving && !m_touch.held)
        {
            return at;
        }
        if (m_look.flags & LOOM_SCROLL_BOUNCES_START)
        {
            at -= Past(m_look.min - total, std::max(1.0, m_look.length));
        }
        if (m_look.flags & LOOM_SCROLL_BOUNCES_END)
        {
            at += Past(total - m_look.max, std::max(1.0, m_look.length));
        }
        return at;
    }

    double Scroller::Rest() const
    {
        if (!m_touch.moving && !m_wheel.moving)
        {
            return At();
        }
        return std::clamp(m_touch.rest + m_wheel.rest * Step(), m_look.min, std::max(m_look.min, m_look.max));
    }

    std::string Scroller::Filled(std::string text) const
    {
        char scale[32];
        std::snprintf(scale, sizeof scale, "%.6f", m_look.scale);
        Replace(text, "{y}", m_wheel.tracker ? "(t.Position.Y+w.Position.Y*t.ends.W)" : "t.Position.Y");
        Replace(text, "{w}", m_wheel.tracker ? "(w.Position.Y*t.ends.W)" : "0");
        Replace(text, "{scale}", scale);
        if (Across())
        {
            Replace(text, "Position.Y", "Position.X");
            Replace(text, "PerSecond.Y", "PerSecond.X");
        }
        return text;
    }

    void Scroller::Begin(Side& side)
    {
        auto owner = winrt::make_self<Owner>();
        owner->scroller = this;
        owner->side = &side;
        side.owner = owner.as<IInteractionTrackerOwner>();
        side.tracker = InteractionTracker::CreateWithOwner(m_compositor, side.owner);
    }

    void Scroller::End(Side& side)
    {
        if (!side.tracker)
        {
            return;
        }
        winrt::get_self<Owner>(side.owner)->scroller = nullptr;
        bool touch = &side == &m_touch;
        if (touch)
        {
            m_gliding = false;
            m_content.StopAnimation(Across() ? L"Offset.X" : L"Offset.Y");
            m_content.Offset({});
        }
        else
        {
            side.tracker.StopAnimation(L"MinPosition");
            side.tracker.StopAnimation(L"MaxPosition");
        }
        side.tracker.InteractionSources().RemoveAll();
        side.tracker.Close();
        side = {};
    }

    void Scroller::Listen(Side& side, Visual const& visual, bool wheel)
    {
        side.tracker.InteractionSources().RemoveAll();
        side.source = VisualInteractionSource::Create(visual);
        Mode(side);
        if (!wheel)
        {
            side.source.PositionXChainingMode(InteractionChainingMode::Never);
            side.source.PositionYChainingMode(InteractionChainingMode::Never);
        }
        side.source.ManipulationRedirectionMode(wheel ? VisualInteractionSourceRedirectionMode::PointerWheelOnly
                                                      : VisualInteractionSourceRedirectionMode::CapableTouchpadOnly);
        if (!Off(side))
        {
            side.tracker.InteractionSources().Add(side.source);
        }
    }

    bool Scroller::Off(Side const& side) const
    {
        return m_lets_go && &side == &m_touch;
    }

    void Scroller::Mode(Side const& side) const
    {
        auto mode = Off(side) ? InteractionSourceMode::Disabled : InteractionSourceMode::EnabledWithInertia;
        if (Across())
        {
            side.source.PositionXSourceMode(mode);
        }
        else
        {
            side.source.PositionYSourceMode(mode);
        }
    }

    void Scroller::LetGo(bool early)
    {
        if (std::exchange(m_lets_go, true) || !m_touch.source)
        {
            return;
        }
        Mode(m_touch);
        if (early)
        {
            m_touch.tracker.InteractionSources().RemoveAll();
        }
    }

    void Scroller::Take()
    {
        if (!std::exchange(m_lets_go, false) || !m_touch.source)
        {
            return;
        }
        Mode(m_touch);
        auto sources = m_touch.tracker.InteractionSources();
        if (sources.Count() == 0)
        {
            sources.Add(m_touch.source);
        }
    }

    void Scroller::Attach(ContainerVisual const& outer)
    {
        m_outer = outer;
        if (m_wheel.tracker)
        {
            Listen(m_wheel, m_wheel_through ? m_wheel_through : outer, true);
        }
    }

    void Scroller::Detach()
    {
        if (m_wheel.tracker)
        {
            m_wheel.tracker.InteractionSources().RemoveAll();
            m_wheel.source = nullptr;
        }
        m_outer = nullptr;
        if (auto parent = m_area.Parent())
        {
            parent.Children().Remove(m_area);
        }
    }

    void Scroller::Through(Visual const& wheel, Visual const& touch)
    {
        m_wheel_through = wheel;
        m_touch_through = touch;
        if (m_wheel.tracker && m_outer)
        {
            Listen(m_wheel, wheel ? wheel : m_outer, true);
        }
        if (m_touch.tracker)
        {
            Listen(m_touch, touch ? touch : m_area, false);
        }
    }

    void Scroller::Tell()
    {
        m_heard = true;
        if (m_news && *m_news)
        {
            (*m_news)();
        }
    }

    void Scroller::Set(ScrollLook const& look, double width, double height)
    {
        m_size = { float(width), float(height) };
        Lay(look, width, height);
        Frame();
    }

    bool Scroller::Barred() const
    {
        return m_bars && m_look.Moves() && !(m_look.flags & LOOM_SCROLL_HIDES_BAR);
    }

    void Scroller::Frame()
    {
        if (m_bar && !Barred())
        {
            m_area.Children().Remove(m_bar->Root());
            m_bar.reset();
            m_held = BarPart::None;
        }
        if (!m_bar && Barred() && m_bars->look.always)
        {
            Show(true);
        }
        if (m_bar)
        {
            m_bar->Set({ Across(), !Across() && m_look.right_to_left, m_size.x, m_size.y, m_look.min, m_look.max, m_look.bar_start, m_look.bar_end,
                m_look.scale });
        }
    }

    void Scroller::Bars(BarKit const* kit)
    {
        if (m_bar && kit == m_bars)
        {
            m_bar->Restyle();
        }
        else if (m_bar)
        {
            m_area.Children().Remove(m_bar->Root());
            m_bar.reset();
        }
        m_bars = kit;
        Frame();
    }

    void Scroller::Show(bool mouse, bool ended)
    {
        if (!Barred())
        {
            return;
        }
        if (!m_bar)
        {
            m_bar = std::make_unique<Bar>(*m_bars, m_content);
            m_area.Children().InsertAtTop(m_bar->Root());
            Frame();
        }
        m_bar->Show(mouse || m_hovers, Moving(), ended);
    }

    void Scroller::Hover(double x, double y)
    {
        m_hovers = true;
        m_pointer = { float(x), float(y) };
        Show(true);
        if (m_bar)
        {
            m_bar->Hover(x, y);
        }
    }

    void Scroller::Leave()
    {
        m_hovers = false;
        if (m_bar)
        {
            m_bar->Leave();
        }
    }

    bool Scroller::Over(double x, double y) const
    {
        return m_bar && m_bar->At(x, y, At()) != BarPart::None;
    }

    bool Scroller::Press(double x, double y)
    {
        m_held = m_bar ? m_bar->At(x, y, At()) : BarPart::None;
        if (m_held == BarPart::None)
        {
            return false;
        }
        m_pointer = { float(x), float(y) };
        m_grip = m_bar->Along(x, y);
        m_dragged = std::clamp(At(), m_look.min, m_look.max);
        m_bar->Hold(m_held);
        if (m_held == BarPart::Thumb)
        {
            Stop();
        }
        else
        {
            Nudge();
        }
        return true;
    }

    void Scroller::Drag(double x, double y)
    {
        m_pointer = { float(x), float(y) };
        if (m_held == BarPart::Thumb && m_bar)
        {
            double to = Snapped(m_dragged + m_bar->Dragged(m_bar->Along(x, y) - m_grip));
            if (std::abs(to - Total()) > 0.01)
            {
                Jump(to);
            }
        }
    }

    bool Scroller::Repeat()
    {
        if (!m_bar || m_held == BarPart::None || m_held == BarPart::Thumb)
        {
            return false;
        }
        if (m_bar->At(m_pointer.x, m_pointer.y, At()) == m_held)
        {
            Nudge();
        }
        return true;
    }

    void Scroller::Nudge()
    {
        double page = std::max(Line, m_look.length - m_look.bar_start - m_look.bar_end);
        double by = m_held == BarPart::Back ? -Line : m_held == BarPart::Forward ? Line : m_held == BarPart::Before ? -page : page;
        double to = Snapped(std::clamp(At(), m_look.min, m_look.max) + by);
        if (std::abs(to - Total()) > 0.01)
        {
            Jump(to);
        }
    }

    void Scroller::Release()
    {
        m_held = BarPart::None;
        if (m_bar)
        {
            m_bar->Hold(BarPart::None);
        }
    }

    double Scroller::Snapped(double at) const
    {
        return std::clamp(std::round(at * m_look.scale) / m_look.scale, m_look.min, m_look.max);
    }

    bool Scroller::Moving() const
    {
        return m_touch.moving || m_touch.held || m_wheel.moving;
    }

    bool Scroller::Swiped() const
    {
        return m_touch.held || (m_touch.moving && !m_touch.glides);
    }

    bool Scroller::Rushes() const
    {
        return (m_touch.moving || m_wheel.moving) && std::abs(Rest() - At()) >= Nearly;
    }

    bool Scroller::Stop()
    {
        if (!Rushes())
        {
            return false;
        }
        for (auto* side : { &m_touch, &m_wheel })
        {
            if (side->moving && !(m_look.flags & LOOM_SCROLL_PAGES))
            {
                Halt(*side);
            }
        }
        return true;
    }

    void Scroller::Halt(Side& side, bool arrived)
    {
        auto animation = m_compositor.CreateVector3KeyFrameAnimation();
        animation.Duration(std::chrono::milliseconds(1));
        if (arrived)
        {
            animation.InsertExpressionKeyFrame(1, L"this.StartingValue");
        }
        else if (&side == &m_touch)
        {
            animation.SetScalarParameter(L"w", float(m_wheel.at * Step()));
            animation.SetScalarParameter(L"s", float(m_look.scale));
            animation.InsertExpressionKeyFrame(1, Across()
                    ? L"Vector3(Round((this.StartingValue.X + w) * s) / s - w, this.StartingValue.Y, this.StartingValue.Z)"
                    : L"Vector3(this.StartingValue.X, Round((this.StartingValue.Y + w) * s) / s - w, this.StartingValue.Z)");
            side.glides = false;
        }
        else
        {
            animation.InsertExpressionKeyFrame(1, L"this.StartingValue");
            m_stopped = true;
        }
        side.request = side.tracker.TryUpdatePositionWithAnimation(animation);
        side.push = 0;
        side.waits = true;
        side.rest = side.at;
    }

    void Scroller::Lay(ScrollLook const& look, double width, double height)
    {
        auto next = look;
        next.length = look.flags & LOOM_SCROLL_ACROSS ? width : height;
        next.max = std::max(next.min, next.max);
        if (next == m_look)
        {
            return;
        }
        auto before = m_look;
        double place = std::clamp(Total(), next.min, next.max);
        if ((before.flags & LOOM_SCROLL_ACROSS) != (next.flags & LOOM_SCROLL_ACROSS) || !next.Moves())
        {
            End(m_wheel);
            End(m_touch);
            m_look = next;
            if (!next.Moves())
            {
                if (before.Moves())
                {
                    Tell();
                }
                m_touch.at = m_touch.rest = place;
                m_content.Offset(float3{} - Along(place));
                return;
            }
        }
        double kept = m_touch.tracker ? Total() : std::clamp(m_touch.at, next.min, next.max);
        m_look = next;
        bool made = !m_touch.tracker;
        if (made)
        {
            m_content.Offset({});
            Begin(m_touch);
            Listen(m_touch, m_touch_through ? m_touch_through : m_area, false);
        }
        m_touch.tracker.Properties().InsertVector4(L"ends", { float(next.min), float(next.max), float(next.length), float(Step()) });
        if (made || before.flags != next.flags)
        {
            Follow();
        }
        if (made || before.flags != next.flags || before.scale != next.scale)
        {
            Rests();
        }
        Ends();
        if (made)
        {
            if (kept != 0)
            {
                Send(m_touch, kept);
            }
            if (m_takes_wheel)
            {
                TakeWheel();
            }
            return;
        }
        if (m_wheel.tracker && before.length != next.length && (m_wheel.at != 0 || !Gliding()))
        {
            Shift(m_wheel.at * (before.length - next.length) * Notched / Unit);
        }
        double total = Total();
        if (!m_touch.moving && !m_wheel.moving && (before.min != next.min || before.max != next.max) && (total < next.min || total > next.max))
        {
            Jump(std::clamp(total, next.min, next.max));
        }
    }

    void Scroller::Ends()
    {
        double there = m_wheel.rest * Step();
        m_touch.tracker.MinPosition(Along(m_look.min - there));
        m_touch.tracker.MaxPosition(Along(m_look.max - there));
    }

    void Scroller::Follow()
    {
        std::string text = "-Clamp({y},t.ends.X,t.ends.Y)";
        if (m_look.flags & LOOM_SCROLL_BOUNCES_START)
        {
            text += "+(1-2/(1+Pow(2.718282,13*Max(0,t.ends.X-{y})/t.ends.Z)))*t.ends.Z*0.1";
        }
        if (m_look.flags & LOOM_SCROLL_BOUNCES_END)
        {
            text += "-(1-2/(1+Pow(2.718282,13*Max(0,{y}-t.ends.Y)/t.ends.Z)))*t.ends.Z*0.1";
        }
        auto follow = m_compositor.CreateExpressionAnimation(winrt::to_hstring(Filled(text)));
        follow.SetReferenceParameter(L"t", m_touch.tracker);
        if (m_wheel.tracker)
        {
            follow.SetReferenceParameter(L"w", m_wheel.tracker);
        }
        m_content.StartAnimation(Across() ? L"Offset.X" : L"Offset.Y", follow);
    }

    void Scroller::Rests()
    {
        std::string natural = "this.Target.NaturalRestingPosition.Y";
        auto rests = [&](Side& side, std::string const& within, std::string const& at) {
            auto value = InteractionTrackerInertiaRestingValue::Create(m_compositor);
            auto express = [&](std::string const& text) {
                auto expression = m_compositor.CreateExpressionAnimation(winrt::to_hstring(Filled(text)));
                expression.SetReferenceParameter(L"t", m_touch.tracker);
                if (m_wheel.tracker)
                {
                    expression.SetReferenceParameter(L"w", m_wheel.tracker);
                }
                return expression;
            };
            value.Condition(express(within));
            value.RestingValue(express(at));
            auto values = winrt::single_threaded_vector<InteractionTrackerInertiaModifier>({ value });
            if (Across())
            {
                side.tracker.ConfigurePositionXInertiaModifiers(values);
            }
            else
            {
                side.tracker.ConfigurePositionYInertiaModifiers(values);
            }
        };
        bool pages = m_look.flags & LOOM_SCROLL_PAGES;
        std::string touched = "(" + natural + "+{w})";
        rests(m_touch, "(" + touched + ">t.ends.X)&&(" + touched + "<t.ends.Y)",
            pages ? "Round(" + touched + "/t.ends.Z)*t.ends.Z-{w}" : "Round(" + touched + "*{scale})/{scale}-{w}");
        if (m_wheel.tracker && pages)
        {
            std::string turned = "(t.Position.Y+" + natural + "*t.ends.W)";
            rests(m_wheel, "(" + turned + ">t.ends.X)&&(" + turned + "<t.ends.Y)",
                "(((this.Target.PositionVelocityInPixelsPerSecond.Y>0)?Ceil(" + turned + "/t.ends.Z):Floor(" + turned +
                    "/t.ends.Z))*t.ends.Z-t.Position.Y)/t.ends.W");
        }
        else if (m_wheel.tracker)
        {
            if (Across())
            {
                m_wheel.tracker.ConfigurePositionXInertiaModifiers({});
            }
            else
            {
                m_wheel.tracker.ConfigurePositionYInertiaModifiers({});
            }
        }
    }

    void Scroller::TakeWheel()
    {
        m_takes_wheel = true;
        if (m_wheel.tracker || !m_touch.tracker)
        {
            return;
        }
        Begin(m_wheel);
        if (m_outer)
        {
            Listen(m_wheel, m_wheel_through ? m_wheel_through : m_outer, true);
        }
        for (auto const& [name, end] : { std::pair{ L"MinPosition", "t.ends.X" }, { L"MaxPosition", "t.ends.Y" } })
        {
            std::string edge = std::string("(") + end + "-Clamp(t.Position.Y,t.MinPosition.Y,t.MaxPosition.Y))/t.ends.W";
            if (Across())
            {
                Replace(edge, "Position.Y", "Position.X");
            }
            auto bound = m_compositor.CreateExpressionAnimation(winrt::to_hstring(Across() ? "Vector3(" + edge + ",0,0)" : "Vector3(0," + edge + ",0)"));
            bound.SetReferenceParameter(L"t", m_touch.tracker);
            m_wheel.tracker.StartAnimation(name, bound);
        }
        Follow();
        Rests();
    }

    void Scroller::Send(Side& side, double to)
    {
        side.request = side.jump = side.tracker.TryUpdatePosition(Along(to));
        side.push = 0;
        side.waits = true;
        side.moving = false;
        side.glides = false;
        side.at = side.rest = to;
    }

    void Scroller::Shift(double by)
    {
        EndGlide();
        m_touch.shift = m_touch.tracker.TryUpdatePositionBy(Along(by));
        m_touch.at += by;
        m_touch.rest += by;
    }

    bool Scroller::Gliding() const
    {
        return m_gliding && m_touch.moving && m_touch.glides;
    }

    void Scroller::BeginGlide()
    {
        EndGlide();
        auto ticks = m_compositor.CreateScalarKeyFrameAnimation();
        ticks.Duration(std::chrono::seconds(int64_t(Longest)));
        ticks.InsertKeyFrame(0, 0);
        ticks.InsertKeyFrame(1, float(Longest), m_compositor.CreateLinearEasingFunction());
        m_touch.tracker.Properties().InsertScalar(L"ticks", 0);
        m_touch.tracker.Properties().StartAnimation(L"ticks", ticks);
        std::string at = Across() ? "this.CurrentValue.X" : "this.CurrentValue.Y";
        std::string rounded = Across() ? "this.CurrentValue.Y" : "this.CurrentValue.X";
        std::string by = "(t.glide.X*Max(0,t.ticks-this.CurrentValue.Z)+" + rounded + ")";
        std::string to = "Clamp(" + at + "+" + by + ",t.glide.Y,t.glide.Z)";
        std::string rest = "((" + to + "==t.glide.Y||" + to + "==t.glide.Z)?0:" + by + "-(" + to + "-" + at + "))";
        auto glide = m_compositor.CreateExpressionAnimation(
            winrt::to_hstring("Vector3(" + (Across() ? to + "," + rest : rest + "," + to) + ",t.ticks)"));
        glide.SetReferenceParameter(L"t", m_touch.tracker);
        m_touch.request = m_touch.tracker.TryUpdatePositionWithAnimation(glide);
        m_gliding = true;
        m_touch.waits = true;
        m_touch.moving = true;
        m_touch.glides = true;
    }

    void Scroller::EndGlide()
    {
        if (std::exchange(m_gliding, false) && m_touch.tracker)
        {
            m_touch.tracker.Properties().StopAnimation(L"ticks");
        }
    }

    void Scroller::Jump(double to)
    {
        EndGlide();
        if (!m_touch.tracker)
        {
            return;
        }
        to = std::clamp(to, m_look.min, m_look.max);
        bool shows = m_touch.moving || m_wheel.moving || std::abs(to - Total()) > 0.01;
        if (m_wheel.moving)
        {
            Send(m_wheel, m_wheel.at);
        }
        Ends();
        Send(m_touch, to - m_wheel.at * Step());
        Tell();
        if (shows)
        {
            Show(false);
        }
    }

    void Scroller::Go(double to, double duration, LoomCurve const& curve)
    {
        EndGlide();
        if (!m_touch.tracker)
        {
            return;
        }
        to = Snapped(to);
        double from = Total();
        double by = std::clamp(to - from, -m_look.length, m_look.length);
        if (duration <= 0 || std::abs(by) < 0.01 || curve.kind == LOOM_CURVE_HOLD || (m_bars && !m_bars->look.animates))
        {
            Jump(to);
            return;
        }
        if (m_wheel.moving || by != to - from)
        {
            Jump(to - by);
        }
        Ends();
        double there = m_wheel.at * Step();
        auto animation = m_compositor.CreateVector3KeyFrameAnimation();
        animation.Duration(std::chrono::duration_cast<winrt::Windows::Foundation::TimeSpan>(std::chrono::duration<double>(duration)));
        auto linear = m_compositor.CreateLinearEasingFunction();
        if (curve.kind == LOOM_CURVE_BEZIER)
        {
            animation.InsertKeyFrame(1, Along(to - there),
                m_compositor.CreateCubicBezierEasingFunction(
                    { float(curve.values[0]), float(curve.values[1]) }, { float(curve.values[2]), float(curve.values[3]) }));
        }
        else
        {
            animation.SetVector3Parameter(L"to", Along(to - there));
            double before = 0;
            double slope = loom_curve_at(&curve, Slope) / Slope;
            for (int i = 1; curve.kind == LOOM_CURVE_SPRING && i <= Steps; ++i)
            {
                double x = std::min(double(i) / Steps, 1 - 2 * Slope);
                double after = loom_curve_at(&curve, x);
                double next = (loom_curve_at(&curve, x + Slope) - loom_curve_at(&curve, x - Slope)) / (2 * Slope);
                double third = 3 * Steps * (after - before);
                CompositionEasingFunction easing = linear;
                if (std::abs(third) > 1e-6)
                {
                    easing = m_compositor.CreateCubicBezierEasingFunction(
                        { 1.0f / 3, float(slope / third) }, { 2.0f / 3, float(1 - next / third) });
                }
                auto name = L"f" + std::to_wstring(i);
                animation.SetScalarParameter(name, float(after));
                animation.InsertExpressionKeyFrame(float(x), L"Lerp(this.StartingValue,to," + name + L")", easing);
                before = after;
                slope = next;
            }
            animation.InsertKeyFrame(1, Along(to - there), linear);
        }
        m_touch.request = m_touch.tracker.TryUpdatePositionWithAnimation(animation);
        m_touch.waits = true;
        m_touch.moving = true;
        m_touch.glides = true;
        m_touch.rest = to - there;
        Tell();
        Show(false);
    }

    void Scroller::Fling(double velocity)
    {
        EndGlide();
        if (m_touch.tracker)
        {
            m_touch.tracker.TryUpdatePositionWithAdditionalVelocity(Along(velocity));
        }
    }

    void Scroller::Glide(double speed, double until)
    {
        if (!m_touch.tracker)
        {
            return;
        }
        double to = std::clamp(until, m_look.min, m_look.max) - m_wheel.rest * Step();
        bool goes = !m_touch.held && std::isfinite(speed) && speed != 0 && (to - m_touch.at) / speed >= Shortest;
        bool gliding = Gliding();
        if (!goes)
        {
            EndGlide();
            if (gliding)
            {
                Halt(m_touch);
            }
            return;
        }
        Ends();
        constexpr float Far = std::numeric_limits<float>::max();
        m_touch.tracker.Properties().InsertVector3(L"glide", { float(speed), speed > 0 ? -Far : float(to), speed > 0 ? float(to) : Far });
        if (!gliding)
        {
            BeginGlide();
        }
        m_touch.rest = to;
        Tell();
        Show(false);
    }

    void Scroller::Notch(double notches)
    {
        TakeWheel();
        if (m_wheel.tracker)
        {
            double before = (m_wheel.push ? m_wheel.aims : m_wheel.rest) - m_wheel.at;
            double after = before + notches * Unit;
            double start = Slowest * (Sign(after) - Sign(before));
            m_wheel.push = m_wheel.tracker.TryUpdatePositionWithAdditionalVelocity(Along(notches * Unit * Decay + start));
            m_wheel.aims = m_wheel.at + after;
        }
    }

    void Scroller::Answered(Side& side, int request)
    {
        if (request >= side.push)
        {
            side.push = 0;
        }
        if (request >= side.jump)
        {
            side.jump = 0;
        }
    }

    void Scroller::Ignored(Side& side, int request)
    {
        Answered(side, request);
        bool lost = request == side.shift ? request > side.request : side.waits && request == side.request;
        if (!lost)
        {
            return;
        }
        side.waits = false;
        side.moving = false;
        side.glides = false;
        side.at = side.rest = side.heard;
        if (&side == &m_touch)
        {
            EndGlide();
        }
        Tell();
    }

    void Scroller::Entered(Side& side, int request, bool moving, double rest)
    {
        Answered(side, request);
        if (side.waits && request < side.request)
        {
            return;
        }
        side.waits = false;
        bool shows = moving || side.moving || side.held;
        side.held = false;
        side.moving = moving;
        side.rest = rest;
        Tell();
        if (&side == &m_touch && !moving)
        {
            EndGlide();
        }
        if (&side == &m_wheel)
        {
            Ends();
            Align();
        }
        else if (!moving && (std::exchange(side.glides, false) | std::exchange(m_stopped, false)))
        {
            Align();
        }
        if (shows)
        {
            Show(&side == &m_wheel, &side == &m_touch && !m_hovers);
        }
    }

    void Scroller::Align()
    {
        double rest = m_touch.at + m_wheel.rest * Step();
        if (m_touch.moving || m_touch.held || (m_look.flags & LOOM_SCROLL_PAGES) || rest <= m_look.min || rest >= m_look.max)
        {
            return;
        }
        double by = std::round(rest * m_look.scale) / m_look.scale - rest;
        if (std::abs(by) > 0.002)
        {
            Shift(by);
        }
    }

    void Scroller::Moved(Side& side, int request, double at)
    {
        side.heard = at;
        Answered(side, request);
        if (side.jump > 0)
        {
            return;
        }
        side.waits &= request < side.request;
        bool rests = !side.moving || side.rest == side.at;
        side.at = at;
        if (rests)
        {
            side.rest = at;
        }
        Tell();
        if (&side == &m_touch && Gliding() && !side.waits && float(at) == float(side.rest))
        {
            EndGlide();
            Halt(side, true);
        }
    }

    bool Scroller::Heard(double& at, double& rest)
    {
        at = At();
        rest = Rest();
        return std::exchange(m_heard, false);
    }

    std::string Scroller::Describe() const
    {
        char text[160];
        std::snprintf(text, sizeof text, " scrolls %g to %g along %g flags %u%s", m_look.min, m_look.max, m_look.length, m_look.flags,
            m_touch.tracker ? "" : " still");
        return text;
    }
}
