#pragma once

#ifdef WINUI3
#include <winrt/Microsoft.UI.Composition.h>
#else
#include <winrt/Windows.UI.Composition.h>
#endif

namespace winrt
{
#ifdef WINUI3
    namespace UIComposition = Microsoft::UI::Composition;
#else
    namespace UIComposition = Windows::UI::Composition;
#endif
}
