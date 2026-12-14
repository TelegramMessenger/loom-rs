#include "Renderer.h"

#include <limits>

namespace loom
{
    using namespace winrt::UIComposition;

    namespace
    {
        constexpr size_t New = std::numeric_limits<size_t>::max();

        winrt::Windows::UI::Color ToColor(LoomColor color)
        {
            return { uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) };
        }
    }

    Renderer::Renderer(Compositor const& compositor, ContainerVisual const& root) : m_compositor(compositor), m_root(root)
    {
    }

    Renderer::~Renderer()
    {
        try
        {
            Clear();
        }
        catch (...)
        {
        }
    }

    size_t Renderer::VisualCount() const
    {
        return m_nodes.size();
    }

    size_t Renderer::BrushCount() const
    {
        return m_brushes.size();
    }

    void Renderer::Clear()
    {
        auto top = m_nodes.find(m_top);
        if (top != m_nodes.end())
        {
            m_root.Children().Remove(top->second.visual);
        }
        m_top = 0;
        m_nodes.clear();
        m_brushes.clear();
    }

    void Renderer::Apply(LoomUpdate const& update)
    {
        for (size_t k = 0; k < update.change_count; ++k)
        {
            auto const& change = update.changes[k];
            auto const& item = update.items[change.index];
            if (change.what & LOOM_CHANGE_ADDED)
            {
                auto& node = Add(item);
                Place(item, node);
                Paint(item, node);
                continue;
            }
            auto found = m_nodes.find(item.id);
            if (found == m_nodes.end())
            {
                continue;
            }
            if (change.what & LOOM_CHANGE_FRAME)
            {
                Place(item, found->second);
            }
            if (change.what & LOOM_CHANGE_STYLE)
            {
                Paint(item, found->second);
            }
        }
        for (size_t k = 0; k < update.change_count; ++k)
        {
            auto const& change = update.changes[k];
            if (change.what & (LOOM_CHANGE_ADDED | LOOM_CHANGE_CHILDREN))
            {
                auto found = m_nodes.find(update.items[change.index].id);
                if (found != m_nodes.end())
                {
                    Order(update, change.index, found->second);
                }
            }
        }
        for (size_t k = 0; k < update.removed_count; ++k)
        {
            Erase(update.removed[k]);
        }
    }

    Renderer::Node& Renderer::Add(LoomItem const& item)
    {
        auto& node = m_nodes[item.id];
        if (!node.visual)
        {
            node.visual = m_compositor.CreateSpriteVisual();
        }
        if (item.parent == LOOM_NO_INDEX && m_top != item.id)
        {
            auto old = m_nodes.find(m_top);
            if (old != m_nodes.end())
            {
                m_root.Children().Remove(old->second.visual);
            }
            m_root.Children().InsertAtTop(node.visual);
            m_top = item.id;
        }
        return node;
    }

    void Renderer::Place(LoomItem const& item, Node& node)
    {
        auto const& frame = item.frame;
        node.visual.Offset({ float(frame.x), float(frame.y), 0.0f });
        node.visual.Size({ float(frame.width), float(frame.height) });
    }

    void Renderer::Paint(LoomItem const& item, Node& node)
    {
        LoomColor color = item.style ? item.style->background : 0;
        if ((color >> 24) == 0)
        {
            color = 0;
        }
        if (color == node.color)
        {
            return;
        }
        Release(node.color);
        node.color = color;
        node.visual.Brush(color ? Take(color) : nullptr);
    }

    void Renderer::Order(LoomUpdate const& update, uint32_t index, Node& node)
    {
        auto const* items = update.items;
        auto const id = items[index].id;
        m_wanted.clear();
        for (uint32_t j = index + 1; j < items[index].end; j = items[j].end)
        {
            m_wanted.push_back(items[j].id);
        }
        if (m_wanted == node.children)
        {
            return;
        }

        auto children = node.visual.Children();
        ++m_stamp;
        for (auto child : m_wanted)
        {
            auto found = m_nodes.find(child);
            if (found != m_nodes.end())
            {
                found->second.stamp = m_stamp;
            }
        }

        size_t kept = 0;
        for (auto child : node.children)
        {
            auto& other = m_nodes.at(child);
            if (other.parent != id)
            {
                continue;
            }
            if (other.stamp != m_stamp)
            {
                children.Remove(other.visual);
                other.parent = 0;
                continue;
            }
            other.place = kept++;
        }

        m_places.clear();
        for (auto child : m_wanted)
        {
            auto found = m_nodes.find(child);
            m_places.push_back(found != m_nodes.end() && found->second.parent == id ? found->second.place : New);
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

        Visual previous{ nullptr };
        for (size_t i = 0; i < m_wanted.size(); ++i)
        {
            auto found = m_nodes.find(m_wanted[i]);
            if (found == m_nodes.end())
            {
                continue;
            }
            auto& child = found->second;
            if (!m_kept[i])
            {
                if (child.parent == id)
                {
                    children.Remove(child.visual);
                }
                else if (child.parent != 0)
                {
                    Detach(m_wanted[i], child);
                }
                if (previous)
                {
                    children.InsertAbove(child.visual, previous);
                }
                else
                {
                    children.InsertAtBottom(child.visual);
                }
                child.parent = id;
            }
            previous = child.visual;
        }
        node.children.swap(m_wanted);
    }

    void Renderer::Detach(LoomId id, Node& node)
    {
        auto parent = m_nodes.find(node.parent);
        if (parent != m_nodes.end())
        {
            parent->second.visual.Children().Remove(node.visual);
            auto& siblings = parent->second.children;
            std::erase(siblings, id);
        }
        node.parent = 0;
    }

    void Renderer::Erase(LoomId id)
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end())
        {
            return;
        }
        if (found->second.parent != 0)
        {
            Detach(id, found->second);
        }
        else if (id == m_top)
        {
            m_root.Children().Remove(found->second.visual);
            m_top = 0;
        }

        m_wanted.clear();
        m_wanted.push_back(id);
        while (!m_wanted.empty())
        {
            auto next = m_wanted.back();
            m_wanted.pop_back();
            auto node = m_nodes.find(next);
            if (node == m_nodes.end())
            {
                continue;
            }
            for (auto child : node->second.children)
            {
                auto other = m_nodes.find(child);
                if (other != m_nodes.end() && other->second.parent == next)
                {
                    m_wanted.push_back(child);
                }
            }
            Release(node->second.color);
            m_nodes.erase(node);
        }
    }

    CompositionColorBrush Renderer::Take(LoomColor color)
    {
        auto& shared = m_brushes[color];
        if (!shared.brush)
        {
            shared.brush = m_compositor.CreateColorBrush(ToColor(color));
        }
        ++shared.users;
        return shared.brush;
    }

    void Renderer::Release(LoomColor color)
    {
        if (color == 0)
        {
            return;
        }
        auto found = m_brushes.find(color);
        if (found != m_brushes.end() && --found->second.users == 0)
        {
            m_brushes.erase(found);
        }
    }
}
