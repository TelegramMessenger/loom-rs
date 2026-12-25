#include <windows.h>
#include <unknwn.h>

#include "Clock.h"

#include <dwmapi.h>
#include <winrt/Windows.Foundation.h>

#include <algorithm>
#include <cmath>
#include <mutex>

namespace loom
{
    using namespace winrt::UIComposition;
    using namespace winrt::UIInteractions;

    namespace
    {
        constexpr double Span = 1e6;
        constexpr double Rebase = 64;
        constexpr size_t Marks = 5;

        struct FrameStatistics
        {
            UINT64 start;
            UINT64 target;
            UINT64 period;
        };

        using GetFrameId = HRESULT(WINAPI*)(int type, UINT64* id);
        using GetStatistics = HRESULT(WINAPI*)(UINT64 id, FrameStatistics* statistics, UINT count, void* targets, UINT* actual);

        struct Exports
        {
            GetFrameId frame = nullptr;
            GetStatistics statistics = nullptr;

            Exports()
            {
                if (HMODULE dcomp = LoadLibraryExW(L"dcomp.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32))
                {
                    frame = reinterpret_cast<GetFrameId>(GetProcAddress(dcomp, "DCompositionGetFrameId"));
                    statistics = reinterpret_cast<GetStatistics>(GetProcAddress(dcomp, "DCompositionGetStatistics"));
                }
            }
        };

        Exports const& Dcomp()
        {
            static Exports exports;
            return exports;
        }

        int64_t Qpc()
        {
            LARGE_INTEGER now{};
            QueryPerformanceCounter(&now);
            return now.QuadPart;
        }

        double Frequency()
        {
            static double frequency = [] {
                LARGE_INTEGER value{};
                QueryPerformanceFrequency(&value);
                return double(value.QuadPart);
            }();
            return frequency;
        }

        double Median(std::vector<double> values)
        {
            std::sort(values.begin(), values.end());
            return values[values.size() / 2];
        }
    }

    struct ClockProbe::Owner : winrt::implements<Owner, IInteractionTrackerOwner>
    {
        ClockProbe* probe = nullptr;

        void CustomAnimationStateEntered(InteractionTracker const&, InteractionTrackerCustomAnimationStateEnteredArgs const&)
        {
        }

        void IdleStateEntered(InteractionTracker const&, InteractionTrackerIdleStateEnteredArgs const&)
        {
        }

        void InertiaStateEntered(InteractionTracker const&, InteractionTrackerInertiaStateEnteredArgs const&)
        {
        }

        void InteractingStateEntered(InteractionTracker const&, InteractionTrackerInteractingStateEnteredArgs const&)
        {
        }

        void RequestIgnored(InteractionTracker const&, InteractionTrackerRequestIgnoredArgs const&)
        {
        }

        void ValuesChanged(InteractionTracker const&, InteractionTrackerValuesChangedArgs const& args)
        {
            if (probe)
            {
                auto position = args.Position();
                probe->m_observe({ double(position.x), double(position.y) });
            }
        }
    };

    ClockProbe::ClockProbe(Compositor const& compositor, Observe observe) : m_compositor(compositor), m_observe(std::move(observe))
    {
    }

    ClockProbe::~ClockProbe()
    {
        Stop();
    }

    void ClockProbe::Follow(std::string const& value, CompositionPropertySet const& clock, CompositionObject const& target)
    {
        if (!m_tracker)
        {
            auto owner = winrt::make_self<Owner>();
            owner->probe = this;
            m_owner = owner.as<IInteractionTrackerOwner>();
            m_tracker = InteractionTracker::CreateWithOwner(m_compositor, m_owner);
            m_tracker.MinPosition({ -1e7f, -1e7f, -1e7f });
            m_tracker.MaxPosition({ 1e7f, 1e7f, 1e7f });
        }
        auto expression = m_compositor.CreateExpressionAnimation(winrt::to_hstring("Vector3(c.t," + value + ",0)"));
        expression.SetReferenceParameter(L"c", clock);
        if (target)
        {
            expression.SetReferenceParameter(L"v", target);
        }
        m_tracker.TryUpdatePositionWithAnimation(expression);
    }

    void ClockProbe::Stop()
    {
        if (m_owner)
        {
            winrt::get_self<Owner>(m_owner)->probe = nullptr;
            m_owner = nullptr;
        }
        if (m_tracker)
        {
            m_tracker.Close();
            m_tracker = nullptr;
        }
    }

    Clock::Clock(Compositor const& compositor) : m_compositor(compositor)
    {
        m_properties = compositor.CreatePropertySet();
        m_properties.InsertScalar(L"t", 0);
        m_properties.InsertScalar(L"k", 1);
        m_properties.InsertScalar(L"c", 0);
        m_properties.InsertScalar(L"d", 0);
        m_properties.InsertScalar(L"mark", 0);
    }

    std::string Clock::Time()
    {
        return "(c.t*c.k+c.c)";
    }

    std::string Clock::Ahead()
    {
        return "(c.t*c.k+c.c+c.d)";
    }

    double Clock::Seconds(int64_t qpc)
    {
        return double(qpc) / Frequency();
    }

    double Clock::NextFrame()
    {
        auto frame = Frame();
        if (frame.target == 0 || frame.period <= 0)
        {
            return Seconds(Qpc());
        }
        int64_t next = frame.target + frame.period;
        int64_t late = Qpc() - next;
        return Seconds(late <= 0 ? next : next + (late / frame.period + 1) * frame.period);
    }

    double Clock::Utc(double now)
    {
        FILETIME time;
        GetSystemTimePreciseAsFileTime(&time);
        double ahead = now - Seconds(Qpc());
        uint64_t ticks = (uint64_t(time.dwHighDateTime) << 32) | time.dwLowDateTime;
        return double(ticks - 116444736000000000ull) / 1e7 + ahead;
    }

    ClockFrame Clock::Frame()
    {
        auto const& dcomp = Dcomp();
        if (!dcomp.frame || !dcomp.statistics)
        {
            return {};
        }
        UINT64 created = 0;
        UINT64 completed = 0;
        if (FAILED(dcomp.frame(0, &created)))
        {
            return {};
        }
        FrameStatistics statistics{};
        UINT count = 0;
        if (SUCCEEDED(dcomp.statistics(created, &statistics, 0, nullptr, &count)) && statistics.period > 0)
        {
            return { created, int64_t(statistics.target), int64_t(statistics.period) };
        }
        if (SUCCEEDED(dcomp.frame(2, &completed)) && SUCCEEDED(dcomp.statistics(completed, &statistics, 0, nullptr, &count)) &&
            statistics.period > 0)
        {
            return { created, int64_t(statistics.target) + int64_t(created - completed) * int64_t(statistics.period), int64_t(statistics.period) };
        }
        return { created, 0, 0 };
    }

    double Clock::RefreshPeriod()
    {
        static std::mutex lock;
        static UINT64 first = 0;
        static UINT64 last = 0;
        static double average = 0;
        DWM_TIMING_INFO info{};
        info.cbSize = sizeof info;
        if (FAILED(DwmGetCompositionTimingInfo(nullptr, &info)) || info.qpcRefreshPeriod == 0)
        {
            return 0;
        }
        double period = double(info.qpcRefreshPeriod);
        std::lock_guard guard(lock);
        if (first == 0 || info.qpcVBlank < last)
        {
            first = last = info.qpcVBlank;
            average = 0;
        }
        double unit = average > 0 ? average : period;
        double step = double(info.qpcVBlank - last);
        if (std::abs(step - std::round(step / unit) * unit) > unit * 0.01)
        {
            first = info.qpcVBlank;
            average = 0;
            unit = period;
        }
        last = info.qpcVBlank;
        double elapsed = double(info.qpcVBlank - first);
        double refreshes = std::round(elapsed / unit);
        if (refreshes < 60)
        {
            return period / Frequency();
        }
        average = elapsed / refreshes;
        return average / Frequency();
    }

    void Clock::Write()
    {
        m_properties.InsertScalar(L"k", float(m_rate));
        m_properties.InsertScalar(L"c", float(m_shift));
        m_properties.InsertScalar(L"d", float(m_held ? 0 : m_lead));
    }

    bool Clock::Hold(double now)
    {
        bool moved = std::isnan(m_origin) || std::abs(now - m_origin) >= Rebase;
        if (moved)
        {
            m_origin = now;
        }
        if (m_probe)
        {
            m_probe->Stop();
        }
        m_held = true;
        m_anchored = false;
        m_rate = 1;
        m_shift = 0;
        Write();
        m_properties.StopAnimation(L"t");
        m_properties.InsertScalar(L"t", float(now - m_origin));
        return moved;
    }

    bool Clock::Run(double now)
    {
        bool moved = std::isnan(m_origin) || now != m_origin;
        Start(now);
        return moved;
    }

    void Clock::Start(double now)
    {
        m_origin = now;
        m_held = false;
        m_marks.clear();
        if (m_lead <= 0)
        {
            m_lead = RefreshPeriod();
        }
        auto linear = m_compositor.CreateLinearEasingFunction();
        auto animation = m_compositor.CreateScalarKeyFrameAnimation();
        animation.InsertKeyFrame(0, 0, linear);
        animation.InsertKeyFrame(1, float(Span), linear);
        animation.Duration(winrt::Windows::Foundation::TimeSpan(int64_t(Span * 1e7)));
        m_properties.StartAnimation(L"t", animation);
        auto frame = Frame();
        if (m_step > 0 && frame.target != 0 && frame.period > 0)
        {
            m_frame_origin = double(frame.id) + 1;
            m_shift = Seconds(frame.target + frame.period) - m_origin;
            m_anchored = true;
        }
        else
        {
            m_rate = 1;
            m_shift = 0;
            m_anchored = false;
        }
        Write();
        Anchor();
    }

    bool Clock::Keep(double now)
    {
        if (m_held)
        {
            return false;
        }
        bool moved = false;
        if (now - m_origin >= Rebase)
        {
            Start(now);
            moved = true;
        }
        if (!m_anchored || Seconds(Qpc()) - m_refined >= 1)
        {
            Anchor();
        }
        return moved;
    }

    void Clock::Anchor()
    {
        if (m_held || (m_probe && !m_marks.empty()) || Frame().period <= 0)
        {
            return;
        }
        m_marks.clear();
        m_steps.clear();
        m_last = std::numeric_limits<double>::quiet_NaN();
        if (!m_probe)
        {
            m_probe = std::make_unique<ClockProbe>(m_compositor, [this](ClockSample const& sample) { Observe(sample); });
        }
        m_refined = Seconds(Qpc());
        m_probe->Follow("c.mark", m_properties);
        m_marks.push_back({ ++m_mark, Frame().id });
        m_properties.InsertScalar(L"mark", float(m_mark));
    }

    void Clock::Observe(ClockSample const& sample)
    {
        if (!std::isnan(m_last) && sample.clock > m_last)
        {
            m_steps.push_back(sample.clock - m_last);
        }
        m_last = sample.clock;
        if (m_marks.empty())
        {
            return;
        }
        auto& mark = m_marks.back();
        if (std::isnan(mark.clock))
        {
            if (sample.value != double(float(mark.number)))
            {
                return;
            }
            mark.clock = sample.clock;
        }
        if (m_marks.size() >= Marks)
        {
            Finish();
            return;
        }
        auto frame = Frame().id;
        if (frame == 0)
        {
            m_probe->Stop();
            m_marks.clear();
            return;
        }
        m_marks.push_back({ ++m_mark, frame });
        m_properties.InsertScalar(L"mark", float(m_mark));
    }

    void Clock::Finish()
    {
        m_probe->Stop();
        auto marks = std::move(m_marks);
        m_marks.clear();
        if (m_steps.empty())
        {
            return;
        }
        double step = std::round(Median(m_steps) / 1e-7) * 1e-7;
        auto frame = Frame();
        if (step <= 0 || frame.period <= 0 || frame.target == 0)
        {
            return;
        }
        std::vector<double> origins;
        for (auto const& mark : marks)
        {
            if (!std::isnan(mark.clock))
            {
                origins.push_back(double(mark.frame) + 1 - mark.clock / step);
            }
        }
        if (origins.empty())
        {
            return;
        }
        m_step = step;
        m_frame_origin = Median(origins);
        m_anchored = true;
        Refine();
    }

    void Clock::Refine()
    {
        m_refined = Seconds(Qpc());
        double period = RefreshPeriod();
        auto frame = Frame();
        if (period <= 0 || frame.target == 0 || m_step <= 0)
        {
            return;
        }
        double clock = m_step * (double(frame.id) - m_frame_origin);
        double media = Seconds(frame.target) - m_origin;
        m_rate = period / m_step;
        m_shift = media - m_rate * clock;
        m_lead = period;
        Write();
    }
}
