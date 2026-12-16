#pragma once

#include "XamlFlavor.h"

#include "Renderer.h"
#include "loom.h"

#include <functional>
#include <map>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

namespace loom
{
    class Natives
    {
    public:
        using Changed = std::function<void(LoomId id, LoomValue const& value)>;

        Natives(winrt::UIControls::Canvas const& root, Renderer& renderer, Changed changed);
        ~Natives();

        Natives(Natives const&) = delete;
        Natives& operator=(Natives const&) = delete;

        void Theme(bool dark, bool right_to_left);
        void Apply(LoomUpdate const& update);
        void Settle();
        bool Play(double now);
        bool Measure(LoomMeasure const& what, LoomPoint& size);

        bool Has(LoomId id) const
        {
            return m_natives.contains(id);
        }

    private:
        struct Kind
        {
            LoomControlKind control = 0;
            LoomColor tint = 0;

            bool operator==(Kind const&) const = default;
        };

        struct Link
        {
            winrt::UIComposition::Visual visual{ nullptr };
            winrt::UIComposition::Visual pin{ nullptr };
            winrt::Windows::Foundation::Numerics::float3 origin{};
            winrt::Windows::Foundation::Numerics::float3 base{};

            bool operator==(Link const&) const = default;
        };

        struct Follow
        {
            std::vector<Link> links;
            double x = 0;
            double y = 0;
            winrt::UIComposition::CompositionAnimation transform{ nullptr };
            winrt::UIComposition::CompositionAnimation opacity{ nullptr };
        };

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
            winrt::UIControls::Canvas view{ nullptr };
            winrt::UIControls::Canvas area{ nullptr };
            winrt::UIControls::Canvas content{ nullptr };
            winrt::UIComposition::Visual moves{ nullptr };
            LoomRect frame{};
            Follow follow;
            uint64_t stamp = 0;
            bool rushes = false;
        };

        struct Playing
        {
            double start = 0;
            double duration = 0;
            double times = 0;
            bool reverses = false;
            std::vector<LoomKeyFrame> keys;

            bool Ended(double now) const;
            double At(double now) const;
        };

        struct Native
        {
            Kind kind;
            LoomId id = 0;
            winrt::UIControls::Canvas parent{ nullptr };
            winrt::UIXaml::FrameworkElement element{ nullptr };
            LoomRect frame{};
            bool clipped = false;
            LoomRect clip{};
            double value = 0;
            double own = 0;
            double min = 0;
            double max = 0;
            double step = 0;
            bool enabled = true;
            bool leaves = false;
            bool hidden = false;
            std::vector<std::string> titles;
            std::vector<winrt::UIPrimitives::ToggleButton> buttons;
            std::vector<Playing> plays;
            Follow follow;
            uint64_t stamp = 0;
            winrt::UIControls::ToggleSwitch::Toggled_revoker toggled;
            winrt::UIPrimitives::RangeBase::ValueChanged_revoker moved;
            std::vector<winrt::UIPrimitives::ButtonBase::Click_revoker> clicked;
        };

        std::unique_ptr<Native> Make(Kind const& kind);
        std::unique_ptr<Native> Take(Kind const& kind, winrt::UIControls::Canvas const& parent);
        winrt::UIXaml::FrameworkElement Build(Kind const& kind) const;
        Spot Find(LoomUpdate const& update, uint32_t index);
        winrt::UIControls::Canvas Over(LoomUpdate const& update, uint32_t list);
        void Sync(Native& native, LoomItem const& item, Spot const& spot, bool fresh);
        void Titles(Native& native, LoomControl const& control);
        void Show(Native& native, double value, bool animated);
        void Told(Native& native, LoomValue const& value);
        void Trail(winrt::UIXaml::UIElement const& element, Follow& follow, double x, double y);

        winrt::UIControls::Canvas m_root;
        winrt::UIControls::Canvas m_samples;
        Renderer& m_renderer;
        Changed m_changed;
        winrt::UIComposition::Compositor m_compositor;
        std::unordered_map<LoomId, std::unique_ptr<Native>> m_natives;
        std::vector<std::unique_ptr<Native>> m_spare;
        std::unordered_map<LoomId, std::unique_ptr<Lane>> m_lanes;
        std::map<LoomControlKind, winrt::Windows::Foundation::Size> m_sizes;
        std::map<std::string, winrt::Windows::Foundation::Size> m_titles;
        std::vector<uint32_t> m_controls;
        std::vector<uint32_t> m_lists;
        std::vector<uint32_t> m_chain;
        std::vector<Link> m_links;
        uint64_t m_stamp = 0;
        int m_quiet = 0;
        bool m_stale = false;
        bool m_right_to_left = false;
    };
}
