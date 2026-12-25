#include "Shared.h"

#include "Stage.h"

#include <windowsx.h>
#include <windows.ui.composition.interop.h>
#include <winrt/Windows.UI.Composition.Desktop.h>

#include <cstdio>
#include <memory>
#include <optional>

using namespace winrt::Windows::UI::Composition;

namespace
{
    using namespace loom;
    using namespace loom::harness;

    struct Window
    {
        winrt::Windows::System::DispatcherQueueController controller{ nullptr };
        Compositor compositor{ nullptr };
        Desktop::DesktopWindowTarget target{ nullptr };
        SpriteVisual root{ nullptr };
        ContainerVisual page{ nullptr };
        std::unique_ptr<Stage> stage = std::make_unique<Stage>();
        std::optional<LoomPointer> captured;
        uint32_t width = 0;
        uint32_t height = 0;

        ~Window()
        {
            stage.reset();
            page = nullptr;
            root = nullptr;
            target = nullptr;
            compositor = nullptr;
            try
            {
                Stop(controller);
            }
            catch (...)
            {
            }
        }
    };

    void Resize(Window& window)
    {
        RECT client{};
        GetClientRect(window.stage->handle, &client);
        window.width = uint32_t(client.right - client.left);
        window.height = uint32_t(client.bottom - client.top);
        double scale = double(GetDpiForWindow(window.stage->handle)) / 96.0;
        window.root.Size({ float(window.width), float(window.height) });
        window.page.Scale({ float(scale), float(scale), 1.0f });
        window.stage->Resize(window.width / scale, window.height / scale, scale);
    }

    HCURSOR CursorOf(LoomCursor cursor)
    {
        wchar_t const* const names[] = { IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZEWE, IDC_SIZENS };
        return LoadCursorW(nullptr, names[cursor < std::size(names) ? cursor : 0]);
    }

    bool Pointed(Window& window, UINT message, WPARAM wide, LPARAM long_)
    {
        auto& stage = *window.stage;
        LoomPointer pointer{};
        pointer.id = GET_POINTERID_WPARAM(wide);
        pointer.modifiers = Stage::Modifiers();
        pointer.time = Now();
        pointer.action = LOOM_POINTER_MOVE;
        POINTER_INFO info{};
        if (message == WM_POINTERCAPTURECHANGED)
        {
            if (window.captured && window.captured->id == pointer.id)
            {
                pointer.kind = window.captured->kind;
                pointer.action = LOOM_POINTER_CANCEL;
                window.captured.reset();
                stage.Point(pointer);
            }
            return true;
        }
        if (!GetPointerInfo(pointer.id, &info))
        {
            return false;
        }
        pointer.kind = info.pointerType == PT_TOUCH ? LOOM_POINTER_TOUCH : info.pointerType == PT_PEN ? LOOM_POINTER_PEN : LOOM_POINTER_MOUSE;
        POINT at{ GET_X_LPARAM(long_), GET_Y_LPARAM(long_) };
        ScreenToClient(stage.handle, &at);
        pointer.position = { at.x / stage.scale, at.y / stage.scale };
        if (message == WM_POINTERWHEEL || message == WM_POINTERHWHEEL)
        {
            double notches = GET_WHEEL_DELTA_WPARAM(wide) / double(WHEEL_DELTA);
            pointer.action = LOOM_POINTER_WHEEL;
            pointer.wheel = message == WM_POINTERWHEEL ? LoomPoint{ 0, -notches } : LoomPoint{ notches, 0 };
            stage.Wheel(pointer);
            return true;
        }
        if (message == WM_POINTERLEAVE)
        {
            pointer.action = LOOM_POINTER_LEAVE;
            stage.Point(pointer);
            return true;
        }
        auto change = info.ButtonChangeType;
        if (change >= POINTER_CHANGE_FIRSTBUTTON_DOWN && change <= POINTER_CHANGE_THIRDBUTTON_UP)
        {
            int which = change - POINTER_CHANGE_FIRSTBUTTON_DOWN;
            pointer.button = LoomButton(which / 2);
            pointer.action = which % 2 == 0 ? LOOM_POINTER_DOWN : LOOM_POINTER_UP;
            if (pointer.kind == LOOM_POINTER_MOUSE && pointer.action == LOOM_POINTER_DOWN)
            {
                SetCapture(stage.handle);
                window.captured = pointer;
            }
        }
        stage.Point(pointer);
        if (window.captured && window.captured->id == pointer.id && pointer.action == LOOM_POINTER_UP && !IS_POINTER_INCONTACT_WPARAM(wide))
        {
            window.captured.reset();
            ReleaseCapture();
        }
        return true;
    }

    LRESULT CALLBACK Procedure(HWND handle, UINT message, WPARAM wide, LPARAM long_)
    {
        auto* window = reinterpret_cast<Window*>(GetWindowLongPtrW(handle, GWLP_USERDATA));
        switch (message)
        {
        case WM_SIZE:
            if (window)
            {
                Resize(*window);
            }
            return 0;
        case WM_DPICHANGED:
        {
            auto const* suggested = reinterpret_cast<RECT const*>(long_);
            SetWindowPos(handle, nullptr, suggested->left, suggested->top, suggested->right - suggested->left,
                suggested->bottom - suggested->top, SWP_NOZORDER | SWP_NOACTIVATE);
            return 0;
        }
        case WM_SETCURSOR:
            if (window && LOWORD(long_) == HTCLIENT)
            {
                SetCursor(CursorOf(window->stage->cursor));
                return TRUE;
            }
            break;
        case WM_POINTERDOWN:
        case WM_POINTERUP:
        case WM_POINTERUPDATE:
        case WM_POINTERLEAVE:
        case WM_POINTERWHEEL:
        case WM_POINTERHWHEEL:
        case WM_POINTERCAPTURECHANGED:
            if (window && Pointed(*window, message, wide, long_))
            {
                return 0;
            }
            break;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
        default:
            if (window && window->stage->Handle(message, wide, long_))
            {
                return 0;
            }
            break;
        }
        return DefWindowProcW(handle, message, wide, long_);
    }

    int Run(LoomString path, bool saved, bool controls, double exit_after, LoomString capture)
    {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        EnableMouseInPointer(TRUE);

        auto window = std::make_unique<Window>();
        auto& stage = *window->stage;
        stage.controls = controls;
        window->controller = Start();
        if (!stage.Open(path, saved) || !stage.Create(GetModuleHandleW(nullptr), Procedure, WS_EX_NOREDIRECTIONBITMAP, path))
        {
            return 1;
        }

        window->compositor = Compositor();
        auto interop = window->compositor.as<ABI::Windows::UI::Composition::Desktop::ICompositorDesktopInterop>();
        winrt::check_hresult(interop->CreateDesktopWindowTarget(stage.handle, false,
            reinterpret_cast<ABI::Windows::UI::Composition::Desktop::IDesktopWindowTarget**>(winrt::put_abi(window->target))));
        window->root = window->compositor.CreateSpriteVisual();
        window->root.Brush(window->compositor.CreateColorBrush({ 255, 255, 255, 255 }));
        window->page = window->compositor.CreateContainerVisual();
        window->root.Children().InsertAtTop(window->page);
        window->target.Root(window->root);
        stage.cursor_changed = [&](LoomCursor cursor) {
            POINT at{};
            if (GetCursorPos(&at) && WindowFromPoint(at) == stage.handle)
            {
                SetCursor(CursorOf(cursor));
            }
        };
        stage.Draw(window->compositor, window->page);

        SetWindowLongPtrW(stage.handle, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(window.get()));
        Resize(*window);
        ShowWindow(stage.handle, SW_SHOWNOACTIVATE);
        return stage.Loop(exit_after, [&] {
            if (capture.size > 0)
            {
                SavePng(harness::Capture(window->root, window->width, window->height), Wide(capture));
                DestroyWindow(stage.handle);
                capture = {};
            }
        });
    }
}

extern "C" int loom_windows_run(LoomString path, bool saved, bool controls, double exit_after, LoomString capture)
{
    try
    {
        return Run(path, saved, controls, exit_after, capture);
    }
    catch (winrt::hresult_error const& e)
    {
        std::fprintf(stderr, "0x%08x %ls\n", uint32_t(e.code()), e.message().c_str());
        return 1;
    }
    catch (std::exception const& e)
    {
        std::fprintf(stderr, "%s\n", e.what());
        return 1;
    }
}
