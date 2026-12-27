#pragma once

#include "XamlFlavor.h"

#include "Engine.h"
#include "loom.h"

#include <cstdint>
#include <deque>
#include <memory>
#include <string_view>
#include <unordered_map>

namespace loom
{
    class Presenter;
    struct EntryPeer;

    struct Said
    {
        LoomId item = 0;
        uint32_t part = LOOM_NO_INDEX;

        bool operator==(Said const&) const = default;
    };

    struct SaidHash
    {
        size_t operator()(Said const& said) const noexcept
        {
            return std::hash<uint64_t>()(said.item * 0x9e3779b97f4a7c15ull ^ said.part);
        }
    };

    class Speech : public std::enable_shared_from_this<Speech>
    {
    public:
        explicit Speech(Presenter& presenter);
        ~Speech();

        Speech(Speech const&) = delete;
        Speech& operator=(Speech const&) = delete;

        winrt::UIControls::UserControl MakeKeys();
        winrt::UIPeers::AutomationPeer MakePage(winrt::UIXaml::FrameworkElement const& host);
        winrt::UIPeers::AutomationPeer Page();

        void Open(bool reader);
        void Opened();
        void Close();
        void Detach();
        void Forget();
        void Heard(PortUpdate const& update);
        void Have(bool has);
        void Editing(LoomId item);
        bool Menu();
        bool Menu(winrt::Windows::Foundation::IInspectable const& element);

        bool On() const
        {
            return m_on;
        }

        void Start();
        void Resume();
        bool Live(uint64_t generation) const;
        uint64_t Generation() const
        {
            return m_generation;
        }

        uint32_t Find(Said said, uint32_t hint);
        LoomSpoken const* Entry(uint32_t index) const;
        uint32_t Count() const;
        size_t Spoken(LoomSpoken const*& spoken, LoomId& focused, uint32_t& focused_part) const;
        uint32_t Top(uint32_t index) const;
        winrt::Windows::Foundation::IInspectable Child(uint32_t index);
        winrt::Windows::Foundation::IInspectable Parent(uint32_t index);
        winrt::Windows::Foundation::Collections::IVector<winrt::UIPeers::AutomationPeer> Children(uint32_t index);
        winrt::Windows::Foundation::IInspectable Navigate(uint32_t index, winrt::UIPeers::AutomationNavigationDirection direction);
        winrt::Windows::Foundation::Rect Bounds(uint32_t index);
        winrt::Windows::Foundation::Point Clickable(uint32_t index);
        bool Visible(uint32_t index, LoomRect& shown);
        bool Offscreen(uint32_t index);
        std::string_view NameOf(uint32_t index);
        winrt::hstring FirstLabel();
        winrt::hstring SwitchType();
        bool Focused(Said said);
        winrt::Windows::Foundation::IInspectable FocusedPeer();
        winrt::Windows::Foundation::IInspectable At(winrt::Windows::Foundation::Point point);

        void Do(uint32_t index, LoomSpokenAction action, uint32_t which);
        void Focus(uint32_t index);
        void Set(uint32_t index, double value);
        bool Actions(uint32_t index);

    private:
        bool Begin();
        void Index();
        void Items();
        uint32_t ItemOf(LoomId id);
        bool Corners(LoomId id, LoomPoint (&corners)[4]) const;
        winrt::Windows::Foundation::Rect Client(LoomPoint corners[4]) const;
        winrt::Windows::Foundation::IInspectable Guest(uint32_t index);
        winrt::UIPeers::AutomationPeer PageNow() const;
        void Rename(uint32_t index);
        void Bury(winrt::com_ptr<EntryPeer> peer);
        uint32_t Target();
        bool Offers(uint32_t index);

        Presenter* m_presenter;
        PortUpdate const* m_update = nullptr;
        bool m_open = false;
        bool m_on = false;
        uint64_t m_generation = 1;
        winrt::weak_ref<winrt::UIPeers::AutomationPeer> m_page;
        std::unordered_map<Said, winrt::com_ptr<EntryPeer>, SaidHash> m_peers;
        static constexpr size_t Buried = 64;
        std::deque<winrt::com_ptr<EntryPeer>> m_buried;
        std::unordered_map<LoomId, winrt::UIPeers::AutomationPeer> m_held;
        std::unordered_map<Said, uint32_t, SaidHash> m_index;
        std::unordered_map<LoomId, uint32_t> m_first;
        std::unordered_map<LoomId, uint32_t> m_items;
        bool m_indexed = false;
        bool m_itemized = false;
        Said m_told{};
        bool m_fresh = false;
        bool m_late = false;
        winrt::hstring m_switch;
        bool m_switched = false;
        winrt::UIControls::MenuFlyout m_menu{ nullptr };
    };
}
