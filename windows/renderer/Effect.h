#pragma once

#include <unknwn.h>

#include <winrt/Windows.Graphics.Effects.h>
#include <winrt/Windows.UI.h>

#include <cstdint>

namespace loom
{
    using EffectSource = winrt::Windows::Graphics::Effects::IGraphicsEffectSource;
    using GraphicsEffect = winrt::Windows::Graphics::Effects::IGraphicsEffect;

    enum class BlendMode : uint32_t
    {
        Color = 22,
        Luminosity = 23,
    };

    enum class BlurQuality : uint32_t
    {
        Speed = 0,
        Balanced = 1,
    };

    GraphicsEffect BlurEffect(float amount, bool hard, EffectSource const& source, BlurQuality quality = BlurQuality::Balanced);
    GraphicsEffect SaturationEffect(winrt::hstring const& name, float saturation, EffectSource const& source);
    GraphicsEffect FloodEffect(winrt::hstring const& name, winrt::Windows::UI::Color color);
    GraphicsEffect BlendEffect(BlendMode mode, EffectSource const& background, EffectSource const& foreground);
    GraphicsEffect OverEffect(EffectSource const& under, EffectSource const& over);
    GraphicsEffect OpacityEffect(float opacity, EffectSource const& source);
    GraphicsEffect TileEffect(EffectSource const& source);
}
