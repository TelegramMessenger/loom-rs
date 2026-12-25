#include "Devices.h"

#include "Materials.h"

#include <chrono>
#include <vector>

namespace loom
{
    namespace
    {
        constexpr std::chrono::milliseconds Retries{ 500 };

        std::vector<std::weak_ptr<Devices>>& Known()
        {
            static thread_local std::vector<std::weak_ptr<Devices>> known;
            return known;
        }
    }

    std::shared_ptr<Devices> Devices::For(winrt::UIComposition::Compositor const& compositor)
    {
        auto& known = Known();
        std::erase_if(known, [](auto const& one) { return one.expired(); });
        for (auto const& one : known)
        {
            if (auto devices = one.lock(); devices && devices->m_compositor == compositor)
            {
                return devices;
            }
        }
        auto made = std::make_shared<Devices>(compositor);
        made->Begin();
        known.push_back(made);
        return made;
    }

    Devices::Devices(winrt::UIComposition::Compositor const& compositor) :
        m_compositor(compositor), m_graphics(Graphics::Create(compositor))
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
                    here->Replace();
                }
            });
        };
        winrt::check_bool(RegisterWaitForSingleObject(&m_wait, m_graphics->removed.get(), removed, m_watch.get(), INFINITE, WT_EXECUTEDEFAULT));
        m_kept_until_the_thread_ends = shared_from_this();
    }

    void Devices::Replace()
    {
        if (m_again)
        {
            m_again.Stop();
        }
        if (!m_graphics->Lost())
        {
            return;
        }
        auto now = std::chrono::steady_clock::now();
        if (now - m_tried >= Retries)
        {
            m_tried = now;
            if (m_graphics->Replace())
            {
                return;
            }
        }
        if (!m_again)
        {
            m_again = m_watch->queue.CreateTimer();
            m_again.Interval(Retries);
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
