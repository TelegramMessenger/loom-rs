#pragma once

#include "XamlFlavor.h"

#include "Engine.h"
#include "loom_presenter.h"

#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace loom
{
    struct Placement
    {
        double top = 0;
        double height = 0;
        uint32_t first = 0;
    };

    class Presenter;
    class WindowPart;

    Placement Place(uint32_t count, int64_t chosen, double row, double edge, double most, double box_top, double box_height, double window);

    struct Watch
    {
        winrt::UIComposition::CompositionScopedBatch batch{ nullptr };
        winrt::event_token token{};

        void Stop()
        {
            if (batch)
            {
                batch.Completed(token);
                batch = nullptr;
            }
        }
    };

    class Choices
    {
    public:
        using Chosen = std::function<void(LoomId item, int64_t index, bool focus)>;

        Choices(std::shared_ptr<WindowPart> const& window, Chosen chosen);
        ~Choices();

        Choices(Choices const&) = delete;
        Choices& operator=(Choices const&) = delete;

        void Open(winrt::UIXaml::FrameworkElement const& host, LoomEnvironment const& environment, LoomId item,
            std::vector<std::string> const& titles, int64_t chosen, LoomRect box, bool ring);
        void Close();

        bool IsOpen() const
        {
            return bool(m_port);
        }

        LoomPresenter* Shown() const
        {
            return m_port ? reinterpret_cast<LoomPresenter*>(m_presenter) : nullptr;
        }

    private:
        static void Heard(void* context, LoomEvent const* event);
        void Sized();
        void Reveal(double top, double height);
        void Lift();
        void Fold();
        void Ended();
        void Finish(int64_t index, bool focus);
        void Release();

        std::weak_ptr<WindowPart> m_window;
        Chosen m_chosen;
        LoomPage* m_page = nullptr;
        Presenter* m_presenter = nullptr;
        EnginePort m_port;
        winrt::UIXaml::FrameworkElement m_element{ nullptr };
        winrt::UIControls::Border m_frame{ nullptr };
        winrt::UIComposition::CompositionPropertySet m_band{ nullptr };
        winrt::UIComposition::InsetClip m_clip{ nullptr };
        Watch m_revealed;
        Watch m_folded;
        winrt::UIXaml::Controls::Primitives::Popup m_popup{ nullptr };
        winrt::UIXaml::FrameworkElement::SizeChanged_revoker m_sized;
        winrt::UIXaml::Controls::Primitives::Popup::Closed_revoker m_closed;
        LoomId m_item = 0;
        uint32_t m_count = 0;
        int64_t m_index = -1;
        LoomRect m_box{};
        bool m_right_to_left = false;
        double m_center = 0;
        double m_height = 0;
        bool m_placed = false;
        bool m_folding = false;
        bool m_ring = false;
    };
}
