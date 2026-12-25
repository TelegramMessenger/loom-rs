#pragma once

#include "UIFlavor.h"

#include <cstdint>
#include <functional>
#include <limits>
#include <memory>
#include <string>
#include <vector>

namespace loom
{
    struct ClockFrame
    {
        uint64_t id = 0;
        int64_t target = 0;
        int64_t period = 0;
    };

    struct ClockSample
    {
        double clock = 0;
        double value = 0;
    };

    class ClockProbe
    {
    public:
        using Observe = std::function<void(ClockSample const&)>;

        ClockProbe(winrt::UIComposition::Compositor const& compositor, Observe observe);
        ~ClockProbe();
        ClockProbe(ClockProbe const&) = delete;
        ClockProbe& operator=(ClockProbe const&) = delete;

        void Follow(std::string const& value, winrt::UIComposition::CompositionPropertySet const& clock,
            winrt::UIComposition::CompositionObject const& target = nullptr);
        void Stop();

    private:
        struct Owner;

        winrt::UIComposition::Compositor m_compositor;
        Observe m_observe;
        winrt::UIInteractions::InteractionTracker m_tracker{ nullptr };
        winrt::UIInteractions::IInteractionTrackerOwner m_owner{ nullptr };
    };

    class Clock
    {
    public:
        explicit Clock(winrt::UIComposition::Compositor const& compositor);

        winrt::UIComposition::CompositionPropertySet const& Properties() const
        {
            return m_properties;
        }

        double Origin() const
        {
            return m_origin;
        }

        double Rate() const
        {
            return m_rate;
        }

        double Shift() const
        {
            return m_shift;
        }

        bool Anchored() const
        {
            return m_anchored;
        }

        bool Held() const
        {
            return m_held;
        }

        double Media(double clock) const
        {
            return m_origin + clock * m_rate + m_shift;
        }

        static std::string Time();
        static std::string Ahead();
        static ClockFrame Frame();
        static double RefreshPeriod();
        static double Seconds(int64_t qpc);
        static double NextFrame();
        static double Utc(double now);

        bool Hold(double now);
        bool Run(double now);
        bool Keep(double now);

    private:
        struct Mark
        {
            int number = 0;
            uint64_t frame = 0;
            double clock = std::numeric_limits<double>::quiet_NaN();
        };

        void Start(double now);
        void Anchor();
        void Observe(ClockSample const& sample);
        void Finish();
        void Refine();
        void Write();

        winrt::UIComposition::Compositor m_compositor;
        winrt::UIComposition::CompositionPropertySet m_properties{ nullptr };
        std::unique_ptr<ClockProbe> m_probe;
        std::vector<Mark> m_marks;
        std::vector<double> m_steps;
        double m_last = std::numeric_limits<double>::quiet_NaN();
        int m_mark = 0;
        double m_origin = std::numeric_limits<double>::quiet_NaN();
        double m_rate = 1;
        double m_shift = 0;
        double m_lead = 0;
        double m_step = 0;
        double m_frame_origin = 0;
        double m_refined = 0;
        bool m_anchored = false;
        bool m_held = true;
    };
}
