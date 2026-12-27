#pragma once

#include "XamlFlavor.h"

#include "Renderer.h"
#include "loom.h"

#include <memory>
#include <unordered_map>
#include <vector>

namespace loom
{
    struct Follow
    {
        struct Link
        {
            winrt::UIComposition::Visual visual{ nullptr };
            winrt::UIComposition::Visual pin{ nullptr };
            winrt::Windows::Foundation::Numerics::float3 origin{};
            winrt::Windows::Foundation::Numerics::float3 base{};
            float hangs_from = 0;

            bool operator==(Link const&) const = default;
        };

        std::vector<Link> links;
        double x = 0;
        double y = 0;
        double mirrored = 0;
        winrt::UIComposition::CompositionAnimation transform{ nullptr };
        winrt::UIComposition::CompositionAnimation opacity{ nullptr };
    };

    struct Guest
    {
        winrt::UIXaml::FrameworkElement element{ nullptr };
        winrt::UIXaml::FrameworkElement content{ nullptr };
        winrt::UIControls::Canvas parent{ nullptr };
        LoomRect frame{};
        LoomRect clip{};
        Follow follow;
        bool placed = false;
        bool clipped = false;
        bool leaves = false;
        bool right_to_left = false;
    };

    class Overlay
    {
    public:
        Overlay(winrt::UIControls::Canvas const& root, Renderer& renderer);
        ~Overlay();

        Overlay(Overlay const&) = delete;
        Overlay& operator=(Overlay const&) = delete;

        void Begin();
        void Place(Guest& guest, LoomUpdate const& update, uint32_t index, LoomRect const* inside = nullptr);
        void Remove(Guest& guest);
        void End();
        void Settle();

        bool InList(Guest const& guest) const
        {
            return guest.parent && guest.parent != m_root;
        }

    private:
        struct Spot
        {
            uint32_t list = LOOM_NO_INDEX;
            LoomRect frame{};
            bool clipped = false;
            LoomRect clip{};
        };

        struct Lane
        {
            LoomId id = 0;
            winrt::UIControls::Canvas parent{ nullptr };
            winrt::UIControls::Canvas moved{ nullptr };
            winrt::UIControls::Canvas view{ nullptr };
            winrt::UIControls::Canvas area{ nullptr };
            winrt::UIControls::Canvas content{ nullptr };
            winrt::UIComposition::Visual moves{ nullptr };
            LoomRect frame{};
            Follow follow;
            uint64_t stamp = 0;
            bool rushes = false;
        };

        Spot Find(LoomUpdate const& update, uint32_t index, std::vector<Follow::Link>& links);
        winrt::UIControls::Canvas Over(LoomUpdate const& update, uint32_t list);
        void Trail(winrt::UIXaml::UIElement const& element, Follow& follow, std::vector<Follow::Link> links, double x, double y,
            double mirrored = 0);

        winrt::UIControls::Canvas m_root;
        Renderer& m_renderer;
        winrt::UIComposition::Compositor m_compositor;
        std::unordered_map<LoomId, std::unique_ptr<Lane>> m_lanes;
        std::vector<uint32_t> m_chain;
        uint64_t m_stamp = 0;
    };
}
