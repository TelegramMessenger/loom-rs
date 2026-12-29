#pragma once

#include "Renderer.h"

#include <functional>
#include <memory>
#include <vector>

namespace loom
{
    class MaterialKit;

    class Devices : public std::enable_shared_from_this<Devices>
    {
    public:
        using Given = std::function<winrt::UIComposition::CompositionGraphicsDevice(winrt::UIComposition::Compositor const&)>;

        static std::shared_ptr<Devices> For(winrt::UIComposition::Compositor const& compositor, std::shared_ptr<Given> const& given = nullptr);

        Devices(winrt::UIComposition::Compositor const& compositor, std::shared_ptr<Given> const& given);
        ~Devices();

        Devices(Devices const&) = delete;
        Devices& operator=(Devices const&) = delete;

        std::shared_ptr<Graphics> const& Shared() const
        {
            return m_graphics;
        }

        std::shared_ptr<MaterialKit> const& Materials();

        bool Waits() const
        {
            return m_again && m_again.IsRunning();
        }

    private:
        struct Watch
        {
            winrt::UIDispatching::DispatcherQueue queue{ nullptr };
            std::weak_ptr<Devices> devices;
        };

        void Begin();
        void Replace();
        void Later();
        void Join(std::shared_ptr<Given> const& given);
        std::shared_ptr<Given> Asked();

        winrt::UIComposition::Compositor m_compositor;
        std::vector<std::weak_ptr<Given>> m_given;
        std::shared_ptr<Graphics> m_graphics;
        std::shared_ptr<MaterialKit> m_materials;
        std::unique_ptr<Watch> m_watch;
        HANDLE m_wait = nullptr;
        winrt::UIDispatching::DispatcherQueueTimer m_again{ nullptr };
        winrt::event_token m_ticks{};
        std::shared_ptr<Devices> m_kept_until_the_thread_ends;
        winrt::event_token m_ends{};
    };
}
