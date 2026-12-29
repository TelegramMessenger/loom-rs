#include "Materials.h"

#include "Effect.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <utility>
#include <vector>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::UI::Color;

    namespace
    {
        constexpr uint32_t NoiseSide = 256;
        constexpr float NoiseOpacity = 0.02f;
        constexpr float BlurAmount = 30;
        constexpr double MostSaturation = 2;

        struct Hsv
        {
            double h = 0;
            double s = 0;
            double v = 0;
        };

        struct Rgb
        {
            double r = 0;
            double g = 0;
            double b = 0;
        };

        Rgb RgbOf(Color color)
        {
            return { color.R / 255.0, color.G / 255.0, color.B / 255.0 };
        }

        Color ColorOf(Rgb rgb, double alpha)
        {
            auto channel = [](double value) { return uint8_t(std::round(value * 255)); };
            return { channel(alpha), channel(rgb.r), channel(rgb.g), channel(rgb.b) };
        }

        Color Argb(LoomColor color)
        {
            return { uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) };
        }

        Hsv HsvOf(Rgb rgb)
        {
            double max = std::max({ rgb.r, rgb.g, rgb.b });
            double min = std::min({ rgb.r, rgb.g, rgb.b });
            double chroma = max - min;
            if (chroma == 0)
            {
                return { 0, 0, max };
            }
            double hue = rgb.r == max ? 60 * (rgb.g - rgb.b) / chroma
                : rgb.g == max        ? 120 + 60 * (rgb.b - rgb.r) / chroma
                                      : 240 + 60 * (rgb.r - rgb.g) / chroma;
            if (hue < 0)
            {
                hue += 360;
            }
            return { hue, chroma / max, max };
        }

        Rgb RgbOf(Hsv hsv)
        {
            double hue = std::fmod(hsv.h, 360.0);
            if (hue < 0)
            {
                hue += 360;
            }
            double saturation = std::clamp(hsv.s, 0.0, 1.0);
            double value = std::clamp(hsv.v, 0.0, 1.0);
            double chroma = saturation * value;
            double min = value - chroma;
            if (chroma == 0)
            {
                return { min, min, min };
            }
            int sextant = int(hue / 60);
            double between = hue / 60 - sextant;
            double max = chroma + min;
            double rising = min + chroma * between;
            double falling = min + chroma * (1 - between);
            switch (sextant)
            {
            case 0:
                return { max, rising, min };
            case 1:
                return { falling, max, min };
            case 2:
                return { min, max, rising };
            case 3:
                return { min, falling, max };
            case 4:
                return { rising, min, max };
            default:
                return { max, min, falling };
            }
        }

        double TintOpacityModifier(Color tint)
        {
            constexpr double middle = 0.5;
            constexpr double whiteMost = 0.45;
            constexpr double middleMost = 0.9;
            constexpr double blackMost = 0.85;
            auto hsv = HsvOf(RgbOf(tint));
            if (hsv.v == middle)
            {
                return middleMost;
            }
            double lowest = hsv.v > middle ? whiteMost : blackMost;
            double widest = hsv.v > middle ? 1 - middle : middle;
            double suppression = middleMost - lowest;
            if (hsv.s > 0)
            {
                suppression *= std::max(1 - hsv.s * 2, 0.0);
            }
            return middleMost - suppression * (std::abs(hsv.v - middle) / widest);
        }

        Color LuminosityOf(Color tint, double luminosity)
        {
            auto rgb = RgbOf(tint);
            if (luminosity >= 0)
            {
                return ColorOf(rgb, std::clamp(luminosity, 0.0, 1.0));
            }
            auto hsv = HsvOf(rgb);
            hsv.v = std::clamp(hsv.v, 0.125, 0.965);
            constexpr double least = 0.15;
            constexpr double most = 1.03;
            double mapped = (tint.A / 255.0) * (most - least) + least;
            return ColorOf(RgbOf(hsv), std::min(mapped, 1.0));
        }

        std::vector<uint32_t> NoisePixels()
        {
            constexpr std::pair<uint32_t, uint32_t> levels[] = {
                { 255, 1532 }, { 204, 9351 }, { 153, 22214 }, { 102, 22034 }, { 51, 9094 }, { 0, 1311 }
            };
            std::vector<uint32_t> pixels;
            pixels.reserve(NoiseSide * NoiseSide);
            for (auto [grey, count] : levels)
            {
                pixels.insert(pixels.end(), count, 0xff000000u | grey << 16 | grey << 8 | grey);
            }
            uint64_t state = 0x9e3779b97f4a7c15ull;
            for (size_t i = pixels.size() - 1; i > 0; --i)
            {
                state += 0x9e3779b97f4a7c15ull;
                uint64_t mixed = state;
                mixed = (mixed ^ (mixed >> 30)) * 0xbf58476d1ce4e5b9ull;
                mixed = (mixed ^ (mixed >> 27)) * 0x94d049bb133111ebull;
                mixed ^= mixed >> 31;
                std::swap(pixels[i], pixels[size_t(mixed % (i + 1))]);
            }
            return pixels;
        }
    }

    MaterialKit::MaterialKit(Compositor const& compositor, std::shared_ptr<Graphics> graphics) :
        m_compositor(compositor), m_graphics(std::move(graphics))
    {
    }

    MaterialKit::~MaterialKit()
    {
        if (m_replaced)
        {
            m_graphics->composition.RenderingDeviceReplaced(m_replaced);
        }
    }

    CompositionEffectFactory MaterialKit::Acrylic(bool opaque)
    {
        auto& factory = opaque ? m_opaque : m_translucent;
        if (factory)
        {
            return factory;
        }
        auto tint = FloodEffect(L"Tint", {});
        std::vector<winrt::hstring> animated{ L"Tint.Color" };
        EffectSource under = tint;
        if (!opaque)
        {
            EffectSource backdrop = CompositionEffectSourceParameter(L"Backdrop");
#ifdef WINUI3
            backdrop = OverEffect(FloodEffect(L"Fallback", {}), backdrop);
            animated.push_back(L"Fallback.Color");
#endif
            auto lit = BlendEffect(BlendMode::Color, BlurEffect(BlurAmount, true, backdrop), FloodEffect(L"Luminosity", {}));
            under = BlendEffect(BlendMode::Luminosity, lit, tint);
            animated.push_back(L"Luminosity.Color");
        }
        auto noise = OpacityEffect(NoiseOpacity, TileEffect(CompositionEffectSourceParameter(L"Noise")));
        factory = m_compositor.CreateEffectFactory(OverEffect(under, noise), std::move(animated));
        return factory;
    }

    CompositionEffectFactory MaterialKit::Blur()
    {
        if (!m_blur)
        {
            auto blurred = BlurEffect(BlurAmount, true, CompositionEffectSourceParameter(L"Backdrop"), BlurQuality::Speed);
            auto saturated = SaturationEffect(L"Saturated", 1, blurred);
            m_blur = m_compositor.CreateEffectFactory(OverEffect(saturated, FloodEffect(L"Tint", {})), { L"Saturated.Saturation", L"Tint.Color" });
        }
        return m_blur;
    }

    CompositionSurfaceBrush MaterialKit::Noise()
    {
        if (!m_noise)
        {
            if (!m_replaced)
            {
                m_replaced = m_graphics->composition.RenderingDeviceReplaced([this](auto&&, auto&&) { Draw(); });
            }
            m_noise = m_compositor.CreateSurfaceBrush();
            m_noise.Stretch(CompositionStretch::None);
            m_noise.HorizontalAlignmentRatio(0);
            m_noise.VerticalAlignmentRatio(0);
            Draw();
        }
        return m_noise;
    }

    void MaterialKit::Draw()
    {
        if (!m_surface)
        {
            m_surface = MakeSurface(m_graphics->composition, NoiseSide, NoiseSide);
        }
        auto pixels = NoisePixels();
        if (!m_surface || !Fill(*m_graphics, m_surface, NoiseSide, NoiseSide, pixels.data(), NoiseSide * 4))
        {
            m_graphics->Lose();
            return;
        }
        m_noise.Surface(m_surface);
    }

    AcrylicLook AcrylicLook::Of(LoomPresenterMaterial const& material)
    {
        auto tint = Argb(material.tint);
        double opacity = std::isfinite(material.tint_opacity) ? std::clamp(material.tint_opacity, 0.0, 1.0) : 1;
        bool given = material.luminosity_opacity >= 0;
        AcrylicLook look;
        look.tint = tint;
        look.tint.A = uint8_t(std::round(given ? tint.A * opacity : tint.A * opacity * TintOpacityModifier(tint)));
        auto original = tint;
        original.A = uint8_t(std::round(tint.A * opacity));
        look.luminosity = LuminosityOf(original, given ? material.luminosity_opacity : -1);
        look.fallback = Argb(material.fallback);
        look.fallback.A = 255;
        return look;
    }

    Acrylic::Acrylic(std::shared_ptr<MaterialKit> kit, AcrylicLook const& look) : m_kit(std::move(kit)), m_look(look)
    {
    }

    std::string Acrylic::Shape() const
    {
        return Opaque() ? "acrylic opaque" : "acrylic";
    }

    CompositionBrush Acrylic::Make(Compositor const& compositor) const
    {
        try
        {
            auto brush = m_kit->Acrylic(Opaque()).CreateBrush();
            brush.SetSourceParameter(L"Noise", m_kit->Noise());
            if (!Opaque())
            {
                brush.SetSourceParameter(L"Backdrop", compositor.CreateBackdropBrush());
            }
            Recolor(brush);
            return brush;
        }
        catch (...)
        {
            return nullptr;
        }
    }

    void Acrylic::Recolor(CompositionBrush const& brush) const
    {
        auto properties = brush.Properties();
        properties.InsertColor(L"Tint.Color", m_look.tint);
        if (!Opaque())
        {
            properties.InsertColor(L"Luminosity.Color", m_look.luminosity);
#ifdef WINUI3
            properties.InsertColor(L"Fallback.Color", m_look.fallback);
#endif
        }
    }

    Blur::Blur(std::shared_ptr<MaterialKit> kit, BlurLook const& look) : m_kit(std::move(kit)), m_look(look)
    {
    }

    std::string Blur::Shape() const
    {
        return "blur";
    }

    CompositionBrush Blur::Make(Compositor const& compositor) const
    {
        try
        {
            auto brush = m_kit->Blur().CreateBrush();
            brush.SetSourceParameter(L"Backdrop", compositor.CreateBackdropBrush());
            Recolor(brush);
            return brush;
        }
        catch (...)
        {
            return nullptr;
        }
    }

    void Blur::Recolor(CompositionBrush const& brush) const
    {
        auto properties = brush.Properties();
        properties.InsertScalar(L"Saturated.Saturation", m_look.saturation);
        properties.InsertColor(L"Tint.Color", m_look.tint);
    }

    std::optional<MaterialLook> LookOf(LoomPresenterMaterial const& material)
    {
        switch (material.kind)
        {
        case LOOM_PRESENTER_MATERIAL_ACRYLIC:
            return AcrylicLook::Of(material);
        case LOOM_PRESENTER_MATERIAL_BLUR:
            if (std::isfinite(material.saturation))
            {
                return BlurLook{ Argb(material.tint), float(std::clamp(material.saturation, 0.0, MostSaturation)) };
            }
            return std::nullopt;
        default:
            return std::nullopt;
        }
    }

    std::optional<std::vector<OwnedMaterial>> LooksOf(LoomPresenterMaterial const* materials, size_t count)
    {
        if (count && !materials)
        {
            return std::nullopt;
        }
        std::vector<OwnedMaterial> owned;
        owned.reserve(count);
        for (size_t i = 0; i < count; ++i)
        {
            auto const& one = materials[i];
            auto look = LookOf(one);
            if (!one.name.size || !one.name.data || !look)
            {
                return std::nullopt;
            }
            owned.push_back({ std::string(one.name.data, one.name.size), *look });
        }
        return owned;
    }

    std::shared_ptr<Material const> MaterialOf(std::shared_ptr<MaterialKit> const& kit, MaterialLook const& look)
    {
        if (auto const* blur = std::get_if<BlurLook>(&look))
        {
            return std::make_shared<Blur const>(kit, *blur);
        }
        return std::make_shared<Acrylic const>(kit, std::get<AcrylicLook>(look));
    }

    EffectsPolicy::~EffectsPolicy()
    {
        try
        {
            Stop();
        }
        catch (...)
        {
        }
    }

    void EffectsPolicy::Begin()
    {
        if (m_settings)
        {
            return;
        }
        m_settings = winrt::Windows::UI::ViewManagement::UISettings();
        try
        {
#ifdef WINUI3
            m_capabilities = CompositionCapabilities();
#else
            m_capabilities = CompositionCapabilities::GetForCurrentView();
#endif
        }
        catch (...)
        {
            m_capabilities = nullptr;
        }
    }

    bool EffectsPolicy::On()
    {
        try
        {
            Begin();
            using namespace winrt::Windows::System::Power;
            return m_capabilities && m_capabilities.AreEffectsFast() && PowerManager::EnergySaverStatus() != EnergySaverStatus::On &&
                winrt::Windows::UI::ViewManagement::UISettings().AdvancedEffectsEnabled();
        }
        catch (...)
        {
            return false;
        }
    }

    void EffectsPolicy::Watch(std::function<void()> changed)
    {
        if (m_changed)
        {
            return;
        }
        m_changed = std::make_shared<std::function<void()>>(std::move(changed));
        auto heard = [queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread(), changed = std::weak_ptr(m_changed)](
                         auto const&, auto const&) {
            queue.TryEnqueue(winrt::UIDispatching::DispatcherQueuePriority::Low, [changed] {
                if (auto kept = changed.lock())
                {
                    (*kept)();
                }
            });
        };
        try
        {
            Begin();
            m_advanced = m_settings.AdvancedEffectsEnabledChanged(winrt::auto_revoke, heard);
            m_saver = winrt::Windows::System::Power::PowerManager::EnergySaverStatusChanged(winrt::auto_revoke, heard);
            if (m_capabilities)
            {
                m_fast = m_capabilities.Changed(heard);
            }
        }
        catch (...)
        {
        }
    }

    void EffectsPolicy::Stop()
    {
        m_advanced.revoke();
        m_saver.revoke();
        if (m_fast)
        {
            m_capabilities.Changed(std::exchange(m_fast, {}));
        }
        m_changed.reset();
    }
}
