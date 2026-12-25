#pragma once

#ifdef WINUI3
#include <winrt/Microsoft.Graphics.DirectX.h>
#include <winrt/Microsoft.UI.Composition.h>
#include <winrt/Microsoft.UI.Composition.Interactions.h>
#include <winrt/Microsoft.UI.Composition.Interop.h>
#include <winrt/Microsoft.UI.Dispatching.h>
#else
#include <windows.ui.composition.interop.h>
#include <winrt/Windows.Graphics.DirectX.h>
#include <winrt/Windows.System.h>
#include <winrt/Windows.UI.Composition.Interactions.h>
#include <winrt/Windows.UI.Composition.h>
#endif

namespace winrt
{
#ifdef WINUI3
    namespace UIComposition = Microsoft::UI::Composition;
    namespace UIInteractions = Microsoft::UI::Composition::Interactions;
    namespace UICompositionInterop = Microsoft::UI::Composition;
    namespace GraphicsDirectX = Microsoft::Graphics::DirectX;
    namespace UIDispatching = Microsoft::UI::Dispatching;
#else
    namespace UIComposition = Windows::UI::Composition;
    namespace UIInteractions = Windows::UI::Composition::Interactions;
    namespace UICompositionInterop = ::ABI::Windows::UI::Composition;
    namespace GraphicsDirectX = Windows::Graphics::DirectX;
    namespace UIDispatching = Windows::System;
#endif
}
