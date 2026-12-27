#pragma once

#include "Content.h"
#include "Engine.h"
#include "loom.h"

#include <functional>
#include <string>
#include <string_view>

namespace loom
{
    class Renderer;
    class Texts;
}

namespace loom::harness
{
    LoomApp AppFor(loom::Texts& texts);
    void MeasureWith(loom::Texts& texts, LoomText const* text, LoomTextSize* size);
    bool MeasureWith(loom::Texts& texts, LoomMeasure const* what, LoomTextSize* size);
    uint32_t TextAtWith(loom::Texts& texts, LoomText const* text, LoomPoint size, LoomPoint point);
    void ForgetWith(loom::Texts& texts, uint64_t layout);
    bool Hear(EnginePort port, Renderer& renderer, double now, std::function<void(LoomId, double, double)> const& moved = {});
    void Obey(Engine& engine, Renderer& renderer, std::function<void(std::string const&)> const& heard = {},
        std::function<void(LoomId)> const& focused = {});
    LoomEnvironment const& FixedEnvironment();
    LoomRootSettings SettingsAt(double scale);
    double Now();
    double Utc();
    void Pump();
    std::wstring Wide(LoomString text);
    LoomString Text(std::string_view text);
    void SetImageFolder(std::wstring folder);
    Images const& FolderImages();
}
