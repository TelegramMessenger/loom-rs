#pragma once

#include <d2d1_1.h>
#include <d3d11.h>
#include <wincodec.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.Graphics.h>
#include <winrt/Windows.UI.h>

#include "Box.h"
#include "UIFlavor.h"
#include "loom.h"

#include <cstdint>
#include <memory>
#include <unordered_map>
#include <vector>

namespace loom
{
    enum class BoxWay
    {
        Layers,
        Shape,
        Surface,
    };

    struct Graphics
    {
        winrt::com_ptr<ID2D1Factory1> factory;
        winrt::com_ptr<ID2D1Device> device;
        winrt::com_ptr<IWICImagingFactory> imaging;
        winrt::UIComposition::CompositionGraphicsDevice composition{ nullptr };

        static std::shared_ptr<Graphics> Create(winrt::UIComposition::Compositor const& compositor);
    };

    class Renderer
    {
    public:
        Renderer(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::ContainerVisual const& root, double scale,
            BoxWay way, std::shared_ptr<Graphics> graphics);
        ~Renderer();

        Renderer(Renderer const&) = delete;
        Renderer& operator=(Renderer const&) = delete;

        void Apply(LoomUpdate const& update);
        void Clear();

        size_t VisualCount() const;
        size_t BrushCount() const;
        size_t SurfaceCount() const;
        size_t CreatedCount() const;

    private:
        struct Node
        {
            winrt::UIComposition::SpriteVisual visual{ nullptr };
            winrt::UIComposition::Visual under{ nullptr };
            std::vector<winrt::UIComposition::Visual> decorations;
            LoomId parent = 0;
            LoomColor fill = 0;
            LoomColor line = 0;
            size_t look = 0;
            Box box;
            bool decorated = false;
            uint64_t stamp = 0;
            size_t place = 0;
            std::vector<LoomId> children;
        };

        struct SharedBrush
        {
            winrt::UIComposition::CompositionColorBrush brush{ nullptr };
            size_t users = 0;
        };

        struct Look
        {
            Box box;
            winrt::UIComposition::CompositionDrawingSurface surface{ nullptr };
            winrt::UIComposition::CompositionNineGridBrush brush{ nullptr };
            size_t users = 0;
        };

        Node& Add(LoomItem const& item);
        void Place(LoomItem const& item, Node& node);
        void Paint(LoomItem const& item, Node& node);
        void Decorate(Node& node, Box const& box);
        void Undecorate(Node& node);
        void DecorateLayers(Node& node, Box const& box);
        void DecorateShape(Node& node, Box const& box);
        void DecorateSurface(Node& node, Box const& box);
        void AddDecoration(Node& node, winrt::UIComposition::Visual const& visual);
        void Order(LoomUpdate const& update, uint32_t index, Node& node);
        void Detach(LoomId id, Node& node);
        void Erase(LoomId id);
        void Release(Node& node);

        winrt::UIComposition::CompositionGeometry OuterGeometry(Box const& box);
        winrt::UIComposition::CompositionGeometry InsetGeometry(Box const& box, double inset);
        winrt::UIComposition::CompositionGeometry PathGeometry(winrt::com_ptr<ID2D1PathGeometry> const& path);

        winrt::UIComposition::CompositionColorBrush Take(LoomColor color);
        void Release(LoomColor color);
        size_t TakeLook(Box const& box);
        void ReleaseLook(size_t look);
        void DrawLook(Look& look, uint32_t width, uint32_t height);

        winrt::UIComposition::Compositor m_compositor;
        winrt::UIComposition::ContainerVisual m_root;
        double m_scale;
        BoxWay m_way;
        std::shared_ptr<Graphics> m_graphics;
        ID2D1Factory1* m_factory;
        LoomId m_top = 0;
        uint64_t m_stamp = 0;
        size_t m_created = 0;
        size_t m_nextLook = 1;
        std::unordered_map<LoomId, Node> m_nodes;
        std::unordered_map<LoomColor, SharedBrush> m_brushes;
        std::unordered_map<size_t, Look> m_looks;
        std::vector<LoomId> m_wanted;
        std::vector<size_t> m_places;
        std::vector<size_t> m_tails;
        std::vector<size_t> m_links;
        std::vector<bool> m_kept;
    };
}
