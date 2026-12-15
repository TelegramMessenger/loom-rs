#include "Shared.h"

#include "Renderer.h"
#include "Text.h"

#include <windows.ui.composition.interop.h>
#include <winrt/Windows.UI.Composition.Desktop.h>
#include <winrt/Windows.UI.ViewManagement.h>

#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <memory>
#include <sstream>

using namespace winrt::Windows::UI::Composition;

namespace
{
    using namespace loom;
    using namespace loom::harness;

    constexpr UINT WakeMessage = WM_APP + 1;

    struct Window
    {
        HWND handle = nullptr;
        winrt::Windows::System::DispatcherQueueController controller{ nullptr };
        Compositor compositor{ nullptr };
        Desktop::DesktopWindowTarget target{ nullptr };
        SpriteVisual root{ nullptr };
        ContainerVisual page{ nullptr };
        std::shared_ptr<Graphics> graphics;
        std::unique_ptr<Renderer> renderer;
        std::unique_ptr<loom::Texts> texts;
        LoomApp app{};
        LoomView* view = nullptr;
        bool saved = false;
        bool dirty = true;
        bool updated = false;
        double next = INFINITY;
        double retry = INFINITY;
        uint32_t width = 0;
        uint32_t height = 0;
        double scale = 1;

        ~Window()
        {
            renderer.reset();
            graphics.reset();
            page = nullptr;
            root = nullptr;
            target = nullptr;
            compositor = nullptr;
            if (view)
            {
                loom_view_free(view);
            }
            try
            {
                Stop(controller);
            }
            catch (...)
            {
            }
        }
    };

    void Report(char const* what)
    {
        LoomString text = loom_error();
        std::fprintf(stderr, "%s: %.*s\n", what, int(text.size), text.data);
    }

    void Wake(void* context)
    {
        PostMessageW(static_cast<Window*>(context)->handle, WakeMessage, 0, 0);
    }

    void Resize(Window& window)
    {
        RECT client{};
        GetClientRect(window.handle, &client);
        window.width = uint32_t(client.right - client.left);
        window.height = uint32_t(client.bottom - client.top);
        window.scale = double(GetDpiForWindow(window.handle)) / 96.0;
        window.root.Size({ float(window.width), float(window.height) });
        window.page.Scale({ float(window.scale), float(window.scale), 1.0f });
        if (window.renderer)
        {
            window.renderer->Rescale(window.scale);
        }
        if (loom_view_resize(window.view, window.width / window.scale, window.height / window.scale, window.scale) != LOOM_OK)
        {
            Report("resize");
        }
        window.dirty = true;
    }

    LRESULT CALLBACK Procedure(HWND handle, UINT message, WPARAM wide, LPARAM wide2)
    {
        auto* window = reinterpret_cast<Window*>(GetWindowLongPtrW(handle, GWLP_USERDATA));
        switch (message)
        {
        case WM_SIZE:
            if (window && window->view)
            {
                Resize(*window);
            }
            return 0;
        case WM_DPICHANGED:
        {
            auto const* suggested = reinterpret_cast<RECT const*>(wide2);
            SetWindowPos(handle, nullptr, suggested->left, suggested->top, suggested->right - suggested->left,
                suggested->bottom - suggested->top, SWP_NOZORDER | SWP_NOACTIVATE);
            return 0;
        }
        case WM_KEYDOWN:
            if (window && window->saved && wide == VK_RIGHT)
            {
                if (loom_saved_next(window->view))
                {
                    window->dirty = true;
                }
            }
            return 0;
        case WakeMessage:
            if (window)
            {
                window->dirty = true;
            }
            return 0;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
        }
        return DefWindowProcW(handle, message, wide, wide2);
    }

    bool ReadFile(LoomString path, std::string& contents)
    {
        std::ifstream file(Wide(path), std::ios::binary);
        if (!file)
        {
            return false;
        }
        std::ostringstream stream;
        stream << file.rdbuf();
        contents = stream.str();
        return true;
    }

    int Run(LoomString path, bool saved, double exit_after, LoomString capture)
    {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        std::string contents;
        if (!ReadFile(path, contents))
        {
            std::fprintf(stderr, "cannot read %.*s\n", int(path.size), path.data);
            return 1;
        }

        std::error_code failed;
        for (auto folder = std::filesystem::absolute(Wide(path), failed).parent_path(); !folder.empty(); folder = folder.parent_path())
        {
            if (std::filesystem::is_directory(folder / L"images", failed))
            {
                SetImageFolder((folder / L"images").wstring());
                break;
            }
            if (folder == folder.parent_path())
            {
                break;
            }
        }

        auto window = std::make_unique<Window>();
        window->controller = Start();
        window->saved = saved;
        window->texts = std::make_unique<loom::Texts>(loom::Fonts::System());
        window->app = AppFor(*window->texts);
        window->app.context = window.get();
        window->app.wake = Wake;
        window->app.measure_text = [](void* context, LoomText const* text, LoomTextSize* size) {
            MeasureWith(*static_cast<Window*>(context)->texts, text, size);
        };
        window->app.text_at = [](void* context, LoomText const* text, LoomPoint size, LoomPoint point) {
            return TextAtWith(*static_cast<Window*>(context)->texts, text, size, point);
        };
        window->app.forget_text = [](void* context, uint64_t layout) { ForgetWith(*static_cast<Window*>(context)->texts, layout); };

        LoomStatus status;
        if (saved)
        {
            status = loom_saved_open(LOOM_INTERFACE, Text(contents), &window->app, &window->view);
        }
        else
        {
            LoomPage* page = nullptr;
            LoomCompile compile{};
            compile.source = Text(contents);
            status = loom_page_compile(&compile, &page);
            if (status == LOOM_OK)
            {
                status = loom_view_create(LOOM_INTERFACE, page, &window->app, &window->view);
                loom_page_free(page);
            }
        }
        window->texts->RightToLeft(FixedTheme().right_to_left);
        if (status != LOOM_OK || loom_view_theme(window->view, &FixedTheme()) != LOOM_OK)
        {
            Report("open");
            return 1;
        }

        WNDCLASSEXW type{ sizeof(type) };
        type.lpfnWndProc = Procedure;
        type.hInstance = GetModuleHandleW(nullptr);
        type.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        type.lpszClassName = L"LoomWindow";
        RegisterClassExW(&type);

        UINT dpi = GetDpiForSystem();
        window->handle = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, type.lpszClassName, Wide(path).c_str(), WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT, CW_USEDEFAULT, MulDiv(400, int(dpi), 96), MulDiv(720, int(dpi), 96), nullptr, nullptr, type.hInstance, nullptr);
        if (!window->handle)
        {
            std::fprintf(stderr, "cannot create the window\n");
            return 1;
        }

        window->compositor = Compositor();
        auto interop = window->compositor.as<ABI::Windows::UI::Composition::Desktop::ICompositorDesktopInterop>();
        winrt::check_hresult(interop->CreateDesktopWindowTarget(window->handle, false,
            reinterpret_cast<ABI::Windows::UI::Composition::Desktop::IDesktopWindowTarget**>(winrt::put_abi(window->target))));
        window->root = window->compositor.CreateSpriteVisual();
        window->root.Brush(window->compositor.CreateColorBrush({ 255, 255, 255, 255 }));
        window->page = window->compositor.CreateContainerVisual();
        window->root.Children().InsertAtTop(window->page);
        window->target.Root(window->root);
        window->graphics = Graphics::Create(window->compositor);
        window->renderer = std::make_unique<Renderer>(window->compositor, window->page, double(GetDpiForWindow(window->handle)) / 96.0,
            window->graphics, Materials{}, FolderImages());
        window->renderer->UseTexts(window->texts.get(), TextWay::Coverage);
        winrt::Windows::UI::ViewManagement::UISettings settings;
        BarLook bars;
        bars.always = !settings.AutoHideScrollBars();
        bars.animates = settings.AnimationsEnabled();
        window->renderer->Bars(bars);
        window->renderer->Run(Now());

        SetWindowLongPtrW(window->handle, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(window.get()));
        Resize(*window);
        ShowWindow(window->handle, SW_SHOWNOACTIVATE);

        double started = Now();
        for (;;)
        {
            double now = Now();
            double until = std::min(window->dirty ? now : window->next, window->retry);
            if (exit_after > 0)
            {
                until = std::min(until, started + exit_after);
            }
            DWORD timeout = std::isinf(until) ? INFINITE : DWORD(std::max(0.0, std::ceil((until - now) * 1000)));
            HANDLE removed = window->graphics->removed.get();
            bool signalled = MsgWaitForMultipleObjectsEx(1, &removed, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_OBJECT_0;
            if (signalled || Now() >= window->retry)
            {
                window->retry = INFINITY;
                if (window->graphics->Lost() && !window->graphics->Replace())
                {
                    window->retry = Now() + 0.5;
                }
            }

            MSG message;
            while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE))
            {
                if (message.message == WM_QUIT)
                {
                    return int(message.wParam);
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }

            now = Now();
            Hear(window->view, *window->renderer, now);
            if (window->dirty || now >= window->next)
            {
                window->dirty = false;
                LoomUpdate const* update = nullptr;
                now = Clock::NextFrame();
                if (loom_view_update(window->view, now, Utc(), &update) != LOOM_OK)
                {
                    Report("update");
                    return 1;
                }
                window->renderer->Keep(now);
                window->renderer->Apply(*update);
                Obey(window->view, *window->renderer);
                window->next = update->next;
                window->updated = true;
            }

            if (window->updated && capture.size > 0)
            {
                SavePng(harness::Capture(window->root, window->width, window->height), Wide(capture));
                DestroyWindow(window->handle);
                capture = {};
            }
            if (exit_after > 0 && Now() >= started + exit_after)
            {
                DestroyWindow(window->handle);
            }
        }
    }
}

extern "C" int loom_windows_run(LoomString path, bool saved, double exit_after, LoomString capture)
{
    try
    {
        return Run(path, saved, exit_after, capture);
    }
    catch (winrt::hresult_error const& e)
    {
        std::fprintf(stderr, "0x%08x %s\n", uint32_t(e.code()), winrt::to_string(e.message()).c_str());
    }
    catch (std::exception const& e)
    {
        std::fprintf(stderr, "%s\n", e.what());
    }
    return 1;
}
