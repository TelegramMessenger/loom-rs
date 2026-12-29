#include "WindowPart.h"

#include "Presenter.h"

#include <algorithm>
#include <chrono>
#include <exception>
#include <unordered_map>
#include <utility>

namespace loom
{
    using namespace winrt::UIXaml;

    namespace
    {
        constexpr double Soon = 1.0 / 30;
        constexpr double Longest = 86400;
        constexpr double Held = 0.35;

        double Now()
        {
            LARGE_INTEGER counter, frequency;
            QueryPerformanceCounter(&counter);
            QueryPerformanceFrequency(&frequency);
            return double(counter.QuadPart) / double(frequency.QuadPart);
        }

        bool Same(LoomPoint a, LoomPoint b)
        {
            return a.x == b.x && a.y == b.y;
        }

        bool Reads()
        {
            BOOL speaks = FALSE;
            return SystemParametersInfoW(SPI_GETSCREENREADER, 0, &speaks, 0) && speaks;
        }

        void KeepUntilDestroyed(XamlRoot const& root, winrt::Microsoft::UI::WindowId window)
        {
            thread_local auto& kept = *new std::unordered_map<uint64_t, XamlRoot>;
            auto closes = kept.contains(window.Value) ? nullptr : winrt::Microsoft::UI::Windowing::AppWindow::GetFromWindowId(window);
            if (!closes)
            {
                return;
            }
            kept.emplace(window.Value, root);
            closes.Destroying([window](auto const&, auto const&) {
                auto gone = kept.extract(window.Value);
                auto queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread();
                if (queue && !gone.empty())
                {
                    queue.TryEnqueue([root = gone.mapped()] {});
                }
            });
        }
    }

    WindowPart::WindowPart(std::shared_ptr<ContextPart> context, LoomRootSettings const& settings) :
        m_context(std::move(context)), m_settings(settings), m_speaks(settings.screen_reader), m_given(settings.largest),
        m_largest(settings.largest)
    {
        m_settings.scale = m_scale;
        if (m_settings.drag_distance <= 0)
        {
            int across = GetSystemMetricsForDpi(SM_CXDRAG, USER_DEFAULT_SCREEN_DPI);
            int down = GetSystemMetricsForDpi(SM_CYDRAG, USER_DEFAULT_SCREEN_DPI);
            m_settings.drag_distance = std::max(across, down);
        }
        m_context->Add(*this);
    }

    WindowPart::~WindowPart()
    {
        try
        {
            Stop();
            Unfollow();
        }
        catch (...)
        {
        }
        m_context->Remove(*this);
        loom_frame_free(m_frame);
        if (m_root)
        {
            loom_root_free(m_context->Handle(), m_root);
        }
    }

    void WindowPart::LetGo(std::shared_ptr<WindowPart> window)
    {
        if (window && window->m_context->IsBusy())
        {
            auto& context = *window->m_context;
            context.Later(0, [window = std::move(window)] {});
        }
    }

    LoomStatus WindowPart::Root()
    {
        return m_root ? LoomStatus(LOOM_OK) : loom_root_create(m_context->Handle(), &m_settings, &m_root);
    }

    LoomStatus WindowPart::Begin(winrt::UIComposition::Compositor const& compositor, double scale)
    {
        if (!m_context->Handle())
        {
            return LOOM_BAD_CALL;
        }
        Renew();
        if (m_renderer)
        {
            return Root();
        }
        bool speaks = m_speaks || Reads();
        bool changes = m_root && speaks != m_settings.screen_reader;
        m_scale = scale;
        m_settings.screen_reader = speaks;
        if (!m_root)
        {
            m_settings.scale = scale;
            if (auto status = Root(); status != LOOM_OK)
            {
                return status;
            }
        }
        m_due = changes;
        if (!m_context->IsBusy())
        {
            Settle();
        }
        m_devices = Devices::For(compositor, m_context->Graphics());
        m_renderer = std::make_unique<WindowRenderer>(compositor, scale, m_devices->Shared(), m_context->ImagesOf());
        m_renderer->Run(Now());
        return LOOM_OK;
    }

    void WindowPart::Renew()
    {
        if (!m_root || m_context->IsBusy())
        {
            return;
        }
        auto status = loom_root_settings(m_context->Handle(), m_root, &m_settings);
        if (status != LOOM_FAILED && status != LOOM_GONE)
        {
            return;
        }
        auto self = shared_from_this();
        Fail(status);
        Walk([](Presenter& page) { page.Starts(); });
        loom_frame_free(std::exchange(m_frame, nullptr));
        loom_root_free(m_context->Handle(), std::exchange(m_root, 0));
        m_surroundings.reset();
        if (!m_next_values && m_values.Size())
        {
            m_next_values = std::exchange(m_values, {});
        }
    }

    void WindowPart::End()
    {
        if (std::any_of(m_pages.begin(), m_pages.end(), [](Presenter const* page) { return page != nullptr; }))
        {
            Wake();
            return;
        }
        Stop();
        loom_frame_free(std::exchange(m_frame, nullptr));
        m_renderer.reset();
        m_devices.reset();
        m_next = INFINITY;
        m_dirty = false;
        Plan();
    }

    LoomStatus WindowPart::Theme(LoomEnvironment const& environment, std::vector<OwnedMaterial> materials)
    {
        if (m_theme && m_theme->Is(environment) && m_materials == materials)
        {
            Walk([](Presenter& page) { page.Surround(); });
            return LOOM_OK;
        }
        auto theme = std::make_unique<OwnedSurroundings>();
        theme->Set(environment);
        m_theme = std::move(theme);
        m_materials = std::move(materials);
        Retheme();
        return LOOM_OK;
    }

    void WindowPart::Retheme()
    {
        if (IsOnlyFor(nullptr))
        {
            return;
        }
        if (m_context->Refuses())
        {
            m_context->Later(0, [window = weak_from_this()] {
                if (auto kept = window.lock())
                {
                    kept->Retheme();
                }
            });
            return;
        }
        Walk([](Presenter& page) { page.Retheme(); });
    }

    Surroundings WindowPart::Around() const
    {
        auto now = m_theme->now;
        auto& environment = now.environment;
        environment.reduced_motion = !m_context->Settings().AnimationsEnabled();
        environment.text_scale = m_context->Words().TextScale();
        environment.parts |= LOOM_ENVIRONMENT_REDUCED_MOTION | LOOM_ENVIRONMENT_TEXT_SCALE;
        return now;
    }

    LoomStatus WindowPart::Surround()
    {
        return m_theme ? Surround(Around().environment) : LoomStatus(LOOM_OK);
    }

    LoomStatus WindowPart::Surround(LoomEnvironment const& environment)
    {
        return Has(environment) && !m_next_values ? LoomStatus(LOOM_OK) : Give(environment);
    }

    LoomStatus WindowPart::Give(LoomEnvironment const& environment)
    {
        auto given = std::make_unique<OwnedSurroundings>();
        given->Set(environment);
        auto now = given->now.environment;
        auto next = std::exchange(m_next_values, std::nullopt);
        auto const& values = next ? *next : m_values;
        now.values = values.Data();
        now.value_count = values.Size();
        auto status = loom_root_environment(m_context->Handle(), m_root, &now);
        if (status == LOOM_OK)
        {
            m_surroundings = std::move(given);
            if (next)
            {
                m_values = std::move(*next);
            }
        }
        return status;
    }

    LoomStatus WindowPart::Values(LoomField const* fields, size_t count)
    {
        m_next_values.emplace(fields, count);
        return Revalue();
    }

    LoomStatus WindowPart::Revalue()
    {
        if (!m_root || !m_next_values)
        {
            return LOOM_OK;
        }
        if (m_context->Refuses())
        {
            m_context->Later(0, [window = weak_from_this()] {
                if (auto kept = window.lock())
                {
                    kept->Revalue();
                }
            });
            return LOOM_OK;
        }
        return Give(m_surroundings ? m_surroundings->now.environment : LoomEnvironment{});
    }

    bool WindowPart::Has(LoomEnvironment const& environment) const
    {
        return m_surroundings && m_surroundings->Is(environment);
    }

    bool WindowPart::IsOnlyFor(Presenter const* page) const
    {
        return std::none_of(m_pages.begin(), m_pages.end(), [page](Presenter const* other) { return other && other != page; });
    }

    void WindowPart::Add(Presenter& page)
    {
        m_pages.push_back(&page);
    }

    void WindowPart::Remove(Presenter& page)
    {
        if (m_walks)
        {
            std::replace(m_pages.begin(), m_pages.end(), &page, static_cast<Presenter*>(nullptr));
        }
        else
        {
            std::erase(m_pages, &page);
        }
    }

    template <typename Body> void WindowPart::Walk(Body const& body)
    {
        struct Walking
        {
            explicit Walking(WindowPart& window) : window(window)
            {
                ++window.m_walks;
            }

            ~Walking()
            {
                if (!--window.m_walks)
                {
                    std::erase(window.m_pages, nullptr);
                }
            }

            WindowPart& window;
        } walking(*this);
        std::exception_ptr failed;
        for (size_t i = 0; i < m_pages.size(); ++i)
        {
            if (!m_pages[i])
            {
                continue;
            }
            try
            {
                body(*m_pages[i]);
            }
            catch (...)
            {
                failed = failed ? failed : std::current_exception();
            }
        }
        if (failed)
        {
            std::rethrow_exception(failed);
        }
    }

    double WindowPart::Hold() const
    {
        return m_settings.hold_time > 0 ? m_settings.hold_time : Held;
    }

    bool WindowPart::Speak(Presenter const& asks)
    {
        if (m_settings.screen_reader)
        {
            return true;
        }
        if (m_context->IsBusy())
        {
            return false;
        }
        m_settings.screen_reader = true;
        if (loom_root_settings(m_context->Handle(), m_root, &m_settings) != LOOM_OK)
        {
            m_settings.screen_reader = false;
            return false;
        }
        Walk([&](Presenter& page) {
            if (&page != &asks)
            {
                page.m_speech->Join();
            }
        });
        Wake();
        return true;
    }

    bool WindowPart::Rescale(double scale)
    {
        if (scale == m_scale)
        {
            return false;
        }
        m_scale = scale;
        if (!m_context->IsBusy())
        {
            Settle();
        }
        Wake();
        return true;
    }

    void WindowPart::Limit(LoomPoint room)
    {
        LoomPoint largest{ m_given.x > 0 ? m_given.x : room.x, m_given.y > 0 ? m_given.y : room.y };
        if (Same(largest, m_largest))
        {
            return;
        }
        m_largest = largest;
        if (!m_context->IsBusy())
        {
            Settle();
        }
    }

    void WindowPart::Settle()
    {
        if (m_scale == m_settings.scale && Same(m_largest, m_settings.largest) && !m_due)
        {
            return;
        }
        m_due = false;
        m_settings.scale = m_scale;
        m_settings.largest = m_largest;
        loom_root_settings(m_context->Handle(), m_root, &m_settings);
        if (m_renderer)
        {
            m_renderer->Rescale(m_scale);
        }
    }

    void WindowPart::Present(bool isPresent)
    {
        m_present += isPresent ? 1 : -1;
        if (!m_present)
        {
            Follow(nullptr);
        }
    }

    void WindowPart::Follow(XamlRoot const& root)
    {
        auto around = root ? root.ContentIslandEnvironment() : nullptr;
        auto window = around ? around.AppWindowId() : winrt::Microsoft::UI::WindowId{};
        if (window == m_followed)
        {
            return;
        }
        Unfollow();
        m_followed = window;
        m_activation = window.Value ? winrt::UIInput::InputActivationListener::GetForWindowId(window) : nullptr;
        if (m_activation)
        {
            KeepUntilDestroyed(root, window);
            m_activations = m_activation.InputActivationChanged([this](auto const&, auto const&) { Activated(); });
        }
        Activated();
    }

    void WindowPart::Unfollow()
    {
        if (m_activation)
        {
            m_activation.InputActivationChanged(m_activations);
            m_activation = nullptr;
        }
    }

    void WindowPart::Activated()
    {
        bool active = m_activation && m_activation.State() == winrt::UIInput::InputActivationState::Activated;
        if (active == m_settings.active)
        {
            return;
        }
        m_settings.active = active;
        if (!m_root)
        {
            return;
        }
        m_due = true;
        if (m_context->IsBusy())
        {
            Wake();
        }
        else
        {
            Settle();
        }
    }

    void WindowPart::Enlarged()
    {
        Walk([](Presenter& page) { page.Enlarged(); });
    }

    void WindowPart::Renewed()
    {
        m_repaints = m_renderer != nullptr;
        Walk([](Presenter& page) { page.Renewed(); });
        Wake();
    }

    void WindowPart::Wake()
    {
        m_dirty = true;
        Plan();
    }

    void WindowPart::Laid()
    {
        if (m_dirty && m_laid < MostLaid && !m_context->IsBusy())
        {
            ++m_laid;
            Miss();
            Walk([](Presenter& page) {
                if (page.Follows())
                {
                    page.Reveal();
                }
            });
            Update();
        }
        Plan();
    }

    void WindowPart::Plan()
    {
        if (m_renders || (!Plays() && m_left.empty()))
        {
            return;
        }
        m_renders = true;
        m_frames = winrt::UIMedia::CompositionTarget::Rendering([this](auto const&, auto const&) { Frame(); });
    }

    void WindowPart::Rest()
    {
        if (!Plays() && m_left.empty())
        {
            Stop();
        }
    }

    bool WindowPart::Plays() const
    {
        return std::any_of(m_pages.begin(), m_pages.end(), [](Presenter const* page) { return page && page->Plays(); });
    }

    void WindowPart::Leaves(LoomRect const& place)
    {
        m_left.push_back(place);
        m_leaves = m_dirty = true;
        Plan();
    }

    bool WindowPart::Crosses(Presenter& page)
    {
        auto host = page.Host();
        auto clipper = ClipperOf(host);
        bool comes = !m_left.empty() || m_crossings.empty();
        bool shows = !clipper.element ||
            std::all_of(m_left.begin(), m_left.end(), [&](LoomRect const& left) { return IsInside(left, clipper.area); });
        bool leaves = std::any_of(m_crossings.begin(), m_crossings.end(), [&](Crossing const& to) { return !to.clipper.element || IsInside(host, to.clipper.element); });
        if (!(comes && shows) && !leaves)
        {
            return false;
        }
        m_crossings.push_back({ &page, clipper });
        return true;
    }

    void WindowPart::Miss()
    {
        Walk([](Presenter& page) {
            if (page.IsGone())
            {
                page.Left();
            }
        });
    }

    void WindowPart::Raise()
    {
        for (auto const& to : m_crossings)
        {
            for (auto const& from : m_crossings)
            {
                if (to.page != from.page)
                {
                    to.page->Flies(from.page->Host());
                }
            }
        }
        m_crossings.clear();
        m_left.clear();
    }

    void WindowPart::Stop()
    {
        if (std::exchange(m_renders, false))
        {
            winrt::UIMedia::CompositionTarget::Rendering(m_frames);
        }
        if (m_timer)
        {
            m_timer.Stop();
        }
    }

    void WindowPart::Frame()
    {
        auto self = shared_from_this();
        if (m_context->IsBusy())
        {
            return;
        }
        m_laid = 0;
        Miss();
        if (std::exchange(m_leaves, false) && std::any_of(m_pages.begin(), m_pages.end(), [](Presenter const* page) { return page && page->Enters(); }))
        {
            return;
        }
        m_context->Settle();
        if (std::none_of(m_pages.begin(), m_pages.end(), [](Presenter const* page) { return page && page->Runs(); }))
        {
            if (!m_left.empty())
            {
                Update();
            }
            Stop();
            return;
        }
        double now = Now();
        double before = Clock::NextFrame() - Hold();
        bool ripens = false;
        bool moved = false;
        Walk([&](Presenter& page) { ripens |= page.Runs() && page.m_pointers->Ripens(before); });
        if (ripens)
        {
            return;
        }
        Walk([&](Presenter& page) { moved |= page.Runs() && page.Before(now); });
        m_context->Events();
        Walk([](Presenter& page) { page.m_speech->Resume(); });
        if (m_context->Waits())
        {
            m_context->Settle();
            m_context->Events();
        }
        if (m_dirty || now >= m_next)
        {
            if (!Update())
            {
                return;
            }
            m_context->Events();
        }
        bool restores = false;
        Walk([&](Presenter& page) {
            if (page.Runs() && page.Restore())
            {
                restores = true;
                moved |= page.Hear(now);
            }
        });
        if (restores)
        {
            if (!Update())
            {
                return;
            }
            m_context->Events();
        }
        double until = m_next;
        Walk([&](Presenter& page) {
            if (page.Runs())
            {
                moved |= page.After();
                until = std::min(until, page.Due());
            }
        });
        if (m_dirty || moved || until <= now + Soon)
        {
            return;
        }
        Stop();
        if (std::isinf(until))
        {
            return;
        }
        if (!m_timer)
        {
            m_timer = DispatcherTimer();
            m_timer.Tick([this](auto const&, auto const&) {
                m_timer.Stop();
                Plan();
            });
        }
        std::chrono::duration<double> wait(std::min(until - now - Soon / 2, Longest));
        m_timer.Interval(std::chrono::duration_cast<winrt::Windows::Foundation::TimeSpan>(wait));
        m_timer.Start();
    }

    bool WindowPart::Update()
    {
        if ((!m_renderer && m_left.empty()) || m_context->IsBusy())
        {
            return false;
        }
        auto self = shared_from_this();
        ContextPart::Applying applying(*m_context);
        m_dirty = false;
        Settle();
        Walk([](Presenter& page) { page.Starts(); });
        double now = Clock::NextFrame();
        loom_frame_free(std::exchange(m_frame, nullptr));
        LoomUpdate const* made = nullptr;
        if (auto status = loom_root_update(m_context->Handle(), m_root, now, Clock::Utc(now), &made); status != LOOM_OK)
        {
            m_crossings.clear();
            m_left.clear();
            Fail(status);
            return false;
        }
        m_frame = made->frame;
        m_next = made->next;
        if (!m_renderer)
        {
            loom_frame_free(std::exchange(m_frame, nullptr));
            m_next = INFINITY;
            m_left.clear();
            return true;
        }
        m_renderer->Keep(now);
        size_t at = 0;
        Walk([&](Presenter& page) {
            while (at < m_frame->port_count && m_frame->ports[at].port < page.m_engine.Id())
            {
                ++at;
            }
            bool found = at < m_frame->port_count && m_frame->ports[at].port == page.m_engine.Id();
            page.Takes(found ? &m_frame->ports[at] : nullptr, m_next);
        });
        for (size_t i = 0; i < made->port_count; ++i)
        {
            if (auto* page = m_context->PageOf(made->ports[i].port))
            {
                page->Takes(made->ports[i]);
            }
        }
        Raise();
        Walk([](Presenter& page) { page.Applies(); });
        if (std::exchange(m_repaints, false))
        {
            m_renderer->Repaint();
        }
        return true;
    }

    void WindowPart::Fail(LoomStatus status)
    {
        auto error = loom_error();
        std::string why(error.data, error.size);
        m_next = INFINITY;
        Stop();
        Walk([&](Presenter& page) { page.Fails(status, { why.data(), why.size() }); });
    }
}
