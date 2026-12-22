#pragma once

#include <windows.h>
#include <DispatcherQueue.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.System.h>
#include <winrt/Windows.UI.Composition.h>

#include "Harness.h"
#include "Host.h"
#include "Reference.h"

#include <string>

namespace loom::harness
{
    constexpr LoomColor Background = 0xffffffffu;

    winrt::Windows::System::DispatcherQueueController Start();
    void Stop(winrt::Windows::System::DispatcherQueueController& controller);
    void Fail(std::string message);
    uint32_t TextWayValue();
    DWORD DwmProcess();
    uint64_t DwmCycles();
    double ThreadSeconds();

    Picture Capture(winrt::Windows::UI::Composition::Visual const& visual, uint32_t width, uint32_t height);
    uint64_t Watch(winrt::Windows::UI::Composition::Visual const& visual, double seconds);
    void SavePng(Picture const& picture, std::wstring const& path);
}
