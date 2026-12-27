#include "Speech.h"

#include "Presenter.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <limits>
#include <string>
#include <vector>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIPeers;
    using namespace winrt::UIProvider;
    using winrt::UIAutomation::AutomationElementIdentifiers;
    using winrt::UIAutomation::AutomationProperties;
    using winrt::Windows::Foundation::IInspectable;
    using winrt::Windows::Foundation::Point;
    using winrt::Windows::Foundation::Rect;
    using winrt::Windows::Foundation::Collections::IVector;

    namespace
    {
        constexpr winrt::hresult ElementNotAvailable{ static_cast<int32_t>(0x80040201) };
        constexpr winrt::hresult NotEnabled{ static_cast<int32_t>(0x80040200) };
        constexpr winrt::hresult InvalidOperation{ static_cast<int32_t>(0x80131509) };

        double Now()
        {
            LARGE_INTEGER counter, frequency;
            QueryPerformanceCounter(&counter);
            QueryPerformanceFrequency(&frequency);
            return double(counter.QuadPart) / double(frequency.QuadPart);
        }

        winrt::hstring Wide(LoomString text)
        {
            return text.size ? winrt::to_hstring(std::string_view(text.data, text.size)) : winrt::hstring();
        }

        [[noreturn]] void Vanish()
        {
            throw winrt::hresult_error(ElementNotAvailable);
        }

        winrt::UIAutomation::ToggleState Toggled(LoomSpokenFlags flags)
        {
            using State = winrt::UIAutomation::ToggleState;
            return flags & LOOM_SPOKEN_MIXED ? State::Indeterminate : flags & LOOM_SPOKEN_ON ? State::On : State::Off;
        }

        int32_t Cap(uint64_t value)
        {
            return value ? int32_t(std::min<uint64_t>(value, uint64_t(std::numeric_limits<int32_t>::max()))) : -1;
        }

        struct Span
        {
            double left = INFINITY;
            double top = INFINITY;
            double right = -INFINITY;
            double bottom = -INFINITY;

            explicit Span(LoomPoint const corners[4])
            {
                for (int i = 0; i < 4; ++i)
                {
                    left = std::min(left, corners[i].x);
                    top = std::min(top, corners[i].y);
                    right = std::max(right, corners[i].x);
                    bottom = std::max(bottom, corners[i].y);
                }
            }

            void Cut(Span const& by)
            {
                left = std::max(left, by.left);
                top = std::max(top, by.top);
                right = std::min(right, by.right);
                bottom = std::min(bottom, by.bottom);
            }

            bool Empty() const
            {
                return !(right > left && bottom > top);
            }
        };
    }

    using EntryBase = AutomationPeerT<struct EntryPeer, IInvokeProvider, IToggleProvider, IValueProvider, ISelectionItemProvider, IScrollItemProvider>;

    struct EntryPeer : EntryBase
    {
        EntryPeer(std::shared_ptr<Speech> speech, Said said, uint32_t index)
            : m_speech(std::move(speech)), m_said(said), m_index(index), m_generation(m_speech->Generation())
        {
            Remember(*m_speech->Entry(index));
        }

        void Remember(LoomSpoken const& spoken)
        {
            m_label = Wide(spoken.label);
            m_help = Wide(spoken.help);
            m_text = Wide(spoken.value_text);
            m_value = spoken.value;
        }

        void Gone()
        {
            m_gone = true;
        }

        uint32_t Index()
        {
            if (m_gone || !m_speech->Live(m_generation))
            {
                Vanish();
            }
            auto index = m_speech->Find(m_said, m_index);
            if (index == LOOM_NO_INDEX)
            {
                Vanish();
            }
            m_index = index;
            return index;
        }

        LoomSpoken const& Spoken()
        {
            return *m_speech->Entry(Index());
        }

        AutomationControlType GetAutomationControlTypeCore()
        {
            switch (Spoken().role)
            {
            case LOOM_ROLE_TEXT:
            case LOOM_ROLE_HEADING:
                return AutomationControlType::Text;
            case LOOM_ROLE_IMAGE:
            case LOOM_ROLE_CONTENT:
                return AutomationControlType::Image;
            case LOOM_ROLE_LINK:
                return AutomationControlType::Hyperlink;
            case LOOM_ROLE_BUTTON:
            case LOOM_ROLE_SWITCH:
                return AutomationControlType::Button;
            case LOOM_ROLE_CHECK_BOX:
                return AutomationControlType::CheckBox;
            case LOOM_ROLE_RADIO_BUTTON:
                return AutomationControlType::RadioButton;
            case LOOM_ROLE_SLIDER:
                return AutomationControlType::Slider;
            case LOOM_ROLE_PROGRESS:
                return AutomationControlType::ProgressBar;
            case LOOM_ROLE_TAB:
                return AutomationControlType::TabItem;
            case LOOM_ROLE_LIST:
                return AutomationControlType::List;
            case LOOM_ROLE_ROW:
                return AutomationControlType::ListItem;
            case LOOM_ROLE_FIELD:
                return AutomationControlType::Edit;
            case LOOM_ROLE_COMBO_BOX:
                return AutomationControlType::ComboBox;
            default:
                return AutomationControlType::Group;
            }
        }

        winrt::hstring GetLocalizedControlTypeCore()
        {
            if (Spoken().role == LOOM_ROLE_SWITCH)
            {
                if (auto name = m_speech->SwitchType(); !name.empty())
                {
                    return name;
                }
            }
            return EntryBase::GetLocalizedControlTypeCore();
        }

        winrt::hstring GetNameCore()
        {
            return Wide(Spoken().label);
        }

        winrt::hstring GetHelpTextCore()
        {
            return Wide(Spoken().help);
        }

        winrt::hstring GetAutomationIdCore()
        {
            return winrt::to_hstring(m_speech->NameOf(Index()));
        }

        Rect GetBoundingRectangleCore()
        {
            return m_speech->Bounds(Index());
        }

        Point GetClickablePointCore()
        {
            return m_speech->Clickable(Index());
        }

        bool IsOffscreenCore()
        {
            return m_speech->Offscreen(Index());
        }

        bool IsEnabledCore()
        {
            return !(Spoken().flags & LOOM_SPOKEN_DISABLED);
        }

        bool IsKeyboardFocusableCore()
        {
            return Spoken().flags & LOOM_SPOKEN_FOCUSABLE;
        }

        bool HasKeyboardFocusCore()
        {
            Index();
            return m_speech->Focused(m_said);
        }

        bool IsControlElementCore()
        {
            return true;
        }

        bool IsContentElementCore()
        {
            return true;
        }

        IVector<AutomationPeer> GetChildrenCore()
        {
            return m_speech->Children(Index());
        }

        IInspectable NavigateCore(AutomationNavigationDirection direction)
        {
            return m_speech->Navigate(Index(), direction);
        }

        IInspectable GetFocusedElementCore()
        {
            return m_speech->FocusedPeer();
        }

        int32_t GetPositionInSetCore()
        {
            return Cap(Spoken().place);
        }

        int32_t GetSizeOfSetCore()
        {
            return Cap(Spoken().places);
        }

        AutomationHeadingLevel GetHeadingLevelCore()
        {
            return Spoken().role == LOOM_ROLE_HEADING ? AutomationHeadingLevel::Level2 : AutomationHeadingLevel::None;
        }

        AutomationOrientation GetOrientationCore()
        {
            auto role = Spoken().role;
            return role == LOOM_ROLE_SLIDER || role == LOOM_ROLE_PROGRESS ? AutomationOrientation::Horizontal : AutomationOrientation::None;
        }

        IInspectable GetPatternCore(PatternInterface pattern);

        void SetFocusCore()
        {
            m_speech->Focus(Index());
        }

        void ShowContextMenuCore()
        {
            auto index = Index();
            if (Spoken().flags & LOOM_SPOKEN_MENU)
            {
                m_speech->Do(index, LOOM_DO_MENU, 0);
            }
            else
            {
                m_speech->Actions(index);
            }
        }

        void Invoke()
        {
            m_speech->Do(Index(), LOOM_DO_PRESS, 0);
        }

        winrt::UIAutomation::ToggleState ToggleState()
        {
            return Toggled(Spoken().flags);
        }

        void Toggle()
        {
            m_speech->Do(Index(), LOOM_DO_PRESS, 0);
        }

        bool IsReadOnly()
        {
            Index();
            return true;
        }

        winrt::hstring Value()
        {
            return Wide(Spoken().value_text);
        }

        void SetValue(winrt::hstring const&)
        {
            Index();
            throw winrt::hresult_access_denied();
        }

        bool IsSelected()
        {
            return Spoken().flags & LOOM_SPOKEN_SELECTED;
        }

        IRawElementProviderSimple SelectionContainer()
        {
            Index();
            return nullptr;
        }

        void Select()
        {
            if (!IsSelected())
            {
                m_speech->Do(m_index, LOOM_DO_PRESS, 0);
            }
        }

        void AddToSelection()
        {
            Select();
        }

        void RemoveFromSelection()
        {
            if (IsSelected())
            {
                throw winrt::hresult_error(InvalidOperation);
            }
        }

        void ScrollIntoView()
        {
            m_speech->Do(Index(), LOOM_DO_SHOW, 0);
        }

        void Changed(LoomSpokenChange const& change, LoomSpoken const& spoken)
        {
            using namespace winrt::UIAutomation;
            if (change.what & LOOM_SPOKEN_CHANGE_ADDED)
            {
                return;
            }
            auto tell = [&](winrt::UIAutomation::AutomationProperty const& property, auto was, auto now) {
                RaisePropertyChangedEvent(property, winrt::box_value(was), winrt::box_value(now));
            };
            if (change.what & LOOM_SPOKEN_CHANGE_NAME)
            {
                auto label = Wide(spoken.label);
                auto help = Wide(spoken.help);
                if (label != m_label)
                {
                    tell(AutomationElementIdentifiers::NameProperty(), std::exchange(m_label, label), label);
                }
                if (help != m_help)
                {
                    tell(AutomationElementIdentifiers::HelpTextProperty(), std::exchange(m_help, help), help);
                }
            }
            if (change.what & LOOM_SPOKEN_CHANGE_VALUE)
            {
                if (spoken.flags & LOOM_SPOKEN_HAS_VALUE)
                {
                    tell(RangeValuePatternIdentifiers::ValueProperty(), std::exchange(m_value, spoken.value), spoken.value);
                }
                else
                {
                    auto text = Wide(spoken.value_text);
                    tell(ValuePatternIdentifiers::ValueProperty(), std::exchange(m_text, text), text);
                }
            }
            if (change.what & LOOM_SPOKEN_CHANGE_STATE)
            {
                auto flags = spoken.flags;
                auto now = [&](uint32_t flag) { return (flags & flag) != 0; };
                if (change.flags & (LOOM_SPOKEN_ON | LOOM_SPOKEN_MIXED))
                {
                    tell(TogglePatternIdentifiers::ToggleStateProperty(), Toggled(flags ^ change.flags), Toggled(flags));
                }
                if (change.flags & LOOM_SPOKEN_SELECTED)
                {
                    tell(SelectionItemPatternIdentifiers::IsSelectedProperty(), !now(LOOM_SPOKEN_SELECTED), now(LOOM_SPOKEN_SELECTED));
                }
                if (change.flags & LOOM_SPOKEN_DISABLED)
                {
                    tell(AutomationElementIdentifiers::IsEnabledProperty(), now(LOOM_SPOKEN_DISABLED), !now(LOOM_SPOKEN_DISABLED));
                }
                if (change.flags & LOOM_SPOKEN_FOCUSABLE)
                {
                    tell(AutomationElementIdentifiers::IsKeyboardFocusableProperty(), !now(LOOM_SPOKEN_FOCUSABLE), now(LOOM_SPOKEN_FOCUSABLE));
                }
            }
            if (change.what & LOOM_SPOKEN_CHANGE_CHILDREN)
            {
                RaiseStructureChangedEvent(AutomationStructureChangeType::ChildrenInvalidated, nullptr);
            }
        }

        std::shared_ptr<Speech> m_speech;
        Said m_said;
        uint32_t m_index;
        uint64_t m_generation;
        bool m_gone = false;
        Said m_parent{ 0, 0 };
        winrt::hstring m_label;
        winrt::hstring m_help;
        winrt::hstring m_text;
        double m_value = 0;
    };

    struct Range : winrt::implements<Range, IRangeValueProvider>
    {
        explicit Range(winrt::weak_ref<EntryPeer> peer) : m_peer(std::move(peer))
        {
        }

        winrt::com_ptr<EntryPeer> Peer() const
        {
            auto peer = m_peer.get();
            if (!peer)
            {
                Vanish();
            }
            return peer;
        }

        bool IsReadOnly()
        {
            auto const& spoken = Peer()->Spoken();
            return spoken.role != LOOM_ROLE_SLIDER || (spoken.flags & LOOM_SPOKEN_DISABLED);
        }

        double Value()
        {
            return Peer()->Spoken().value;
        }

        double Minimum()
        {
            return Peer()->Spoken().min;
        }

        double Maximum()
        {
            return Peer()->Spoken().max;
        }

        double SmallChange()
        {
            return Peer()->Spoken().step;
        }

        double LargeChange()
        {
            auto const& spoken = Peer()->Spoken();
            return std::max(spoken.step, (spoken.max - spoken.min) / 10);
        }

        void SetValue(double value)
        {
            if (IsReadOnly())
            {
                throw winrt::hresult_error(NotEnabled);
            }
            auto peer = Peer();
            peer->m_speech->Set(peer->Index(), value);
        }

        winrt::weak_ref<EntryPeer> m_peer;
    };

    IInspectable EntryPeer::GetPatternCore(PatternInterface pattern)
    {
        auto const& spoken = Spoken();
        auto flags = spoken.flags;
        switch (pattern)
        {
        case PatternInterface::Invoke:
            if ((flags & LOOM_SPOKEN_PRESS) && !(flags & (LOOM_SPOKEN_TOGGLE | LOOM_SPOKEN_SELECTABLE)))
            {
                return static_cast<IInvokeProvider>(*this);
            }
            break;
        case PatternInterface::Toggle:
            if (flags & LOOM_SPOKEN_TOGGLE)
            {
                return static_cast<IToggleProvider>(*this);
            }
            break;
        case PatternInterface::SelectionItem:
            if (flags & LOOM_SPOKEN_SELECTABLE)
            {
                return static_cast<ISelectionItemProvider>(*this);
            }
            break;
        case PatternInterface::RangeValue:
            if (flags & LOOM_SPOKEN_HAS_VALUE)
            {
                return winrt::make<Range>(get_weak());
            }
            break;
        case PatternInterface::Value:
            if (!(flags & LOOM_SPOKEN_HAS_VALUE) && spoken.value_text.size)
            {
                return static_cast<IValueProvider>(*this);
            }
            break;
        case PatternInterface::ScrollItem:
            return static_cast<IScrollItemProvider>(*this);
        default:
            break;
        }
        return nullptr;
    }

    struct HolderPeer : FrameworkElementAutomationPeerT<HolderPeer>
    {
        explicit HolderPeer(FrameworkElement const& element)
            : FrameworkElementAutomationPeerT<HolderPeer>(element)
        {
        }

        AutomationControlType GetAutomationControlTypeCore()
        {
            return AutomationControlType::Group;
        }

        bool IsControlElementCore()
        {
            return false;
        }

        bool IsContentElementCore()
        {
            return false;
        }
    };

    struct PagePeer : FrameworkElementAutomationPeerT<PagePeer>
    {
        PagePeer(FrameworkElement const& host, std::shared_ptr<Speech> speech)
            : FrameworkElementAutomationPeerT<PagePeer>(host), m_speech(std::move(speech))
        {
        }

        AutomationControlType GetAutomationControlTypeCore()
        {
            return AutomationControlType::Group;
        }

        winrt::hstring GetClassNameCore()
        {
            return L"LoomPage";
        }

        winrt::hstring GetNameCore()
        {
            auto name = FrameworkElementAutomationPeerT<PagePeer>::GetNameCore();
            return name.empty() ? m_speech->FirstLabel() : name;
        }

        IVector<AutomationPeer> GetChildrenCore()
        {
            m_speech->Start();
            return m_speech->Children(LOOM_NO_INDEX);
        }

        IInspectable GetFocusedElementCore()
        {
            m_speech->Start();
            return m_speech->FocusedPeer();
        }

        IInspectable GetElementFromPointCore(Point const& point)
        {
            m_speech->Start();
            if (auto found = m_speech->At(point))
            {
                return found;
            }
            AutomationPeer self = *this;
            return self;
        }

        std::shared_ptr<Speech> m_speech;
    };

    struct Keys : winrt::UIControls::UserControlT<Keys>
    {
        explicit Keys(std::weak_ptr<Speech> speech) : m_speech(std::move(speech))
        {
        }

        winrt::hstring GetRuntimeClassName() const
        {
            return winrt::hstring(winrt::name_of<winrt::UIControls::UserControl>());
        }

        AutomationPeer OnCreateAutomationPeer()
        {
            FrameworkElementAutomationPeer peer(*this);
            if (auto speech = m_speech.lock())
            {
                if (auto page = speech->Page())
                {
                    peer.EventsSource(page);
                }
            }
            return peer;
        }

        std::weak_ptr<Speech> m_speech;
    };

    Speech::Speech(Presenter& presenter) : m_presenter(&presenter)
    {
    }

    Speech::~Speech() = default;

    winrt::UIControls::UserControl Speech::MakeKeys()
    {
        auto keys = winrt::make_self<Keys>(weak_from_this());
        winrt::UIControls::UserControl control = *keys;
        return control;
    }

    AutomationPeer Speech::MakePage(FrameworkElement const& host)
    {
        auto page = winrt::make_self<PagePeer>(host, shared_from_this());
        AutomationPeer peer = *page;
        m_page = winrt::make_weak(peer);
        return peer;
    }

    AutomationPeer Speech::Page()
    {
        if (auto page = m_page.get())
        {
            return page;
        }
        return m_presenter ? FrameworkElementAutomationPeer::CreatePeerForElement(m_presenter->Host()) : nullptr;
    }

    AutomationPeer Speech::PageNow() const
    {
        return m_page.get();
    }

    void Speech::Open(bool reader)
    {
        ++m_generation;
        m_on = reader;
        m_update = nullptr;
        m_told = {};
        m_indexed = m_itemized = m_late = false;
    }

    void Speech::Opened()
    {
        m_open = true;
        if (auto page = PageNow(); page && AutomationPeer::ListenerExists(AutomationEvents::StructureChanged))
        {
            page.RaiseStructureChangedEvent(AutomationStructureChangeType::ChildrenInvalidated, nullptr);
        }
    }

    void Speech::Close()
    {
        m_open = false;
        ++m_generation;
        for (auto& [said, peer] : m_peers)
        {
            Bury(std::move(peer));
        }
        m_peers.clear();
        m_held.clear();
        m_index.clear();
        m_first.clear();
        m_items.clear();
        m_indexed = m_itemized = false;
        m_on = false;
        m_update = nullptr;
        m_told = {};
        if (m_menu)
        {
            m_menu.Hide();
            m_menu = nullptr;
        }
        if (auto page = PageNow(); page && AutomationPeer::ListenerExists(AutomationEvents::StructureChanged))
        {
            page.RaiseStructureChangedEvent(AutomationStructureChangeType::ChildrenInvalidated, nullptr);
        }
    }

    void Speech::Detach()
    {
        m_presenter = nullptr;
        Close();
        m_buried.clear();
    }

    void Speech::Bury(winrt::com_ptr<EntryPeer> peer)
    {
        peer->Gone();
        if (m_buried.size() == Buried)
        {
            m_buried.pop_front();
        }
        m_buried.push_back(std::move(peer));
    }

    void Speech::Forget()
    {
        m_update = nullptr;
    }

    bool Speech::Live(uint64_t generation) const
    {
        return m_presenter && m_presenter->m_engine && m_update && generation == m_generation;
    }

    void Speech::Start()
    {
        if (!m_open || !m_presenter || !m_presenter->m_engine || m_presenter->m_failed)
        {
            return;
        }
        auto& presenter = *m_presenter;
        if (m_on && (presenter.Works() || presenter.m_drawn))
        {
            m_fresh |= !m_update;
            return;
        }
        if (!m_on && (presenter.Works() || !Begin()))
        {
            m_late = true;
            presenter.Wake();
            return;
        }
        if (presenter.m_width == 0 || presenter.m_height == 0)
        {
            m_fresh = true;
            return;
        }
        if (presenter.Update())
        {
            presenter.Events();
        }
    }

    void Speech::Resume()
    {
        if (std::exchange(m_late, false) && !m_on)
        {
            m_fresh = Begin();
        }
    }

    bool Speech::Begin()
    {
        m_on = m_presenter->Window().Speak(*m_presenter);
        return m_on;
    }

    void Speech::Join()
    {
        m_on = m_fresh = true;
    }

    void Speech::Keep(PortUpdate const& update)
    {
        m_update = &update;
    }

    void Speech::Index()
    {
        if (m_indexed || !m_update)
        {
            return;
        }
        m_index.clear();
        m_first.clear();
        for (uint32_t i = 0; i < m_update->changed.spoken_count; ++i)
        {
            auto const& spoken = m_update->changed.spoken[i];
            m_index.emplace(Said{ spoken.item, spoken.part }, i);
            m_first.try_emplace(spoken.item, i);
        }
        m_indexed = true;
    }

    void Speech::Items()
    {
        if (m_itemized || !m_update)
        {
            return;
        }
        m_items.clear();
        loom::Items const items(*m_update);
        for (uint32_t i = 0; i < items.Count(); ++i)
        {
            m_items.emplace(items[i].id, i);
        }
        m_itemized = true;
    }

    uint32_t Speech::ItemOf(LoomId id)
    {
        Items();
        auto found = m_items.find(id);
        return found == m_items.end() ? LOOM_NO_INDEX : found->second;
    }

    uint32_t Speech::Find(Said said, uint32_t hint)
    {
        if (!m_update)
        {
            return LOOM_NO_INDEX;
        }
        if (hint < m_update->changed.spoken_count && m_update->changed.spoken[hint].item == said.item && m_update->changed.spoken[hint].part == said.part)
        {
            return hint;
        }
        Index();
        auto found = m_index.find(said);
        return found == m_index.end() ? LOOM_NO_INDEX : found->second;
    }

    LoomSpoken const* Speech::Entry(uint32_t index) const
    {
        return m_update && index < m_update->changed.spoken_count ? &m_update->changed.spoken[index] : nullptr;
    }

    uint32_t Speech::Count() const
    {
        return m_update ? uint32_t(m_update->changed.spoken_count) : 0;
    }

    size_t Speech::Spoken(LoomSpoken const*& spoken, LoomId& focused, uint32_t& focused_part) const
    {
        spoken = m_update ? m_update->changed.spoken : nullptr;
        focused = m_update ? m_update->frame.focused : 0;
        focused_part = m_update ? m_update->frame.focused_part : LOOM_NO_INDEX;
        return m_update && m_on ? m_update->changed.spoken_count : 0;
    }

    uint32_t Speech::Top(uint32_t index) const
    {
        return index == LOOM_NO_INDEX ? Count() : m_update->changed.spoken[index].end;
    }

    IInspectable Speech::Guest(uint32_t index)
    {
        auto const& spoken = m_update->changed.spoken[index];
        auto& presenter = *m_presenter;
        FrameworkElement element{ nullptr };
        if (presenter.m_contents)
        {
            element = presenter.m_contents->ElementOf(spoken.item);
        }
        if (!element && presenter.m_fields && spoken.role == LOOM_ROLE_FIELD)
        {
            element = presenter.m_fields->Box(spoken.item);
        }
        if (!element)
        {
            return nullptr;
        }
        auto peer = FrameworkElementAutomationPeer::CreatePeerForElement(element);
        if (!peer)
        {
            auto [held, made] = m_held.try_emplace(spoken.item, nullptr);
            if (made || held->second.as<FrameworkElementAutomationPeer>().Owner() != element)
            {
                held->second = winrt::make<HolderPeer>(element);
            }
            peer = held->second;
        }
        if (auto parent = Parent(index))
        {
            peer.SetParent(parent.as<AutomationPeer>());
        }
        return peer;
    }

    IInspectable Speech::Child(uint32_t index)
    {
        auto const& spoken = m_update->changed.spoken[index];
        if (spoken.role == LOOM_ROLE_FIELD || spoken.role == LOOM_ROLE_CONTENT)
        {
            if (auto guest = Guest(index))
            {
                return guest;
            }
            if (spoken.role == LOOM_ROLE_CONTENT && !spoken.label.size)
            {
                return nullptr;
            }
        }
        Said said{ spoken.item, spoken.part };
        winrt::com_ptr<EntryPeer> peer;
        if (auto found = m_peers.find(said); found != m_peers.end())
        {
            peer = found->second;
        }
        else
        {
            peer = winrt::make_self<EntryPeer>(shared_from_this(), said, index);
            m_peers.emplace(said, peer);
        }
        AutomationPeer made = *peer;
        Said up;
        if (spoken.parent != LOOM_NO_INDEX)
        {
            up = { m_update->changed.spoken[spoken.parent].item, m_update->changed.spoken[spoken.parent].part };
        }
        if (peer->m_parent != up)
        {
            if (auto parent = Parent(index))
            {
                made.SetParent(parent.as<AutomationPeer>());
                peer->m_parent = up;
            }
        }
        return made;
    }

    IInspectable Speech::Parent(uint32_t index)
    {
        auto parent = m_update->changed.spoken[index].parent;
        if (parent == LOOM_NO_INDEX)
        {
            return PageNow();
        }
        return Child(parent);
    }

    IVector<AutomationPeer> Speech::Children(uint32_t index)
    {
        std::vector<AutomationPeer> children;
        if (m_on && m_update)
        {
            for (uint32_t i = index == LOOM_NO_INDEX ? 0 : index + 1; i < Top(index); i = m_update->changed.spoken[i].end)
            {
                if (auto child = Child(i))
                {
                    children.push_back(child.as<AutomationPeer>());
                }
            }
        }
        return winrt::single_threaded_vector(std::move(children));
    }

    IInspectable Speech::Navigate(uint32_t index, AutomationNavigationDirection direction)
    {
        auto const* spoken = m_update->changed.spoken;
        auto parent = spoken[index].parent;
        auto first = parent == LOOM_NO_INDEX ? 0 : parent + 1;
        auto last = Top(parent);
        auto scan = [&](uint32_t from, uint32_t to, bool backwards) -> IInspectable {
            std::vector<uint32_t> found;
            for (auto i = from; i < to; i = spoken[i].end)
            {
                if (!backwards)
                {
                    if (auto child = Child(i))
                    {
                        return child;
                    }
                    continue;
                }
                found.push_back(i);
            }
            for (auto at = found.rbegin(); at != found.rend(); ++at)
            {
                if (auto child = Child(*at))
                {
                    return child;
                }
            }
            return nullptr;
        };
        switch (direction)
        {
        case AutomationNavigationDirection::Parent:
            return Parent(index);
        case AutomationNavigationDirection::FirstChild:
            return scan(index + 1, spoken[index].end, false);
        case AutomationNavigationDirection::LastChild:
            return scan(index + 1, spoken[index].end, true);
        case AutomationNavigationDirection::NextSibling:
            return scan(spoken[index].end, last, false);
        case AutomationNavigationDirection::PreviousSibling:
            return scan(first, index, true);
        default:
            return nullptr;
        }
    }

    bool Speech::Corners(LoomId id, LoomPoint (&corners)[4]) const
    {
        return m_presenter && m_presenter->m_engine && m_presenter->m_engine.Corners(Now(), id, corners);
    }

    Rect Speech::Client(LoomPoint corners[4]) const
    {
        try
        {
            auto host = m_presenter->Host();
            auto to = host.TransformToVisual(nullptr);
            double scale = m_presenter->ScaleNow();
            for (int i = 0; i < 4; ++i)
            {
                auto at = to.TransformPoint({ float(corners[i].x), float(corners[i].y) });
                corners[i] = { at.X * scale, at.Y * scale };
            }
            Span box(corners);
            double left = std::round(box.left), top = std::round(box.top);
            return { float(left), float(top), float(std::round(box.right) - left), float(std::round(box.bottom) - top) };
        }
        catch (...)
        {
            return {};
        }
    }

    Rect Speech::Bounds(uint32_t index)
    {
        LoomPoint corners[4];
        if (!Corners(m_update->changed.spoken[index].item, corners))
        {
            return {};
        }
        return Client(corners);
    }

    bool Speech::Visible(uint32_t index, LoomRect& shown)
    {
        LoomPoint corners[4];
        auto item = m_update->changed.spoken[index].item;
        loom::Items const items(*m_update);
        if (!items.Count() || !Corners(item, corners))
        {
            return false;
        }
        Span box(corners);
        LoomPoint around[4];
        if (Corners(items[0].id, around))
        {
            box.Cut(Span(around));
        }
        auto at = ItemOf(item);
        for (auto i = at == LOOM_NO_INDEX ? at : items.Parent(at); i != LOOM_NO_INDEX && !box.Empty(); i = items.Parent(i))
        {
            if (items[i].kind == LOOM_ITEM_SCROLL && Corners(items[i].id, around))
            {
                box.Cut(Span(around));
            }
        }
        shown = { box.left, box.top, box.right - box.left, box.bottom - box.top };
        return !box.Empty();
    }

    Point Speech::Clickable(uint32_t index)
    {
        LoomRect shown;
        if (!Visible(index, shown))
        {
            auto bounds = Bounds(index);
            return { bounds.X + bounds.Width / 2, bounds.Y + bounds.Height / 2 };
        }
        LoomPoint middle[4];
        for (auto& corner : middle)
        {
            corner = { shown.x + shown.width / 2, shown.y + shown.height / 2 };
        }
        auto at = Client(middle);
        return { at.X, at.Y };
    }

    bool Speech::Offscreen(uint32_t index)
    {
        LoomRect shown;
        if (!Visible(index, shown))
        {
            return true;
        }
        auto page = PageNow();
        return page && page.IsOffscreen();
    }

    std::string_view Speech::NameOf(uint32_t index)
    {
        auto at = ItemOf(m_update->changed.spoken[index].item);
        if (at == LOOM_NO_INDEX)
        {
            return {};
        }
        auto const& name = loom::Items(*m_update)[at].name;
        return { name.data, name.size };
    }

    winrt::hstring Speech::FirstLabel()
    {
        Start();
        for (uint32_t i = 0; i < Count(); ++i)
        {
            if (m_update->changed.spoken[i].label.size)
            {
                return Wide(m_update->changed.spoken[i].label);
            }
        }
        return {};
    }

    winrt::hstring Speech::SwitchType()
    {
        if (!std::exchange(m_switched, true))
        {
            try
            {
                m_switch = ToggleSwitchAutomationPeer(winrt::UIControls::ToggleSwitch()).GetLocalizedControlType();
            }
            catch (...)
            {
            }
        }
        return m_switch;
    }

    uint32_t Speech::Target()
    {
        auto& presenter = *m_presenter;
        if (!m_update || !m_update->frame.focused || !presenter.m_keyboard || !presenter.m_keyboard->Has() || presenter.m_editing)
        {
            return LOOM_NO_INDEX;
        }
        auto index = Find({ m_update->frame.focused, m_update->frame.focused_part }, LOOM_NO_INDEX);
        if (index == LOOM_NO_INDEX)
        {
            Index();
            auto found = m_first.find(m_update->frame.focused);
            index = found == m_first.end() ? LOOM_NO_INDEX : found->second;
        }
        return index;
    }

    bool Speech::Focused(Said said)
    {
        auto index = Target();
        return index != LOOM_NO_INDEX && m_update->changed.spoken[index].item == said.item && m_update->changed.spoken[index].part == said.part;
    }

    IInspectable Speech::FocusedPeer()
    {
        if (!m_presenter || !m_presenter->m_engine)
        {
            return nullptr;
        }
        auto index = Target();
        if (index != LOOM_NO_INDEX)
        {
            if (auto peer = Child(index))
            {
                return peer;
            }
        }
        return PageNow();
    }

    IInspectable Speech::At(Point point)
    {
        if (!m_presenter || !m_presenter->m_engine || !m_update)
        {
            return nullptr;
        }
        auto& presenter = *m_presenter;
        LoomId id = 0;
        LoomPoint at{};
        try
        {
            double scale = presenter.ScaleNow();
            auto from = presenter.Host().TransformToVisual(nullptr).Inverse();
            auto there = from.TransformPoint({ float(point.X / scale), float(point.Y / scale) });
            at = { there.X, there.Y };
            id = presenter.m_engine.At(Now(), at);
        }
        catch (...)
        {
            return nullptr;
        }
        Index();
        auto index = LOOM_NO_INDEX;
        loom::Items const items(*m_update);
        for (auto item = ItemOf(id); item != LOOM_NO_INDEX && index == LOOM_NO_INDEX; item = items.Parent(item))
        {
            auto found = m_first.find(items[item].id);
            if (found != m_first.end())
            {
                index = found->second;
            }
        }
        auto inside = [&](uint32_t entry) {
            LoomRect shown;
            return Visible(entry, shown) && at.x >= shown.x && at.y >= shown.y && at.x < shown.x + shown.width && at.y < shown.y + shown.height;
        };
        for (bool deeper = true; deeper;)
        {
            deeper = false;
            auto found = LOOM_NO_INDEX;
            for (uint32_t i = index == LOOM_NO_INDEX ? 0 : index + 1; i < Top(index); i = m_update->changed.spoken[i].end)
            {
                if (inside(i))
                {
                    found = i;
                }
            }
            if (found != LOOM_NO_INDEX)
            {
                index = found;
                deeper = true;
            }
        }
        for (; index != LOOM_NO_INDEX; index = m_update->changed.spoken[index].parent)
        {
            if (auto peer = Child(index))
            {
                return peer;
            }
        }
        return nullptr;
    }

    void Speech::Do(uint32_t index, LoomSpokenAction action, uint32_t which)
    {
        auto const& spoken = m_update->changed.spoken[index];
        auto& presenter = *m_presenter;
        presenter.Ran(presenter.m_engine.Do(Now(), spoken.item, spoken.part, action, which));
        if (presenter.Events())
        {
            presenter.Plan();
        }
    }

    void Speech::Focus(uint32_t index)
    {
        auto const& spoken = m_update->changed.spoken[index];
        if (!(spoken.flags & LOOM_SPOKEN_FOCUSABLE))
        {
            return;
        }
        auto& presenter = *m_presenter;
        auto item = spoken.item;
        presenter.m_engine.Focus(Now(), LOOM_FOCUS_ITEM, item, spoken.part);
        presenter.Focus(item);
        if (presenter.m_engine && presenter.Events())
        {
            presenter.Plan();
        }
    }

    void Speech::Set(uint32_t index, double value)
    {
        auto const& spoken = m_update->changed.spoken[index];
        LoomValue number{};
        number.kind = LOOM_VALUE_NUMBER;
        number.as.number = std::clamp(value, spoken.min, std::max(spoken.min, spoken.max));
        auto& presenter = *m_presenter;
        presenter.m_engine.Changed(Now(), spoken.item, number, false);
        if (presenter.Events())
        {
            presenter.Wake();
        }
    }

    bool Speech::Actions(uint32_t index)
    {
        auto const& spoken = m_update->changed.spoken[index];
        if (!spoken.action_count)
        {
            return false;
        }
        LoomPoint corners[4];
        if (!Corners(spoken.item, corners))
        {
            return false;
        }
        if (m_menu)
        {
            m_menu.Hide();
        }
        Span box(corners);
        winrt::UIControls::MenuFlyout menu;
        Said said{ spoken.item, spoken.part };
        auto generation = m_generation;
        for (uint32_t i = 0; i < spoken.action_count; ++i)
        {
            winrt::UIControls::MenuFlyoutItem choice;
            choice.Text(Wide(spoken.actions[i]));
            choice.Click([weak = weak_from_this(), said, generation, i](auto const&, auto const&) {
                auto speech = weak.lock();
                if (!speech || !speech->Live(generation))
                {
                    return;
                }
                auto at = speech->Find(said, LOOM_NO_INDEX);
                if (at != LOOM_NO_INDEX)
                {
                    speech->Do(at, LOOM_DO_OTHER, i);
                }
            });
            menu.Items().Append(choice);
        }
        winrt::UIControls::Primitives::FlyoutShowOptions options;
        options.Position(Point{ float((box.left + box.right) / 2), float((box.top + box.bottom) / 2) });
        menu.ShowAt(m_presenter->Host(), options);
        m_menu = menu;
        return true;
    }

    bool Speech::Menu()
    {
        return m_on && m_presenter && Offers(Target());
    }

    bool Speech::Menu(IInspectable const& element)
    {
        if (!m_on || !m_update || !m_presenter || !m_presenter->m_contents)
        {
            return false;
        }
        Index();
        auto found = m_first.find(m_presenter->m_contents->Around(element));
        return found != m_first.end() && Offers(found->second);
    }

    bool Speech::Offers(uint32_t index)
    {
        return index != LOOM_NO_INDEX && !(m_update->changed.spoken[index].flags & LOOM_SPOKEN_MENU) && Actions(index);
    }

    void Speech::Rename(uint32_t index)
    {
        auto const& spoken = m_update->changed.spoken[index];
        auto& presenter = *m_presenter;
        if (!presenter.m_fields || (presenter.m_contents && presenter.m_contents->ElementOf(spoken.item)))
        {
            return;
        }
        if (auto box = presenter.m_fields->Box(spoken.item))
        {
            AutomationProperties::SetName(box, Wide(spoken.label));
            AutomationProperties::SetHelpText(box, Wide(spoken.help));
        }
    }

    void Speech::Editing(LoomId item)
    {
        if (!m_on || !m_update)
        {
            return;
        }
        Index();
        if (auto found = m_first.find(item); found != m_first.end())
        {
            Child(found->second);
        }
    }

    void Speech::Have(bool has)
    {
        if (!has)
        {
            m_told = {};
        }
        else if (m_on && m_presenter)
        {
            m_presenter->Wake();
        }
    }

    void Speech::Heard(PortUpdate const& update)
    {
        m_update = &update;
        if (update.changed.change_count || update.changed.removed_count)
        {
            m_itemized = false;
        }
        if (!m_on)
        {
            return;
        }
        bool moved = update.changed.spoken_removed_count > 0;
        for (size_t i = 0; i < update.changed.spoken_removed_count; ++i)
        {
            auto found = m_peers.find({ update.changed.spoken_removed[i].item, update.changed.spoken_removed[i].part });
            if (found != m_peers.end())
            {
                Bury(std::move(found->second));
                m_peers.erase(found);
            }
            m_held.erase(update.changed.spoken_removed[i].item);
        }
        for (size_t i = 0; i < update.changed.spoken_change_count; ++i)
        {
            moved |= (update.changed.spoken_changes[i].what & (LOOM_SPOKEN_CHANGE_ADDED | LOOM_SPOKEN_CHANGE_CHILDREN)) != 0;
        }
        if (moved)
        {
            m_indexed = false;
        }
        if (std::exchange(m_fresh, false))
        {
            if (auto page = PageNow())
            {
                page.RaiseStructureChangedEvent(AutomationStructureChangeType::ChildrenInvalidated, nullptr);
            }
        }
        for (size_t i = 0; i < update.changed.spoken_change_count; ++i)
        {
            auto const& change = update.changed.spoken_changes[i];
            if (change.index == LOOM_NO_INDEX)
            {
                auto page = PageNow();
                if (page && (change.what & LOOM_SPOKEN_CHANGE_CHILDREN))
                {
                    page.RaiseStructureChangedEvent(AutomationStructureChangeType::ChildrenInvalidated, nullptr);
                }
                continue;
            }
            auto const& spoken = update.changed.spoken[change.index];
            if (spoken.role == LOOM_ROLE_FIELD && (change.what & (LOOM_SPOKEN_CHANGE_ADDED | LOOM_SPOKEN_CHANGE_NAME)))
            {
                Rename(change.index);
            }
            auto found = m_peers.find({ spoken.item, spoken.part });
            if (found != m_peers.end())
            {
                found->second->Changed(change, spoken);
            }
        }
        auto& presenter = *m_presenter;
        Said told;
        if (update.frame.focused && presenter.m_keyboard && presenter.m_keyboard->Has() && !presenter.m_editing)
        {
            told = { update.frame.focused, update.frame.focused_part };
        }
        if (told != m_told)
        {
            m_told = told;
            if (told.item && AutomationPeer::ListenerExists(AutomationEvents::AutomationFocusChanged))
            {
                if (auto target = Target(); target != LOOM_NO_INDEX)
                {
                    if (auto peer = Child(target))
                    {
                        peer.as<AutomationPeer>().RaiseAutomationEvent(AutomationEvents::AutomationFocusChanged);
                    }
                }
            }
        }
    }
}
