#pragma once

#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.UI.h>

#include "UIFlavor.h"
#include "loom.h"

#include <cstdint>
#include <unordered_map>
#include <vector>

namespace loom
{
    class Renderer
    {
    public:
        Renderer(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::ContainerVisual const& root);
        ~Renderer();

        Renderer(Renderer const&) = delete;
        Renderer& operator=(Renderer const&) = delete;

        void Apply(LoomUpdate const& update);
        void Clear();

        size_t VisualCount() const;
        size_t BrushCount() const;

    private:
        struct Node
        {
            winrt::UIComposition::SpriteVisual visual{ nullptr };
            LoomId parent = 0;
            LoomColor color = 0;
            uint64_t stamp = 0;
            size_t place = 0;
            std::vector<LoomId> children;
        };

        struct SharedBrush
        {
            winrt::UIComposition::CompositionColorBrush brush{ nullptr };
            size_t users = 0;
        };

        Node& Add(LoomItem const& item);
        void Place(LoomItem const& item, Node& node);
        void Paint(LoomItem const& item, Node& node);
        void Order(LoomUpdate const& update, uint32_t index, Node& node);
        void Detach(LoomId id, Node& node);
        void Erase(LoomId id);

        winrt::UIComposition::CompositionColorBrush Take(LoomColor color);
        void Release(LoomColor color);

        winrt::UIComposition::Compositor m_compositor;
        winrt::UIComposition::ContainerVisual m_root;
        LoomId m_top = 0;
        uint64_t m_stamp = 0;
        std::unordered_map<LoomId, Node> m_nodes;
        std::unordered_map<LoomColor, SharedBrush> m_brushes;
        std::vector<LoomId> m_wanted;
        std::vector<size_t> m_places;
        std::vector<size_t> m_tails;
        std::vector<size_t> m_links;
        std::vector<bool> m_kept;
    };
}
