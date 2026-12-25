#pragma once

#include "XamlFlavor.h"

#include "Renderer.h"

#include <chrono>
#include <memory>

namespace loom
{
    class MaterialKit;

    class Devices : public std::enable_shared_from_this<Devices>
    {
    public:
        static std::shared_ptr<Devices> For(winrt::UIComposition::Compositor const& compositor);

        explicit Devices(winrt::UIComposition::Compositor const& compositor);
        ~Devices();

        Devices(Devices const&) = delete;
        Devices& operator=(Devices const&) = delete;

        std::shared_ptr<Graphics> const& Shared() const
        {
            return m_graphics;
        }

        std::shared_ptr<MaterialKit> const& Materials();

    private:
        struct Watch
        {
            winrt::UIDispatching::DispatcherQueue queue{ nullptr };
            std::weak_ptr<Devices> devices;
        };

        void Begin();
        void Replace();

        winrt::UIComposition::Compositor m_compositor;
        std::shared_ptr<Graphics> m_graphics;
        std::shared_ptr<MaterialKit> m_materials;
        std::unique_ptr<Watch> m_watch;
        HANDLE m_wait = nullptr;
        std::chrono::steady_clock::time_point m_tried{};
        winrt::UIDispatching::DispatcherQueueTimer m_again{ nullptr };
        winrt::event_token m_ticks{};
        std::shared_ptr<Devices> m_kept_until_the_thread_ends;
        winrt::event_token m_ends{};
    };
}
