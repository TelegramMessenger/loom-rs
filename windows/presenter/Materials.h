#pragma once

#include "Renderer.h"
#include "loom_presenter.h"

#include <winrt/Windows.System.Power.h>
#include <winrt/Windows.UI.ViewManagement.h>

#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <variant>

namespace loom
{
    class MaterialKit
    {
    public:
        MaterialKit(winrt::UIComposition::Compositor const& compositor, std::shared_ptr<Graphics> graphics);
        ~MaterialKit();

        MaterialKit(MaterialKit const&) = delete;
        MaterialKit& operator=(MaterialKit const&) = delete;

        winrt::UIComposition::CompositionEffectFactory Acrylic(bool opaque);
        winrt::UIComposition::CompositionEffectFactory Blur();
        winrt::UIComposition::CompositionSurfaceBrush Noise();

    private:
        void Draw();

        winrt::UIComposition::Compositor m_compositor;
        std::shared_ptr<Graphics> m_graphics;
        winrt::UIComposition::CompositionEffectFactory m_translucent{ nullptr };
        winrt::UIComposition::CompositionEffectFactory m_opaque{ nullptr };
        winrt::UIComposition::CompositionEffectFactory m_blur{ nullptr };
        winrt::UIComposition::CompositionDrawingSurface m_surface{ nullptr };
        winrt::UIComposition::CompositionSurfaceBrush m_noise{ nullptr };
        winrt::event_token m_replaced{};
    };

    struct AcrylicLook
    {
        winrt::Windows::UI::Color tint{};
        winrt::Windows::UI::Color luminosity{};
        winrt::Windows::UI::Color fallback{};

        bool operator==(AcrylicLook const& other) const = default;
        static AcrylicLook Of(LoomPresenterMaterial const& material);
    };

    class Acrylic final : public Material
    {
    public:
        Acrylic(std::shared_ptr<MaterialKit> kit, AcrylicLook const& look);

        std::string Shape() const override;
        winrt::UIComposition::CompositionBrush Make(winrt::UIComposition::Compositor const& compositor) const override;
        void Recolor(winrt::UIComposition::CompositionBrush const& brush) const override;

    private:
        bool Opaque() const
        {
            return m_look.tint.A == 255;
        }

        std::shared_ptr<MaterialKit> m_kit;
        AcrylicLook m_look;
    };

    struct BlurLook
    {
        winrt::Windows::UI::Color tint{};
        float saturation = 1;

        bool operator==(BlurLook const& other) const = default;
    };

    class Blur final : public Material
    {
    public:
        Blur(std::shared_ptr<MaterialKit> kit, BlurLook const& look);

        std::string Shape() const override;
        winrt::UIComposition::CompositionBrush Make(winrt::UIComposition::Compositor const& compositor) const override;
        void Recolor(winrt::UIComposition::CompositionBrush const& brush) const override;

    private:
        std::shared_ptr<MaterialKit> m_kit;
        BlurLook m_look;
    };

    using MaterialLook = std::variant<AcrylicLook, BlurLook>;

    struct OwnedMaterial
    {
        std::string name;
        MaterialLook look;

        bool operator==(OwnedMaterial const& other) const = default;
    };

    std::optional<MaterialLook> LookOf(LoomPresenterMaterial const& material);
    std::optional<std::vector<OwnedMaterial>> LooksOf(LoomPresenterMaterial const* materials, size_t count);
    std::shared_ptr<Material const> MaterialOf(std::shared_ptr<MaterialKit> const& kit, MaterialLook const& look);

    class EffectsPolicy
    {
    public:
        EffectsPolicy() = default;
        ~EffectsPolicy();

        EffectsPolicy(EffectsPolicy const&) = delete;
        EffectsPolicy& operator=(EffectsPolicy const&) = delete;

        bool On();
        void Watch(std::function<void()> changed);
        void Stop();

    private:
        void Begin();

        winrt::Windows::UI::ViewManagement::UISettings m_settings{ nullptr };
        winrt::UIComposition::CompositionCapabilities m_capabilities{ nullptr };
        winrt::Windows::UI::ViewManagement::UISettings::AdvancedEffectsEnabledChanged_revoker m_advanced;
        winrt::Windows::System::Power::PowerManager::EnergySaverStatusChanged_revoker m_saver;
        winrt::event_token m_fast{};
        std::shared_ptr<std::function<void()>> m_changed;
    };
}
