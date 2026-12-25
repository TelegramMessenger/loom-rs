#pragma once

#include "Overlay.h"
#include "loom_presenter.h"

#include <functional>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

namespace loom
{
    class Contents
    {
    public:
        struct Calls
        {
            std::function<void(LoomId id, bool has)> focused;
            std::function<void()> yields;
        };

        Contents(winrt::UIControls::Canvas const& root, Overlay& overlay, Renderer& renderer, LoomPresenterApp const& owner, Calls calls);
        ~Contents();

        Contents(Contents const&) = delete;
        Contents& operator=(Contents const&) = delete;

        void Apply(LoomUpdate const& update, std::vector<uint32_t> const& items);
        void Watch(double width, double height, bool shown);

        bool Any() const
        {
            return !m_contents.empty();
        }

        bool Has(LoomId id) const;
        bool HasElement(LoomId id) const;
        winrt::UIXaml::FrameworkElement ElementOf(LoomId id) const;
        bool Focus(LoomId id, bool last);
        bool Owns(winrt::Windows::Foundation::IInspectable const& element) const;
        LoomId Around(winrt::Windows::Foundation::IInspectable const& element) const;
        bool Keeps(LoomId id, bool back) const;

    private:
        struct Content
        {
            LoomId id = 0;
            std::string name;
            Guest guest;
            winrt::UIComposition::Visual visual{ nullptr };
            winrt::UIXaml::UIElement::GotFocus_revoker got;
            winrt::UIXaml::UIElement::LostFocus_revoker lost;
            bool made = false;
            bool takes_focus = false;
            bool plays = false;
            uint32_t list = LOOM_NO_INDEX;
            LoomRect place{};
            uint64_t stamp = 0;
        };

        struct List
        {
            uint32_t index = 0;
            uint32_t around = LOOM_NO_INDEX;
            LoomId id = 0;
            LoomRect place{};
            bool across = false;
            double at = 0;
        };

        std::unique_ptr<Content> Make(LoomItem const& item, std::string name);
        void Drop(Content& content);
        uint32_t Around(LoomUpdate const& update, uint32_t index, LoomRect& place);

        winrt::UIControls::Canvas m_root;
        Overlay& m_overlay;
        Renderer& m_renderer;
        LoomPresenterApp m_owner;
        Calls m_calls;
        std::unordered_map<LoomId, std::unique_ptr<Content>> m_contents;
        std::vector<List> m_lists;
        uint64_t m_stamp = 0;
    };
}
