#pragma once

#include "Host.h"
#include "Pointer.h"
#include "Renderer.h"
#include "Text.h"

#include <cmath>
#include <functional>
#include <memory>
#include <string>

namespace loom::harness
{
    class Stage
    {
    public:
        Stage() = default;
        ~Stage();

        Stage(Stage const&) = delete;
        Stage& operator=(Stage const&) = delete;

        bool Open(LoomString path, bool saved);
        bool Create(HINSTANCE instance, WNDPROC procedure, DWORD style, LoomString path);
        void Draw(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::ContainerVisual const& page);
        void Resize(double width, double height, double scale);
        void Close();
        int Loop(double exit_after, std::function<void()> const& drawn);
        bool Handle(UINT message, WPARAM wide);
        LoomPointerResult Point(LoomPointer const& pointer, Redirect const& redirect = {});
        void Wheel(LoomPointer const& pointer);

        static LoomModifiers Modifiers();

        HWND handle = nullptr;
        double scale = 1;
        bool logs = false;
        LoomCursor cursor = LOOM_CURSOR_ARROW;
        std::function<void(LoomCursor)> cursor_changed;

    private:
        bool Update();
        void Log(std::string const& text) const;
        void Tip(double now);
        void HideTip();

        std::shared_ptr<Graphics> m_graphics;
        std::unique_ptr<Renderer> m_renderer;
        std::unique_ptr<Pointers> m_pointers;
        std::unique_ptr<loom::Texts> m_texts;
        LoomApp m_app{};
        LoomView* m_view = nullptr;
        bool m_saved = false;
        bool m_dirty = true;
        double m_next = INFINITY;
        double m_retry = INFINITY;
        HWND m_tip = nullptr;
        LoomId m_tip_item = 0;
        std::wstring m_tip_text;
        double m_tip_due = INFINITY;
    };
}
