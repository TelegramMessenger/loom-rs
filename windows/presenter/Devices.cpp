#include "Devices.h"

#include "Materials.h"

#include <chrono>
#include <vector>

namespace loom
{
    namespace
    {
        constexpr std::chrono::seconds Lingers{ 30 };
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
                devices->Drop();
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
        if (m_leaves)
        {
            m_leaves.Stop();
            m_leaves.Tick(m_left);
        }
        if (m_ends)
        {
            m_watch->queue.ShutdownStarting(m_ends);
        }
    }

    std::shared_ptr<AcrylicKit> const& Devices::Acrylic()
    {
        if (!m_acrylic)
        {
            m_acrylic = std::make_shared<AcrylicKit>(m_compositor, m_graphics);
        }
        return m_acrylic;
    }

    void Devices::Release(std::shared_ptr<Devices> devices)
    {
        if (devices && devices.use_count() == 1)
        {
            auto& here = *devices;
            here.m_kept = std::move(devices);
            here.m_leaves.Start();
        }
    }

    void Devices::Drop()
    {
        m_leaves.Stop();
        m_kept.reset();
    }

    void Devices::Begin()
    {
        m_watch = std::make_unique<Watch>();
        m_watch->queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread();
        m_watch->devices = weak_from_this();
        m_leaves = m_watch->queue.CreateTimer();
        m_leaves.Interval(Lingers);
        m_leaves.IsRepeating(false);
        auto drop = [devices = weak_from_this()](auto const&, auto const&) {
            if (auto here = devices.lock())
            {
                here->Drop();
            }
        };
        m_left = m_leaves.Tick(drop);
        m_ends = m_watch->queue.ShutdownStarting(drop);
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
    }

    void Devices::Replace()
    {
        if (m_again)
        {
            m_again.Stop();
        }
        if (!m_graphics->Lost() || m_graphics->Replace())
        {
            return;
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
