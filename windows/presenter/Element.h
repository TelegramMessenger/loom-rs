#pragma once

#include "XamlFlavor.h"

#include <memory>

namespace loom
{
    class Presenter;
    class WindowPart;

    struct MadeElement
    {
        Presenter* presenter = nullptr;
        winrt::UIControls::Panel element{ nullptr };
    };

    MadeElement MakeElement(std::shared_ptr<WindowPart> window);
}
