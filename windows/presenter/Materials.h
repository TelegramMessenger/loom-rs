#pragma once

#include "Renderer.h"
#include "loom_presenter.h"

#include <winrt/Windows.System.Power.h>
#include <winrt/Windows.UI.ViewManagement.h>

#include <functional>
#include <memory>
#include <string>

namespace loom
{
    class AcrylicKit
    {
    public:
        AcrylicKit(winrt::UIComposition::Compositor const& compositor, std::shared_ptr<Graphics> graphics);
        ~AcrylicKit();

        AcrylicKit(AcrylicKit const&) = delete;
        AcrylicKit& operator=(AcrylicKit const&) = delete;

        winrt::UIComposition::CompositionEffectFactory Factory(bool opaque);
        winrt::UIComposition::CompositionSurfaceBrush Noise();

    private:
        void Draw();

        winrt::UIComposition::Compositor m_compositor;
        std::shared_ptr<Graphics> m_graphics;
        winrt::UIComposition::CompositionEffectFactory m_translucent{ nullptr };
        winrt::UIComposition::CompositionEffectFactory m_opaque{ nullptr };
        winrt::UIComposition::CompositionDrawingSurface m_surface{ nullptr };
        winrt::UIComposition::CompositionSurfaceBrush m_noise{ nullptr };
        winrt::event_token m_replaced{};
    };

    struct AcrylicLook
    {
        winrt::Windows::UI::Color tint{};
        winrt::Windows::UI::Color luminosity{};
        winrt::Windows::UI::Color fallback{};

        static AcrylicLook Of(LoomPresenterMaterial const& material);
    };

    class Acrylic final : public Material
    {
    public:
        Acrylic(std::shared_ptr<AcrylicKit> kit, AcrylicLook const& look);

        std::string Shape() const override;
        winrt::UIComposition::CompositionBrush Make(winrt::UIComposition::Compositor const& compositor) const override;
        void Recolor(winrt::UIComposition::CompositionBrush const& brush) const override;

    private:
        bool Opaque() const
        {
            return m_look.tint.A == 255;
        }

        std::shared_ptr<AcrylicKit> m_kit;
        AcrylicLook m_look;
    };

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
