#include "Devices.h"

#include "Materials.h"

#include <algorithm>
#include <chrono>
#include <vector>

namespace loom
{
    namespace
    {
        constexpr std::chrono::milliseconds UntilTheDriverIsBack{ 500 };

        std::vector<std::weak_ptr<Devices>>& Known()
        {
            static thread_local std::vector<std::weak_ptr<Devices>> known;
            return known;
        }

        std::shared_ptr<Graphics> GraphicsFor(winrt::UIComposition::Compositor const& compositor, std::shared_ptr<Devices::Given> const& given)
        {
            auto device = given ? (*given)(compositor) : nullptr;
            return device ? Graphics::On(device, compositor) : Graphics::Create(compositor);
        }
    }

    std::shared_ptr<Devices> Devices::For(winrt::UIComposition::Compositor const& compositor, std::shared_ptr<Given> const& given)
    {
        auto& known = Known();
        std::erase_if(known, [](auto const& one) { return one.expired(); });
        for (auto const& one : known)
        {
            if (auto devices = one.lock(); devices && devices->m_compositor == compositor)
            {
                devices->Join(given);
                return devices;
            }
        }
        auto made = std::make_shared<Devices>(compositor, given);
        made->Begin();
        known.push_back(made);
        return made;
    }

    Devices::Devices(winrt::UIComposition::Compositor const& compositor, std::shared_ptr<Given> const& given) :
        m_compositor(compositor), m_given{ given }, m_graphics(GraphicsFor(compositor, given))
    {
    }

    Devices::~Devices()
    {
        if (m_wait)
        {
            UnregisterWaitEx(m_wait, INVALID_HANDLE_VALUE);
        }
        if (m_again)
        {
            m_again.Stop();
            m_again.Tick(m_ticks);
        }
        if (m_ends)
        {
            m_watch->queue.ShutdownStarting(m_ends);
        }
    }

    std::shared_ptr<MaterialKit> const& Devices::Materials()
    {
        if (!m_materials)
        {
            m_materials = std::make_shared<MaterialKit>(m_compositor, m_graphics);
        }
        return m_materials;
    }

    void Devices::Begin()
    {
        m_watch = std::make_unique<Watch>();
        m_watch->queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread();
        m_watch->devices = weak_from_this();
        m_ends = m_watch->queue.ShutdownStarting([devices = weak_from_this()](auto const&, auto const&) {
            if (auto here = devices.lock())
            {
                here->m_kept_until_the_thread_ends.reset();
            }
        });
        auto removed = [](void* context, BOOLEAN) {
            auto const& watch = *static_cast<Watch*>(context);
            watch.queue.TryEnqueue([devices = watch.devices] {
                if (auto here = devices.lock())
                {
                    here->Later();
                }
            });
        };
        winrt::check_bool(RegisterWaitForSingleObject(&m_wait, m_graphics->removed.get(), removed, m_watch.get(), INFINITE, WT_EXECUTEDEFAULT));
        m_kept_until_the_thread_ends = shared_from_this();
    }

    void Devices::Replace()
    {
        if (!m_graphics->Lost())
        {
            return;
        }
        auto given = m_graphics->given ? Asked() : nullptr;
        if (given)
        {
            (*given)(m_compositor);
        }
        if (!m_graphics->Replace() && (given || !m_graphics->given))
        {
            Later();
        }
    }

    void Devices::Join(std::shared_ptr<Given> const& given)
    {
        if (given && std::none_of(m_given.begin(), m_given.end(), [&](auto const& one) { return one.lock() == given; }))
        {
            m_given.push_back(given);
        }
        if (m_graphics->given && m_graphics->Lost())
        {
            Later();
        }
    }

    std::shared_ptr<Devices::Given> Devices::Asked()
    {
        std::erase_if(m_given, [](auto const& one) { return one.expired(); });
        return m_given.empty() ? nullptr : m_given.front().lock();
    }

    void Devices::Later()
    {
        if (!m_again)
        {
            m_again = m_watch->queue.CreateTimer();
            m_again.Interval(UntilTheDriverIsBack);
            m_again.IsRepeating(false);
            m_ticks = m_again.Tick([devices = weak_from_this()](auto const&, auto const&) {
                if (auto here = devices.lock())
                {
                    here->Replace();
                }
            });
        }
        m_again.Start();
    }
}
