#pragma once

#include "Content.h"
#include "EngineView.h"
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
    bool MeasureWith(loom::Texts& texts, LoomMeasure const* what, LoomPoint* size);
    uint32_t TextAtWith(loom::Texts& texts, LoomText const* text, LoomPoint size, LoomPoint point);
    void ForgetWith(loom::Texts& texts, uint64_t layout);
    bool Hear(EngineView view, Renderer& renderer, double now, std::function<void(LoomId, double, double)> const& moved = {});
    void Obey(EngineView view, Renderer& renderer, std::function<void(std::string const&)> const& heard = {},
        std::function<void(LoomId)> const& focused = {});
    LoomTheme const& FixedTheme();
    double Now();
    double Utc();
    void Pump();
    std::wstring Wide(LoomString text);
    LoomString Text(std::string_view text);
    void SetImageFolder(std::wstring folder);
    Images const& FolderImages();
}
