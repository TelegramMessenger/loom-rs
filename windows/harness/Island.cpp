#include <windows.h>
#include <unknwn.h>

#include "Stage.h"

#include <winrt/Microsoft.UI.Content.h>
#include <winrt/Microsoft.UI.Dispatching.h>
#include <winrt/Microsoft.UI.Input.h>
#include <winrt/Windows.System.h>
#include <winrt/Windows.UI.Core.h>
#include <winrt/Microsoft.UI.Interop.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.h>

#include <cstdio>
#include <memory>

namespace
{
    using namespace loom;
    using namespace loom::harness;
    using namespace winrt::Microsoft::UI::Composition;
    using namespace winrt::Microsoft::UI::Content;
    using namespace winrt::Microsoft::UI::Input;

    struct Island
    {
        winrt::Microsoft::UI::Dispatching::DispatcherQueueController controller{ nullptr };
        Compositor compositor{ nullptr };
        SpriteVisual root{ nullptr };
        ContainerVisual page{ nullptr };
        ContentIsland island{ nullptr };
        DesktopChildSiteBridge bridge{ nullptr };
        InputPointerSource source{ nullptr };
        InputKeyboardSource keys{ nullptr };
        InputFocusController focus{ nullptr };
        std::unique_ptr<Stage> stage = std::make_unique<Stage>();

        ~Island()
        {
            stage.reset();
            source = nullptr;
            keys = nullptr;
            focus = nullptr;
            if (bridge)
            {
                bridge.Close();
            }
            page = nullptr;
            root = nullptr;
            compositor = nullptr;
            if (controller)
            {
                controller.ShutdownQueue();
            }
        }
    };

    void Resize(Island& island)
    {
        RECT client{};
        GetClientRect(island.stage->handle, &client);
        double scale = double(GetDpiForWindow(island.stage->handle)) / 96.0;
        island.stage->Resize(client.right / scale, client.bottom / scale, scale);
    }

    double TimeOf(PointerPoint const& point)
    {
        double now = Now();
        double then = double(point.Timestamp()) / 1e6;
        return then <= now && now - then < 1 ? then : now;
    }

    LoomPointer PointerOf(PointerPoint const& point)
    {
        LoomPointer pointer{};
        auto kind = point.PointerDeviceType();
        pointer.kind = kind == PointerDeviceType::Touch ? LOOM_POINTER_TOUCH
            : kind == PointerDeviceType::Pen            ? LOOM_POINTER_PEN
                                                        : LOOM_POINTER_MOUSE;
        pointer.id = point.PointerId();
        pointer.modifiers = Stage::Modifiers();
        pointer.position = { point.Position().X, point.Position().Y };
        pointer.time = TimeOf(point);
        return pointer;
    }

    void Press(LoomPointer& pointer, PointerUpdateKind kind)
    {
        switch (kind)
        {
        case PointerUpdateKind::LeftButtonPressed:
        case PointerUpdateKind::RightButtonPressed:
        case PointerUpdateKind::MiddleButtonPressed:
            pointer.action = LOOM_POINTER_DOWN;
            break;
        case PointerUpdateKind::LeftButtonReleased:
        case PointerUpdateKind::RightButtonReleased:
        case PointerUpdateKind::MiddleButtonReleased:
            pointer.action = LOOM_POINTER_UP;
            break;
        default:
            break;
        }
        bool right = kind == PointerUpdateKind::RightButtonPressed || kind == PointerUpdateKind::RightButtonReleased;
        bool middle = kind == PointerUpdateKind::MiddleButtonPressed || kind == PointerUpdateKind::MiddleButtonReleased;
        pointer.button = right ? LOOM_BUTTON_RIGHT : middle ? LOOM_BUTTON_MIDDLE : LOOM_BUTTON_LEFT;
    }

    void Listen(Island& island)
    {
        auto& stage = *island.stage;
        auto pointed = [&stage](InputPointerSource const&, PointerEventArgs const& args) {
            auto point = args.CurrentPoint();
            auto pointer = PointerOf(point);
            Press(pointer, point.Properties().PointerUpdateKind());
            stage.Point(pointer, [&](LoomId, winrt::UIInteractions::VisualInteractionSource const& source) { source.TryRedirectForManipulation(point); });
        };
        auto away = [&stage](LoomPointerAction action) {
            return [&stage, action](InputPointerSource const&, PointerEventArgs const& args) {
                auto pointer = PointerOf(args.CurrentPoint());
                pointer.action = action;
                stage.Point(pointer);
            };
        };
        island.source.PointerPressed(pointed);
        island.source.PointerMoved(pointed);
        island.source.PointerReleased(pointed);
        island.source.PointerExited(away(LOOM_POINTER_LEAVE));
        island.source.PointerCaptureLost(away(LOOM_POINTER_CANCEL));
        island.source.PointerRoutedAway(away(LOOM_POINTER_CANCEL));
        stage.cursor_changed = [&island](LoomCursor cursor) {
            constexpr InputSystemCursorShape shapes[] = { InputSystemCursorShape::Arrow, InputSystemCursorShape::Hand,
                InputSystemCursorShape::IBeam, InputSystemCursorShape::SizeWestEast, InputSystemCursorShape::SizeNorthSouth };
            island.source.Cursor(InputSystemCursor::Create(shapes[cursor < std::size(shapes) ? cursor : 0]));
        };
    }

    void ListenToKeys(Island& island)
    {
        auto& stage = *island.stage;
        auto pressed = [&stage](InputKeyboardSource const&, KeyEventArgs const& args) {
            auto status = args.KeyStatus();
            KeyPress press;
            press.key = uint32_t(args.VirtualKey());
            press.scan = status.ScanCode;
            press.extended = status.IsExtendedKey;
            press.down = !status.IsKeyReleased;
            press.repeats = press.down && status.WasKeyDown;
            press.modifiers = Stage::Modifiers();
            press.time = Now();
            args.Handled(stage.Key(press));
        };
        island.keys.KeyDown(pressed);
        island.keys.KeyUp(pressed);
        island.keys.SystemKeyDown(pressed);
        island.keys.SystemKeyUp(pressed);
        island.focus.GotFocus([&stage](auto const&, auto const&) { stage.Active(true); });
        island.focus.LostFocus([&stage](auto const&, auto const&) { stage.Active(false); });
    }

    LRESULT CALLBACK Procedure(HWND handle, UINT message, WPARAM wide, LPARAM long_)
    {
        auto* island = reinterpret_cast<Island*>(GetWindowLongPtrW(handle, GWLP_USERDATA));
        switch (message)
        {
        case WM_SIZE:
            if (island)
            {
                Resize(*island);
            }
            return 0;
        case WM_DPICHANGED:
        {
            auto const* suggested = reinterpret_cast<RECT const*>(long_);
            SetWindowPos(handle, nullptr, suggested->left, suggested->top, suggested->right - suggested->left,
                suggested->bottom - suggested->top, SWP_NOZORDER | SWP_NOACTIVATE);
            return 0;
        }
        case WM_SETFOCUS:
            if (island && island->focus)
            {
                island->focus.TrySetFocus();
            }
            return 0;
        case WM_KILLFOCUS:
            return 0;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
        default:
            if (island && island->stage->Handle(message, wide, long_))
            {
                return 0;
            }
            break;
        }
        return DefWindowProcW(handle, message, wide, long_);
    }

    int Run(LoomString path, bool saved, bool logs, bool controls, double exit_after)
    {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        winrt::init_apartment(winrt::apartment_type::single_threaded);

        auto island = std::make_unique<Island>();
        auto& stage = *island->stage;
        stage.logs = logs;
        stage.controls = controls;
        if (!stage.Open(path, saved) || !stage.Create(GetModuleHandleW(nullptr), Procedure, 0, path))
        {
            return 1;
        }
        island->controller = winrt::Microsoft::UI::Dispatching::DispatcherQueueController::CreateOnCurrentThread();
        island->compositor = Compositor();
        island->root = island->compositor.CreateSpriteVisual();
        island->root.RelativeSizeAdjustment({ 1, 1 });
        island->root.Brush(island->compositor.CreateColorBrush({ 255, 255, 255, 255 }));
        island->page = island->compositor.CreateContainerVisual();
        island->root.Children().InsertAtTop(island->page);
        island->island = ContentIsland::Create(island->root);
        island->bridge = DesktopChildSiteBridge::Create(island->compositor, winrt::Microsoft::UI::GetWindowIdFromWindow(stage.handle));
        island->bridge.ResizePolicy(ContentSizePolicy::ResizeContentToParentWindow);
        island->bridge.Connect(island->island);
        island->bridge.Show();
        island->source = InputPointerSource::GetForIsland(island->island);
        stage.Draw(island->compositor, island->page);
        Listen(*island);
        island->keys = InputKeyboardSource::GetForIsland(island->island);
        island->focus = InputFocusController::GetForIsland(island->island);
        ListenToKeys(*island);

        SetWindowLongPtrW(stage.handle, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(island.get()));
        Resize(*island);
        ShowWindow(stage.handle, SW_SHOWNOACTIVATE);
        return stage.Loop(exit_after, {});
    }
}

extern "C" int loom_windows_run_island(LoomString path, bool saved, bool logs, bool controls, double exit_after)
{
    try
    {
        return Run(path, saved, logs, controls, exit_after);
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
