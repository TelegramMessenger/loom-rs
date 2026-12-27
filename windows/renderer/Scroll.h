#pragma once

#include "Bar.h"
#include "UIFlavor.h"
#include "loom.h"

#include <functional>
#include <memory>
#include <optional>
#include <string>

namespace loom
{
    struct ScrollLook
    {
        LoomScrollFlags flags = 0;
        double min = 0;
        double max = 0;
        double length = 0;
        double scale = 1;
        double bar_start = 0;
        double bar_end = 0;
        bool right_to_left = false;

        bool operator==(ScrollLook const&) const = default;

        bool Moves() const
        {
            return max - min > 0.01 && length > 0;
        }
    };

    class Scroller
    {
    public:
        explicit Scroller(winrt::UIComposition::Compositor const& compositor, std::function<void()> const* news = nullptr);
        ~Scroller();

        Scroller(Scroller const&) = delete;
        Scroller& operator=(Scroller const&) = delete;

        winrt::UIComposition::ContainerVisual const& Area() const
        {
            return m_area;
        }

        winrt::UIComposition::ContainerVisual const& Content() const
        {
            return m_content;
        }

        void Attach(winrt::UIComposition::ContainerVisual const& outer);
        void Detach();
        void Through(winrt::UIComposition::Visual const& wheel, winrt::UIComposition::Visual const& touch);
        void LetGo(bool early);
        void Take();
        void Set(ScrollLook const& look, double width, double height);
        void Jump(double to);
        void Go(double to, double duration, LoomCurve const& curve);
        void Fling(double velocity);
        void Glide(double speed, double until);
        void TakeWheel();
        void Notch(double notches);
        void Bars(BarKit const* kit);
        void Hover(double x, double y);
        void Leave();
        bool Over(double x, double y) const;
        bool Press(double x, double y);
        void Drag(double x, double y);
        bool Repeat();
        void Release();
        bool Stop();
        bool Moving() const;
        bool Swiped() const;
        bool Rushes() const;
        bool Heard(double& at, double& rest);
        double At() const;
        double Rest() const;
        std::string Describe() const;

        bool Across() const
        {
            return m_look.flags & LOOM_SCROLL_ACROSS;
        }

        winrt::Windows::Foundation::Numerics::float2 Size() const
        {
            return m_size;
        }

        winrt::UIInteractions::InteractionTracker const& Tracker() const
        {
            return m_touch.tracker;
        }

        winrt::UIInteractions::VisualInteractionSource const& Source() const
        {
            return m_touch.source;
        }

        std::unique_ptr<Bar> const& Shown() const
        {
            return m_bar;
        }

    private:
        struct Owner;

        struct Side
        {
            winrt::UIInteractions::InteractionTracker tracker{ nullptr };
            winrt::UIInteractions::VisualInteractionSource source{ nullptr };
            winrt::UIInteractions::IInteractionTrackerOwner owner{ nullptr };
            double at = 0;
            double rest = 0;
            double heard = 0;
            bool moving = false;
            bool held = false;
            bool glides = false;
            bool waits = false;
            int request = 0;
            int shift = 0;
            int jump = 0;
            int push = 0;
            double aims = 0;
        };

        struct Gliding
        {
            double speed = 0;
            double until = 0;
        };

        winrt::Windows::Foundation::Numerics::float3 Along(double value) const;
        void Begin(Side& side);
        void End(Side& side);
        void Listen(Side& side, winrt::UIComposition::Visual const& visual, bool wheel);
        bool Off(Side const& side) const;
        void Mode(Side const& side) const;
        void Send(Side& side, double to);
        void Shift(double by);
        void Halt(Side& side);
        void EndGlide();
        void Answered(Side& side, int request);
        void Ignored(Side& side, int request);
        void Entered(Side& side, int request, bool moving, double rest);
        void Moved(Side& side, int request, double at);
        void Ends();
        void Follow();
        void Rests();
        void Align();
        void Nudge();
        double Snapped(double at) const;
        void Frame();
        void Lay(ScrollLook const& look, double width, double height);
        bool Barred() const;
        void Show(bool mouse, bool ended = false);
        void Tell();
        double Step() const;
        double Total() const;
        std::string Filled(std::string text) const;

        winrt::UIComposition::Compositor m_compositor;
        winrt::UIComposition::ContainerVisual m_area{ nullptr };
        winrt::UIComposition::ContainerVisual m_content{ nullptr };
        winrt::UIComposition::ContainerVisual m_outer{ nullptr };
        winrt::UIComposition::Visual m_wheel_through{ nullptr };
        winrt::UIComposition::Visual m_touch_through{ nullptr };
        std::function<void()> const* m_news;
        ScrollLook m_look;
        Side m_touch;
        Side m_wheel;
        bool m_takes_wheel = false;
        bool m_lets_go = false;
        bool m_heard = false;
        BarKit const* m_bars = nullptr;
        std::unique_ptr<Bar> m_bar;
        winrt::Windows::Foundation::Numerics::float2 m_size{};
        bool m_hovers = false;
        bool m_stopped = false;
        bool m_gliding = false;
        bool m_glide_unheard = false;
        std::optional<Gliding> m_next_glide;
        BarPart m_held = BarPart::None;
        winrt::Windows::Foundation::Numerics::float2 m_pointer{};
        double m_grip = 0;
        double m_dragged = 0;
    };
}
