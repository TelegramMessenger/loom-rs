#pragma once

#include "UIFlavor.h"
#include "loom.h"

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

        bool operator==(ScrollLook const&) const = default;

        bool Moves() const
        {
            return max - min > 0.01 && length > 0;
        }
    };

    class Scroller
    {
    public:
        explicit Scroller(winrt::UIComposition::Compositor const& compositor);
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
        void Set(ScrollLook const& look, double width, double height);
        void Jump(double to);
        void Fling(double velocity);
        void TakeWheel();
        void Notch(double notches);
        bool Heard(double& at, double& rest);
        double At() const;
        double Rest() const;
        std::string Describe() const;

    private:
        struct Owner;

        struct Side
        {
            winrt::UIInteractions::InteractionTracker tracker{ nullptr };
            winrt::UIInteractions::VisualInteractionSource source{ nullptr };
            winrt::UIInteractions::IInteractionTrackerOwner owner{ nullptr };
            double at = 0;
            double rest = 0;
            bool moving = false;
            bool held = false;
            bool waits = false;
            int request = 0;
        };

        bool Across() const
        {
            return m_look.flags & LOOM_SCROLL_ACROSS;
        }

        winrt::Windows::Foundation::Numerics::float3 Along(double value) const;
        void Begin(Side& side);
        void End(Side& side);
        void Listen(Side& side, winrt::UIComposition::Visual const& visual, bool wheel);
        void Send(Side& side, double to);
        void Entered(Side& side, int request, bool moving, double rest);
        void Moved(Side& side, int request, double at);
        void Ends();
        void Follow();
        void Rests();
        void Align();
        double Step() const;
        double Total() const;
        std::string Filled(std::string text) const;

        winrt::UIComposition::Compositor m_compositor;
        winrt::UIComposition::ContainerVisual m_area{ nullptr };
        winrt::UIComposition::ContainerVisual m_content{ nullptr };
        winrt::UIComposition::ContainerVisual m_outer{ nullptr };
        ScrollLook m_look;
        Side m_touch;
        Side m_wheel;
        bool m_takes_wheel = false;
        bool m_heard = false;
    };
}
