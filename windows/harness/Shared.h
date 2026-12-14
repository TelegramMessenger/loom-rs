#pragma once

#include <windows.h>
#include <DispatcherQueue.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.System.h>
#include <winrt/Windows.UI.Composition.h>

#include "Harness.h"
#include "Reference.h"

#include <string>
#include <string_view>

namespace loom
{
    enum class BoxWay;
}

namespace loom::harness
{
    constexpr LoomColor Background = 0xffffffffu;

    winrt::Windows::System::DispatcherQueueController Start();
    void Stop(winrt::Windows::System::DispatcherQueueController& controller);
    void Pump();
    void Fail(std::string message);
    LoomApp const& FixedApp();
    LoomTheme const& FixedTheme();
    double Now();
    double Utc();
    DWORD DwmProcess();
    BoxWay CurrentBoxWay();
    std::wstring Wide(LoomString text);
    LoomString Text(std::string_view text);
    void SetImageFolder(std::wstring folder);
    Images const& FolderImages();

    Picture Capture(winrt::Windows::UI::Composition::Visual const& visual, uint32_t width, uint32_t height);
    uint64_t Watch(winrt::Windows::UI::Composition::Visual const& visual, double seconds);
    void SavePng(Picture const& picture, std::wstring const& path);
}
