#include "Renderer.h"

#include <algorithm>
#include <cmath>
#include <limits>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::Numerics::float2;
    using winrt::Windows::Foundation::Numerics::float3;
    using winrt::Windows::Foundation::Numerics::float4x4;

    namespace
    {
        constexpr size_t New = std::numeric_limits<size_t>::max();

        float4x4 ToMatrix(Matrix const& m)
        {
            return { float(m[0]), float(m[1]), float(m[2]), float(m[3]), float(m[4]), float(m[5]), float(m[6]), float(m[7]), float(m[8]),
                float(m[9]), float(m[10]), float(m[11]), float(m[12]), float(m[13]), float(m[14]), float(m[15]) };
        }
    }

    int Renderer::FormOf(Node const& node) const
    {
        auto const& look = node.look;
        if (look.blur > 0)
        {
            return 2;
        }
        return look.box.clips && look.shadow ? 1 : 0;
    }

    double Renderer::PadOf(Node const& node) const
    {
        return node.form == 2 ? std::ceil(3 * node.look.blur) : 0;
    }

    ContainerVisual Renderer::Holder(Node const& node) const
    {
        return node.scroller ? node.scroller->Content() : node.inner ? node.inner : node.sprite;
    }

    void Renderer::Make(LoomId id, Node& node)
    {
        node.sprite = m_compositor.CreateSpriteVisual();
        ++m_visuals;
        ++m_window.m_created;
        if (node.form == 2)
        {
            auto layer = m_compositor.CreateLayerVisual();
            node.inner = m_compositor.CreateContainerVisual();
            layer.Children().InsertAtBottom(node.sprite);
            layer.Children().InsertAtTop(node.inner);
            node.visual = layer;
            m_visuals += 2;
            m_window.m_created += 2;
        }
        else
        {
            node.visual = node.sprite;
            if (node.form == 1)
            {
                node.inner = m_compositor.CreateContainerVisual();
                node.inner.RelativeSizeAdjustment({ 1, 1 });
                node.sprite.Children().InsertAtTop(node.inner);
                ++m_visuals;
                ++m_window.m_created;
            }
        }
        if (node.scroller)
        {
            (node.inner ? node.inner : node.sprite).Children().InsertAtTop(node.scroller->Area());
            node.scroller->Attach(node.visual);
        }
        if (node.control)
        {
            (node.inner ? node.inner : node.sprite).Children().InsertAtTop(node.control->Root());
        }
        if (node.guest)
        {
            (node.inner ? node.inner : node.sprite).Children().InsertAtTop(node.guest);
        }
        if (node.sticky || node.lifts)
        {
            node.pin = m_compositor.CreateContainerVisual();
            node.pin.Children().InsertAtTop(node.visual);
            node.sticks_to = 0;
            if (node.lifts)
            {
                std::ranges::find(m_lifted, node.id, &Lifted::id)->started = false;
            }
            ++m_visuals;
            ++m_window.m_created;
        }
        node.painted = false;
        node.hosted = false;
        node.placed.clear();
        float nan = std::numeric_limits<float>::quiet_NaN();
        node.written = { nan, nan, nan };
        node.size = { nan, nan };
        node.opacity = 1;
        node.turned = false;
        node.hides = false;
        if (node.parent == 0)
        {
            auto old = m_nodes.find(m_top);
            if (old != m_nodes.end() && old->second.visual && m_top != id)
            {
                m_root.Children().Remove(old->second.visual);
            }
            node.visual.BorderMode(CompositionBorderMode::Soft);
            m_root.Children().InsertAtTop(node.visual);
            m_top = id;
        }
    }

    void Renderer::Unmake(Node& node)
    {
        Unpaint(node);
        if (node.hosted)
        {
            Detach(node);
        }
        if (node.id == m_top)
        {
            m_root.Children().Remove(node.visual);
            m_top = 0;
        }
        for (auto id : node.placed)
        {
            auto found = m_nodes.find(id);
            if (found != m_nodes.end() && found->second.host == node.id)
            {
                found->second.hosted = false;
            }
        }
        if (!node.placed.empty())
        {
            Holder(node).Children().RemoveAll();
        }
        node.placed.clear();
        if (node.scroller)
        {
            node.scroller->Detach();
        }
        if (node.control)
        {
            (node.inner ? node.inner : node.sprite).Children().Remove(node.control->Root());
        }
        if (node.guest)
        {
            (node.inner ? node.inner : node.sprite).Children().Remove(node.guest);
        }
        if (node.moving)
        {
            m_window.Release(node.moving->bound, false);
            node.moving->plays.clear();
            node.moving->channels = nullptr;
            node.moving->sized = false;
            node.moving->offsets = false;
        }
        m_visuals -= (node.form == 2 ? 3 : node.form == 1 ? 2 : 1) + (node.pin ? 1 : 0);
        node.pin = nullptr;
        node.visual = nullptr;
        node.sprite = nullptr;
        node.inner = nullptr;
        node.form = 0;
    }

    void Renderer::Give(LoomId id, Visual const& visual, LoomRect const& at)
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end())
        {
            return;
        }
        auto& node = found->second;
        if (node.guest != visual)
        {
            auto holder = node.inner ? node.inner : node.sprite.as<ContainerVisual>();
            if (node.guest && holder)
            {
                holder.Children().Remove(node.guest);
            }
            node.guest = visual;
            if (visual && holder)
            {
                holder.Children().InsertAtTop(visual);
            }
        }
        if (visual)
        {
            visual.Offset({ float(at.x), float(at.y), 0 });
            visual.Size({ float(at.width), float(at.height) });
            visual.RelativeOffsetAdjustment({ 0, 0, 0 });
            if (node.moving && node.moving->hangs)
            {
                HangOnTheRight(visual, *node.moving->hangs);
            }
        }
    }

    void Renderer::FollowRows()
    {
        for (auto id : m_followers)
        {
            auto const& node = m_nodes.at(id);
            LoomItemFlags row = 0;
            for (auto found = m_nodes.find(node.parent); found != m_nodes.end(); found = m_nodes.find(found->second.parent))
            {
                row |= found->second.flags;
            }
            node.control->Follow(row);
        }
    }

    void Renderer::Erase(LoomId id)
    {
        auto top = m_nodes.find(id);
        if (top == m_nodes.end())
        {
            return;
        }
        if (top->second.parent != 0)
        {
            auto parent = m_nodes.find(top->second.parent);
            if (parent != m_nodes.end())
            {
                std::erase(parent->second.children, id);
            }
        }
        std::vector<LoomId> stack{ id };
        while (!stack.empty())
        {
            auto next = stack.back();
            stack.pop_back();
            auto found = m_nodes.find(next);
            if (found == m_nodes.end())
            {
                continue;
            }
            for (auto child : found->second.children)
            {
                auto other = m_nodes.find(child);
                if (other != m_nodes.end() && other->second.parent == next)
                {
                    stack.push_back(child);
                }
            }
            if (found->second.needs)
            {
                Unmake(found->second);
            }
            if (found->second.scroller)
            {
                std::erase(m_scrolls, next);
                m_visuals -= 2;
            }
            if (found->second.sticky)
            {
                std::erase(m_stuck, next);
            }
            if (found->second.lifts)
            {
                std::erase_if(m_lifted, [&](Lifted const& lifted) { return lifted.id == next; });
            }
            if (found->second.control && found->second.control->Follows())
            {
                std::erase(m_followers, next);
            }
            m_nodes.erase(found);
        }
    }

    LoomId Renderer::HostOf(Node const& node) const
    {
        for (auto parent = node.parent; parent != 0;)
        {
            auto found = m_nodes.find(parent);
            if (found == m_nodes.end())
            {
                return 0;
            }
            if (found->second.needs)
            {
                return parent;
            }
            parent = found->second.parent;
        }
        return 0;
    }

    void Renderer::Collect(Node const& node)
    {
        auto on_top = [](Node const& child) { return child.needs && (child.lifts || (child.flags & LOOM_IS_LANDING)); };
        bool sticks = false;
        bool rises = false;
        for (auto child : node.children)
        {
            auto found = m_nodes.find(child);
            if (found == m_nodes.end() || found->second.parent != node.id)
            {
                continue;
            }
            if (on_top(found->second))
            {
                rises = true;
            }
            else if (found->second.sticky)
            {
                sticks = true;
            }
            else if (found->second.needs)
            {
                m_wanted.push_back(child);
            }
            else
            {
                Collect(found->second);
            }
        }
        for (size_t i = 0; sticks && i < node.children.size(); ++i)
        {
            auto found = m_nodes.find(node.children[i]);
            if (found != m_nodes.end() && found->second.parent == node.id && found->second.sticky && !on_top(found->second))
            {
                m_wanted.push_back(found->first);
            }
        }
        for (size_t i = 0; rises && i < node.children.size(); ++i)
        {
            auto found = m_nodes.find(node.children[i]);
            if (found != m_nodes.end() && found->second.parent == node.id && on_top(found->second))
            {
                m_wanted.push_back(found->first);
            }
        }
    }

    void Renderer::Detach(Node& node)
    {
        auto host = m_nodes.find(node.host);
        if (host != m_nodes.end() && host->second.visual)
        {
            Holder(host->second).Children().Remove(Outer(node));
            std::erase(host->second.placed, node.id);
        }
        node.hosted = false;
    }

    Visual Renderer::Under(Node const& node) const
    {
        if (node.inner || node.scroller)
        {
            return nullptr;
        }
        return node.decorations.empty() ? nullptr : node.decorations.back();
    }

    Visual Renderer::Outer(Node const& node) const
    {
        return node.pin ? node.pin : node.visual;
    }

    void Renderer::Stick()
    {
        for (auto id : m_stuck)
        {
            auto& node = m_nodes.at(id);
            auto owner = m_nodes.find(node.sticky->scroll);
            if (!node.pin || owner == m_nodes.end() || !owner->second.scroller)
            {
                continue;
            }
            auto const& scroll = owner->second;
            bool across = scroll.scroll.flags & LOOM_SCROLL_ACROSS;
            double start = across ? node.frame.x : node.frame.y;
            double edge = node.sticky->inset - start;
            for (auto parent = node.parent; parent != 0 && parent != scroll.id;)
            {
                auto const& found = m_nodes.at(parent);
                edge -= across ? found.frame.x : found.frame.y;
                parent = found.parent;
            }
            float2 stuck{ float(edge), float(std::min(node.sticky->limit - start, 1e9)) };
            bool starts = node.sticks_to != scroll.id || node.sticks_across != across;
            if (starts || stuck != node.stuck)
            {
                node.pin.Properties().InsertVector2(L"stuck", stuck);
                node.stuck = stuck;
            }
            if (starts)
            {
                node.pin.StopAnimation(across ? L"Offset.Y" : L"Offset.X");
                node.pin.Offset({});
                auto follow = m_compositor.CreateExpressionAnimation(
                    across ? L"Min(Max(0,p.stuck.X-c.Offset.X),p.stuck.Y)" : L"Min(Max(0,p.stuck.X-c.Offset.Y),p.stuck.Y)");
                follow.SetReferenceParameter(L"p", node.pin);
                follow.SetReferenceParameter(L"c", scroll.scroller->Content());
                node.pin.StartAnimation(across ? L"Offset.X" : L"Offset.Y", follow);
                node.sticks_to = scroll.id;
                node.sticks_across = across;
            }
        }
    }

    void Renderer::Lift()
    {
        for (auto& lifted : m_lifted)
        {
            auto& node = m_nodes.at(lifted.id);
            if (!node.pin)
            {
                continue;
            }
            auto owner = m_nodes.find(lifted.lift.scroll);
            bool scrolls = lifted.lift.scroll != 0 && owner != m_nodes.end() && owner->second.scroller;
            LoomPoint start{ node.frame.x, node.frame.y };
            for (auto parent = node.parent; scrolls && parent != 0 && parent != lifted.lift.scroll;)
            {
                auto const& found = m_nodes.at(parent);
                start.x += found.frame.x;
                start.y += found.frame.y;
                parent = found.parent;
            }
            float2 at{ float(lifted.lift.at.x - start.x), float(lifted.lift.at.y - start.y) };
            if (!scrolls)
            {
                if (std::exchange(lifted.started, false))
                {
                    node.pin.StopAnimation(L"Offset");
                }
                node.pin.Offset({ at.x, at.y, 0 });
                continue;
            }
            bool starts = !lifted.started || lifted.to != owner->first;
            if (starts || at != lifted.at)
            {
                node.pin.Properties().InsertVector2(L"lifted", at);
                lifted.at = at;
            }
            if (starts)
            {
                auto follow = m_compositor.CreateExpressionAnimation(L"Vector3(p.lifted.X-c.Offset.X,p.lifted.Y-c.Offset.Y,0)");
                follow.SetReferenceParameter(L"p", node.pin);
                follow.SetReferenceParameter(L"c", owner->second.scroller->Content());
                node.pin.StartAnimation(L"Offset", follow);
                lifted.to = owner->first;
                lifted.started = true;
            }
        }
    }

    void Renderer::Place(LoomId id)
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end() || !found->second.needs)
        {
            return;
        }
        auto& host = found->second;
        m_wanted.clear();
        Collect(host);
        bool same = m_wanted == host.placed;
        for (size_t i = 0; same && i < m_wanted.size(); ++i)
        {
            auto const& child = m_nodes.at(m_wanted[i]);
            same = child.hosted && child.host == id;
        }
        if (same)
        {
            return;
        }

        auto children = Holder(host).Children();
        ++m_stamp;
        for (auto child : m_wanted)
        {
            m_nodes.at(child).stamp = m_stamp;
        }
        size_t kept = 0;
        for (auto child : host.placed)
        {
            auto other = m_nodes.find(child);
            if (other == m_nodes.end() || !other->second.hosted || other->second.host != id)
            {
                continue;
            }
            if (other->second.stamp != m_stamp)
            {
                children.Remove(Outer(other->second));
                other->second.hosted = false;
                continue;
            }
            other->second.place = kept++;
        }

        m_places.clear();
        for (auto child : m_wanted)
        {
            auto const& other = m_nodes.at(child);
            m_places.push_back(other.hosted && other.host == id ? other.place : New);
        }
        m_tails.clear();
        m_links.assign(m_places.size(), New);
        for (size_t i = 0; i < m_places.size(); ++i)
        {
            if (m_places[i] == New)
            {
                continue;
            }
            size_t low = 0;
            size_t high = m_tails.size();
            while (low < high)
            {
                size_t middle = (low + high) / 2;
                if (m_places[m_tails[middle]] < m_places[i])
                {
                    low = middle + 1;
                }
                else
                {
                    high = middle;
                }
            }
            m_links[i] = low > 0 ? m_tails[low - 1] : New;
            if (low == m_tails.size())
            {
                m_tails.push_back(i);
            }
            else
            {
                m_tails[low] = i;
            }
        }
        m_kept.assign(m_places.size(), false);
        for (size_t i = m_tails.empty() ? New : m_tails.back(); i != New; i = m_links[i])
        {
            m_kept[i] = true;
        }

        auto under = Under(host);
        Visual previous{ nullptr };
        for (size_t i = 0; i < m_wanted.size(); ++i)
        {
            auto& child = m_nodes.at(m_wanted[i]);
            auto outer = Outer(child);
            if (!m_kept[i])
            {
                if (child.hosted && child.host == id)
                {
                    children.Remove(outer);
                }
                else if (child.hosted)
                {
                    Detach(child);
                }
                if (previous)
                {
                    children.InsertAbove(outer, previous);
                }
                else if (under)
                {
                    children.InsertAbove(outer, under);
                }
                else
                {
                    children.InsertAtBottom(outer);
                }
                child.hosted = true;
                child.host = id;
                m_moved.push_back(child.id);
            }
            previous = outer;
        }
        host.placed.swap(m_wanted);
    }

    double Renderer::BaseX(Node const& node, double& y) const
    {
        double x = node.frame.x + node.look.offset.x;
        y = node.frame.y + node.look.offset.y;
        for (auto parent = node.parent; parent != 0;)
        {
            auto found = m_nodes.find(parent);
            if (found == m_nodes.end() || found->second.needs)
            {
                break;
            }
            x += found->second.frame.x;
            y += found->second.frame.y;
            parent = found->second.parent;
        }
        double pad = PadOf(node);
        y -= pad;
        return x - pad;
    }

    void Renderer::Offset(Node& node)
    {
        double y = 0;
        double x = BaseX(node, y);
        float3 offset{ float(x), float(y), 0 };
        if (offset != node.written)
        {
            node.visual.Offset(offset);
            node.written = offset;
            if (node.moving && node.moving->offsets && !node.restage)
            {
                m_rebound.push_back(node.id);
            }
        }
    }

    void Renderer::Moved(Node const& node)
    {
        for (auto child : node.children)
        {
            auto found = m_nodes.find(child);
            if (found == m_nodes.end() || found->second.parent != node.id)
            {
                continue;
            }
            if (found->second.needs)
            {
                Offset(found->second);
            }
            else
            {
                Moved(found->second);
            }
        }
    }

    void Renderer::Write(Node& node)
    {
        auto const& look = node.look;
        float width = float(node.frame.width);
        float height = float(node.frame.height);
        auto const* matrix = &look.Transform();
        Matrix padded;
        if (node.form == 2)
        {
            double pad = PadOf(node);
            padded = Multiply(Multiply(Translation(-pad, -pad), *matrix), Translation(pad, pad));
            matrix = &padded;
            float3 inside{ float(pad), float(pad), 0 };
            node.sprite.Offset(inside);
            node.sprite.Size({ width, height });
            node.inner.Offset(inside);
            node.inner.Size({ width, height });
            node.visual.Size({ float(width + 2 * pad), float(height + 2 * pad) });
            node.written.x = std::numeric_limits<float>::quiet_NaN();
        }
        else if (node.size.x != width || node.size.y != height)
        {
            node.visual.Size({ width, height });
            node.size = { width, height };
        }
        Offset(node);
        float opacity = float(look.opacity);
        if (opacity != node.opacity)
        {
            node.visual.Opacity(opacity);
            node.opacity = opacity;
        }
        bool turned = look.turned || node.form == 2;
        if (turned || node.turned)
        {
            node.visual.TransformMatrix(ToMatrix(*matrix));
            node.turned = turned;
        }
        if (look.hides_back != node.hides)
        {
            node.visual.BackfaceVisibility(look.hides_back ? CompositionBackfaceVisibility::Hidden : CompositionBackfaceVisibility::Inherit);
            node.hides = look.hides_back;
        }
    }
}
