#pragma once

#include <windows.h>
#include <unknwn.h>

#undef GetCurrentTime

#include "UIFlavor.h"

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.System.h>
#include <winrt/Windows.UI.Core.h>
#include <winrt/Windows.UI.Text.h>
#include <winrt/Windows.UI.ViewManagement.h>

#ifdef WINUI3
#include <winrt/Microsoft.UI.Dispatching.h>
#include <winrt/Microsoft.UI.Input.h>
#include <winrt/Microsoft.UI.Xaml.Automation.Peers.h>
#include <winrt/Microsoft.UI.Xaml.Automation.Provider.h>
#include <winrt/Microsoft.UI.Xaml.Automation.h>
#include <winrt/Microsoft.UI.Xaml.Controls.Primitives.h>
#include <winrt/Microsoft.UI.Xaml.Controls.h>
#include <winrt/Microsoft.UI.Xaml.Hosting.h>
#include <winrt/Microsoft.UI.Xaml.Input.h>
#include <winrt/Microsoft.UI.Xaml.Markup.h>
#include <winrt/Microsoft.UI.Xaml.Media.h>
#include <winrt/Microsoft.UI.Xaml.h>
#else
#include <winrt/Windows.Devices.Input.h>
#include <winrt/Windows.UI.Input.h>
#include <winrt/Windows.UI.Xaml.Automation.Peers.h>
#include <winrt/Windows.UI.Xaml.Automation.Provider.h>
#include <winrt/Windows.UI.Xaml.Automation.h>
#include <winrt/Windows.UI.Xaml.Controls.Primitives.h>
#include <winrt/Windows.UI.Xaml.Controls.h>
#include <winrt/Windows.UI.Xaml.Hosting.h>
#include <winrt/Windows.UI.Xaml.Input.h>
#include <winrt/Windows.UI.Xaml.Markup.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Xaml.h>
#endif

namespace winrt
{
#ifdef WINUI3
    namespace UIXaml = Microsoft::UI::Xaml;
    namespace UIInput = Microsoft::UI::Input;
    namespace UIDispatching = Microsoft::UI::Dispatching;
    namespace UIColors = Windows::UI;
    using UIPointerKind = Microsoft::UI::Input::PointerDeviceType;
#else
    namespace UIXaml = Windows::UI::Xaml;
    namespace UIInput = Windows::UI::Input;
    namespace UIDispatching = Windows::System;
    namespace UIColors = Windows::UI;
    using UIPointerKind = Windows::Devices::Input::PointerDeviceType;
#endif
    namespace UIControls = UIXaml::Controls;
    namespace UIXamlInput = UIXaml::Input;
    namespace UIHosting = UIXaml::Hosting;
    namespace UIMedia = UIXaml::Media;
    namespace UIAutomation = UIXaml::Automation;
    namespace UIPeers = UIXaml::Automation::Peers;
    namespace UIProvider = UIXaml::Automation::Provider;
}
