#pragma once

#include <windows.h>
#include <unknwn.h>

#undef GetCurrentTime

#include "UIFlavor.h"

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.UI.Text.h>
#include <winrt/Windows.UI.ViewManagement.h>

#include <winrt/Microsoft.UI.Content.h>
#include <winrt/Microsoft.UI.Input.h>
#include <winrt/Microsoft.UI.Windowing.h>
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

namespace winrt
{
    namespace UIXaml = Microsoft::UI::Xaml;
    namespace UIInput = Microsoft::UI::Input;
    namespace UIColors = Windows::UI;
    using UIPointerKind = Microsoft::UI::Input::PointerDeviceType;
    namespace UIControls = UIXaml::Controls;
    namespace UIXamlInput = UIXaml::Input;
    namespace UIHosting = UIXaml::Hosting;
    namespace UIMedia = UIXaml::Media;
    namespace UIAutomation = UIXaml::Automation;
    namespace UIPeers = UIXaml::Automation::Peers;
    namespace UIProvider = UIXaml::Automation::Provider;
}
