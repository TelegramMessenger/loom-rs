#include "Contents.h"

#include "Scroll.h"

#include <algorithm>
#include <utility>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIControls;
    using winrt::UIMedia::VisualTreeHelper;
    using winrt::UIXamlInput::FocusManager;
    using winrt::Windows::Foundation::IInspectable;

    namespace
    {
        bool Within(FrameworkElement const& element, IInspectable const& focused)
        {
            for (auto from = focused.try_as<DependencyObject>(); from; from = VisualTreeHelper::GetParent(from))
            {
                if (from == element)
                {
                    return true;
                }
            }
            return false;
        }

        constexpr double LeastSlack = 200;

        bool Meets(LoomRect const& place, double width, double height, bool loosely)
        {
            double across = loosely ? std::max(LeastSlack, width / 2) : 0;
            double down = loosely ? std::max(LeastSlack, height / 2) : 0;
            return place.width > 0 && place.height > 0 && place.x < width + across && place.x + place.width > -across &&
                place.y < height + down && place.y + place.height > -down;
        }
    }

    Contents::Contents(Canvas const& root, Overlay& overlay, Renderer& renderer, LoomPresenterApp const& owner, Calls calls) :
        m_root(root), m_overlay(overlay), m_renderer(renderer), m_owner(owner), m_calls(std::move(calls))
    {
    }

    Contents::~Contents()
    {
        m_calls.yields = nullptr;
        for (auto& [id, content] : m_contents)
        {
            Drop(*content);
        }
    }

    void Contents::Theme(bool right_to_left)
    {
        m_right_to_left = right_to_left;
        for (auto& [id, content] : m_contents)
        {
            if (content->guest.element)
            {
                content->guest.element.FlowDirection(right_to_left ? FlowDirection::RightToLeft : FlowDirection::LeftToRight);
            }
        }
    }

    std::unique_ptr<Contents::Content> Contents::Make(LoomItem const& item, std::string name)
    {
        auto content = std::make_unique<Content>();
        content->id = item.id;
        content->name = std::move(name);
        IInspectable made{ m_owner.make(m_owner.context, &item), winrt::take_ownership_from_abi };
        if (!made)
        {
            return content;
        }
        content->visual = made.try_as<winrt::UIComposition::Visual>();
        content->guest.element = made.try_as<FrameworkElement>();
        content->made = true;
        if (auto const& element = content->guest.element)
        {
            element.FlowDirection(m_right_to_left ? FlowDirection::RightToLeft : FlowDirection::LeftToRight);
            auto* it = content.get();
            content->got = element.GotFocus(winrt::auto_revoke, [this, it](auto&&, auto&&) {
                if (it->takes_focus)
                {
                    m_calls.focused(it->id, true);
                }
            });
            content->lost = element.LostFocus(winrt::auto_revoke, [this, it](auto&&, auto&&) {
                if (it->takes_focus)
                {
                    m_calls.focused(it->id, false);
                }
            });
        }
        return content;
    }

    void Contents::Drop(Content& content)
    {
        content.got.revoke();
        content.lost.revoke();
        if (auto const& element = content.guest.element)
        {
            auto root = m_root.XamlRoot();
            if (content.takes_focus && m_calls.yields && root && Within(element, FocusManager::GetFocusedElement(root)))
            {
                m_calls.yields();
            }
            m_overlay.Remove(content.guest);
        }
        if (content.visual)
        {
            m_renderer.Give(content.id, nullptr, {});
        }
        if (content.made && m_owner.drop)
        {
            m_owner.drop(m_owner.context, content.id);
        }
    }

    void Contents::Apply(LoomUpdate const& update, std::vector<uint32_t> const& items)
    {
        ++m_stamp;
        m_lists.clear();
        for (auto index : items)
        {
            if (auto it = m_contents.find(update.items[index].id); it != m_contents.end())
            {
                it->second->stamp = m_stamp;
            }
        }
        for (auto it = m_contents.begin(); it != m_contents.end();)
        {
            if (it->second->stamp == m_stamp)
            {
                ++it;
                continue;
            }
            Drop(*it->second);
            it = m_contents.erase(it);
        }
        size_t change = 0;
        for (auto index : items)
        {
            auto const& item = update.items[index];
            auto const& named = item.kind == LOOM_ITEM_FIELD ? item.as.field->look : item.as.content->name;
            std::string_view name(named.data, named.size);
            auto& content = m_contents[item.id];
            bool renamed = content && content->name != name;
            if (renamed)
            {
                if (content->made && m_owner.change && m_owner.change(m_owner.context, &item))
                {
                    content->name = name;
                }
                else
                {
                    Drop(*content);
                    content.reset();
                }
            }
            bool fresh = !content;
            if (fresh)
            {
                content = Make(item, std::string(name));
            }
            content->stamp = m_stamp;
            content->takes_focus = item.flags & LOOM_TAKES_FOCUS;
            auto const& bounds = item.kind == LOOM_ITEM_FIELD ? item.as.field->bounds : item.as.content->bounds;
            if (content->guest.element)
            {
                m_overlay.Place(content->guest, update, index, &bounds);
            }
            else if (content->visual)
            {
                m_renderer.Give(item.id, content->visual, bounds);
            }
            content->place = bounds;
            content->list = m_owner.playable && content->made ? Around(update, index, content->place) : LOOM_NO_INDEX;
            while (change < update.change_count && update.changes[change].index < index)
            {
                ++change;
            }
            bool changed = change < update.change_count && update.changes[change].index == index &&
                (update.changes[change].what & (LOOM_CHANGE_CONTENT | LOOM_CHANGE_FRAME));
            if (!fresh && !renamed && changed && content->made && m_owner.change)
            {
                m_owner.change(m_owner.context, &item);
            }
        }
    }

    uint32_t Contents::Around(LoomUpdate const& update, uint32_t index, LoomRect& place)
    {
        auto at = index;
        while (at != LOOM_NO_INDEX)
        {
            auto const& item = update.items[at];
            if (at != index && item.kind == LOOM_ITEM_SCROLL)
            {
                break;
            }
            place.x += item.frame.x;
            place.y += item.frame.y;
            if (item.sticky)
            {
                place.height += std::max(0.0, item.sticky->limit - item.frame.y);
            }
            at = item.parent;
        }
        if (at == LOOM_NO_INDEX)
        {
            return LOOM_NO_INDEX;
        }
        auto known = std::find_if(m_lists.begin(), m_lists.end(), [&](List const& list) { return list.index == at; });
        if (known != m_lists.end())
        {
            return uint32_t(known - m_lists.begin());
        }
        auto const& item = update.items[at];
        List list{ .index = at, .id = item.id, .across = (item.as.scroll->flags & LOOM_SCROLL_ACROSS) != 0 };
        list.place = { 0, 0, item.frame.width, item.frame.height };
        list.around = Around(update, at, list.place);
        m_lists.push_back(list);
        return uint32_t(m_lists.size() - 1);
    }

    void Contents::Watch(double width, double height, bool shown)
    {
        if (!m_owner.playable)
        {
            return;
        }
        for (auto& list : m_lists)
        {
            auto const* scroller = m_renderer.ScrollerOf(list.id);
            list.at = scroller ? scroller->At() : 0;
        }
        for (auto& [id, content] : m_contents)
        {
            if (!content->made)
            {
                continue;
            }
            auto place = content->place;
            bool plays = shown;
            for (auto i = content->list; plays && i != LOOM_NO_INDEX; i = m_lists[i].around)
            {
                auto const& list = m_lists[i];
                (list.across ? place.x : place.y) -= list.at;
                plays = Meets(place, list.place.width, list.place.height, content->plays);
                place.x += list.place.x;
                place.y += list.place.y;
            }
            plays = plays && Meets(place, width, height, content->plays);
            if (std::exchange(content->plays, plays) != plays)
            {
                m_owner.playable(m_owner.context, id, plays);
            }
        }
    }

    bool Contents::Has(LoomId id) const
    {
        auto found = m_contents.find(id);
        return found != m_contents.end() && found->second->made;
    }

    FrameworkElement Contents::ElementOf(LoomId id) const
    {
        auto found = m_contents.find(id);
        return found == m_contents.end() ? nullptr : found->second->guest.element;
    }

    bool Contents::HasElement(LoomId id) const
    {
        return ElementOf(id) != nullptr;
    }

    bool Contents::Focus(LoomId id, bool last)
    {
        auto element = ElementOf(id);
        if (!element)
        {
            return false;
        }
        if (auto control = element.try_as<Control>(); !last && control && control.IsTabStop() && control.Focus(FocusState::Keyboard))
        {
            return true;
        }
        auto found = last ? FocusManager::FindLastFocusableElement(element) : FocusManager::FindFirstFocusableElement(element);
        if (auto inner = found.try_as<Control>())
        {
            return inner.Focus(FocusState::Keyboard);
        }
        auto control = element.try_as<Control>();
        return last && control && control.Focus(FocusState::Keyboard);
    }

    bool Contents::Owns(IInspectable const& element) const
    {
        for (auto const& [id, content] : m_contents)
        {
            if (content->takes_focus && content->guest.element && Within(content->guest.element, element))
            {
                return true;
            }
        }
        return false;
    }

    bool Contents::Keeps(LoomId id, bool back) const
    {
        auto element = ElementOf(id);
        auto root = m_root.XamlRoot();
        if (!element || !root)
        {
            return false;
        }
        auto focused = FocusManager::GetFocusedElement(root);
        auto edge = back ? FocusManager::FindFirstFocusableElement(element) : FocusManager::FindLastFocusableElement(element);
        return edge && focused && edge != focused && !(back && focused == element);
    }
}
