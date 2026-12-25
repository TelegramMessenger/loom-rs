#include "Effect.h"

#include <d2d1_1.h>
#include <d2d1effects_2.h>
#include <windows.graphics.effects.interop.h>
#include <winrt/Windows.Foundation.h>

#include <cwchar>
#include <utility>
#include <vector>

namespace loom
{
    namespace
    {
        using winrt::Windows::Foundation::IInspectable;
        using winrt::Windows::Foundation::PropertyValue;
        using Mapping = ABI::Windows::Graphics::Effects::GRAPHICS_EFFECT_PROPERTY_MAPPING;

        struct Named
        {
            wchar_t const* name;
            UINT index;
            Mapping mapping;
        };

        struct Effect : winrt::implements<Effect, GraphicsEffect, EffectSource, ABI::Windows::Graphics::Effects::IGraphicsEffectD2D1Interop>
        {
            Effect(GUID id, std::vector<EffectSource> sources, std::vector<IInspectable> properties, std::vector<Named> named = {}) :
                m_id(id), m_sources(std::move(sources)), m_properties(std::move(properties)), m_named(std::move(named))
            {
            }

            winrt::hstring Name()
            {
                return m_name;
            }

            void Name(winrt::hstring const& name)
            {
                m_name = name;
            }

            HRESULT __stdcall GetEffectId(GUID* id) noexcept override
            {
                *id = m_id;
                return S_OK;
            }

            HRESULT __stdcall GetNamedPropertyMapping(LPCWSTR name, UINT* index, Mapping* mapping) noexcept override
            {
                for (auto const& one : m_named)
                {
                    if (_wcsicmp(one.name, name) == 0)
                    {
                        *index = one.index;
                        *mapping = one.mapping;
                        return S_OK;
                    }
                }
                return E_INVALIDARG;
            }

            HRESULT __stdcall GetPropertyCount(UINT* count) noexcept override
            {
                *count = UINT(m_properties.size());
                return S_OK;
            }

            HRESULT __stdcall GetProperty(UINT index, ABI::Windows::Foundation::IPropertyValue** value) noexcept override
            {
                if (index >= m_properties.size())
                {
                    return E_INVALIDARG;
                }
                auto typed = m_properties[index].as<winrt::Windows::Foundation::IPropertyValue>();
                *value = reinterpret_cast<ABI::Windows::Foundation::IPropertyValue*>(winrt::detach_abi(typed));
                return S_OK;
            }

            HRESULT __stdcall GetSource(UINT index, ABI::Windows::Graphics::Effects::IGraphicsEffectSource** source) noexcept override
            {
                if (index >= m_sources.size())
                {
                    return E_INVALIDARG;
                }
                auto copy = m_sources[index];
                *source = reinterpret_cast<ABI::Windows::Graphics::Effects::IGraphicsEffectSource*>(winrt::detach_abi(copy));
                return S_OK;
            }

            HRESULT __stdcall GetSourceCount(UINT* count) noexcept override
            {
                *count = UINT(m_sources.size());
                return S_OK;
            }

            GUID m_id;
            std::vector<EffectSource> m_sources;
            std::vector<IInspectable> m_properties;
            std::vector<Named> m_named;
            winrt::hstring m_name;
        };
    }

    GraphicsEffect BlurEffect(float amount, bool hard, EffectSource const& source, BlurQuality quality)
    {
        return winrt::make<Effect>(CLSID_D2D1GaussianBlur, std::vector{ source },
            std::vector{ PropertyValue::CreateSingle(amount), PropertyValue::CreateUInt32(uint32_t(quality)),
                PropertyValue::CreateUInt32(hard ? D2D1_BORDER_MODE_HARD : D2D1_BORDER_MODE_SOFT) });
    }

    GraphicsEffect SaturationEffect(winrt::hstring const& name, float saturation, EffectSource const& source)
    {
        auto effect = winrt::make<Effect>(CLSID_D2D1Saturation, std::vector{ source }, std::vector{ PropertyValue::CreateSingle(saturation) },
            std::vector{ Named{ L"Saturation", D2D1_SATURATION_PROP_SATURATION, ABI::Windows::Graphics::Effects::GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT } });
        effect.Name(name);
        return effect;
    }

    GraphicsEffect FloodEffect(winrt::hstring const& name, winrt::Windows::UI::Color color)
    {
        float const channels[] = { color.R / 255.0f, color.G / 255.0f, color.B / 255.0f, color.A / 255.0f };
        auto effect = winrt::make<Effect>(CLSID_D2D1Flood, std::vector<EffectSource>{}, std::vector{ PropertyValue::CreateSingleArray(channels) },
            std::vector{ Named{ L"Color", D2D1_FLOOD_PROP_COLOR, ABI::Windows::Graphics::Effects::GRAPHICS_EFFECT_PROPERTY_MAPPING_COLOR_TO_VECTOR4 } });
        effect.Name(name);
        return effect;
    }

    GraphicsEffect BlendEffect(BlendMode mode, EffectSource const& background, EffectSource const& foreground)
    {
        return winrt::make<Effect>(CLSID_D2D1Blend, std::vector{ background, foreground }, std::vector{ PropertyValue::CreateUInt32(uint32_t(mode)) });
    }

    GraphicsEffect OverEffect(EffectSource const& under, EffectSource const& over)
    {
        return winrt::make<Effect>(
            CLSID_D2D1Composite, std::vector{ under, over }, std::vector{ PropertyValue::CreateUInt32(D2D1_COMPOSITE_MODE_SOURCE_OVER) });
    }

    GraphicsEffect OpacityEffect(float opacity, EffectSource const& source)
    {
        return winrt::make<Effect>(CLSID_D2D1Opacity, std::vector{ source }, std::vector{ PropertyValue::CreateSingle(opacity) });
    }

    GraphicsEffect TileEffect(EffectSource const& source)
    {
        return winrt::make<Effect>(CLSID_D2D1Border, std::vector{ source },
            std::vector{ PropertyValue::CreateUInt32(D2D1_BORDER_EDGE_MODE_WRAP), PropertyValue::CreateUInt32(D2D1_BORDER_EDGE_MODE_WRAP) });
    }
}
