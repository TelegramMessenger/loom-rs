#pragma once

#include "XamlFlavor.h"

#include "Engine.h"

#include <optional>

namespace loom
{
    bool IsInWindow(winrt::UIXaml::FrameworkElement const& element);
    bool IsScrolled(winrt::UIXaml::FrameworkElement const& element);
    LoomRect PlaceOf(winrt::UIXaml::FrameworkElement const& element);

    struct Clipper
    {
        winrt::UIXaml::FrameworkElement element{ nullptr };
        LoomRect area{};
    };

    Clipper ClipperOf(winrt::UIXaml::FrameworkElement const& element);
    bool IsInside(winrt::UIXaml::FrameworkElement const& element, winrt::UIXaml::FrameworkElement const& around);
    bool IsInside(LoomRect const& place, LoomRect const& around);

    class Raised
    {
    public:
        void Above(winrt::UIXaml::FrameworkElement const& element, winrt::UIXaml::FrameworkElement const& other);
        void Lower();

    private:
        winrt::weak_ref<winrt::UIXaml::UIElement> m_branch;
        winrt::Windows::Foundation::IInspectable m_before{ nullptr };
        int m_order = 0;
    };
}
