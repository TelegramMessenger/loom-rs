#include <windows.h>
#include <unknwn.h>

#include "Stage.h"

#include <commctrl.h>
#include <winrt/Windows.UI.ViewManagement.h>

#include <algorithm>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace loom::harness
{
    namespace
    {
        constexpr UINT WakeMessage = WM_APP + 1;
        constexpr double TipAway = 8;
        constexpr double ControlHeight = 24;
        constexpr double ControlGap = 4;

        void Report(char const* what)
        {
            LoomString text = loom_error();
            std::fprintf(stderr, "%s: %.*s\n", what, int(text.size), text.data);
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

        void FindImages(LoomString path)
        {
            std::error_code failed;
            for (auto folder = std::filesystem::absolute(Wide(path), failed).parent_path(); !folder.empty(); folder = folder.parent_path())
            {
                if (std::filesystem::is_directory(folder / L"images", failed))
                {
                    SetImageFolder((folder / L"images").wstring());
                    return;
                }
                if (folder == folder.parent_path())
                {
                    return;
                }
            }
        }
    }

    Stage::~Stage()
    {
        Close();
        if (m_view)
        {
            loom_view_free(m_view);
        }
    }

    void Stage::Close()
    {
        m_keyboard.reset();
        m_pointers.reset();
        m_renderer.reset();
        m_window.reset();
        m_graphics.reset();
    }

    bool Stage::Open(LoomString path, bool saved)
    {
        std::string contents;
        if (!ReadFile(path, contents))
        {
            std::fprintf(stderr, "cannot read %.*s\n", int(path.size), path.data);
            return false;
        }
        FindImages(path);

        m_saved = saved;
        m_texts = std::make_unique<loom::Texts>(loom::Fonts::System());
        m_app = AppFor(*m_texts);
        m_app.context = this;
        m_app.wake = [](void* context) { PostMessageW(static_cast<Stage*>(context)->handle, WakeMessage, 0, 0); };
        m_app.measure_text = [](void* context, LoomText const* text, LoomTextSize* size) {
            MeasureWith(*static_cast<Stage*>(context)->m_texts, text, size);
        };
        m_app.measure = [](void* context, LoomMeasure const* what, LoomPoint* size) {
            return MeasureWith(*static_cast<Stage*>(context)->m_texts, what, size);
        };
        m_app.text_at = [](void* context, LoomText const* text, LoomPoint size, LoomPoint point) {
            return TextAtWith(*static_cast<Stage*>(context)->m_texts, text, size, point);
        };
        m_app.forget_text = [](void* context, uint64_t layout) { ForgetWith(*static_cast<Stage*>(context)->m_texts, layout); };

        LoomStatus status;
        if (saved)
        {
            status = loom_saved_open(LOOM_INTERFACE, Text(contents), &m_app, &m_view);
        }
        else
        {
            LoomPage* page = nullptr;
            LoomCompile compile{};
            compile.source = Text(contents);
            status = loom_page_compile(&compile, &page);
            if (status == LOOM_OK)
            {
                status = loom_view_create(LOOM_INTERFACE, page, &m_app, &m_view);
                loom_page_free(page);
            }
        }
        if (status != LOOM_OK || loom_view_theme(m_view, &FixedTheme()) != LOOM_OK)
        {
            Report("open");
            return false;
        }
        return true;
    }

    bool Stage::Create(HINSTANCE instance, WNDPROC procedure, DWORD style, LoomString path)
    {
        WNDCLASSEXW type{ sizeof(type) };
        type.lpfnWndProc = procedure;
        type.hInstance = instance;
        type.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        type.lpszClassName = L"LoomWindow";
        RegisterClassExW(&type);

        UINT dpi = GetDpiForSystem();
        handle = CreateWindowExW(style, type.lpszClassName, Wide(path).c_str(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT,
            CW_USEDEFAULT, MulDiv(400, int(dpi), 96), MulDiv(720, int(dpi), 96), nullptr, nullptr, instance, nullptr);
        if (!handle)
        {
            std::fprintf(stderr, "cannot create the window\n");
            return false;
        }
        scale = double(GetDpiForWindow(handle)) / 96.0;
        return true;
    }

    void Stage::Draw(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::ContainerVisual const& page)
    {
        m_graphics = Graphics::Create(compositor);
        m_window = std::make_unique<WindowRenderer>(compositor, scale, m_graphics, FolderImages());
        m_renderer = std::make_unique<Renderer>(*m_window, page);
        m_renderer->UseTexts(m_texts.get(), TextWay::Coverage);
        winrt::Windows::UI::ViewManagement::UISettings settings;
        BarLook bars;
        bars.always = !settings.AutoHideScrollBars();
        bars.animates = settings.AnimationsEnabled();
        m_renderer->Bars(bars);
        auto controls_look = ControlLook::Light(0xff2080f0);
        controls_look.animates = bars.animates;
        m_renderer->Controls(controls_look);
        m_window->Run(Now());
        m_pointers = std::make_unique<Pointers>(m_view, *m_renderer);
        m_keyboard = std::make_unique<Keyboard>(m_view, *m_renderer);
        for (auto& control : m_controls)
        {
            if (controls)
            {
                control = compositor.CreateSpriteVisual();
                page.Children().InsertAtTop(control);
            }
        }
        Hold(controls ? Spot::Before : Spot::Page);
    }

    void Stage::Resize(double width, double height, double next)
    {
        scale = next;
        if (m_window)
        {
            m_window->Rescale(scale);
        }
        if (controls && m_controls[0])
        {
            height = std::max(0.0, height - ControlHeight - ControlGap);
            float wide = float(std::max(0.0, (width - ControlGap) / 2));
            for (int i = 0; i < 2; ++i)
            {
                m_controls[i].Offset({ float(i * (wide + ControlGap)), float(height + ControlGap), 0 });
                m_controls[i].Size({ wide, float(ControlHeight) });
            }
        }
        if (loom_view_resize(m_view, width, height, scale) != LOOM_OK)
        {
            Report("resize");
        }
        m_dirty = true;
        HideTip();
    }

    bool Stage::Handle(UINT message, WPARAM wide, LPARAM long_)
    {
        if (message == WakeMessage)
        {
            m_dirty = true;
            return true;
        }
        if (message == WM_KEYDOWN && m_saved && wide == VK_RIGHT)
        {
            m_dirty |= loom_saved_next(m_view);
            return true;
        }
        if (message == WM_SETFOCUS || message == WM_KILLFOCUS)
        {
            Active(message == WM_SETFOCUS);
            return false;
        }
        bool down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        if (!down && message != WM_KEYUP && message != WM_SYSKEYUP)
        {
            return false;
        }
        KeyPress press;
        press.key = uint32_t(wide);
        press.scan = uint32_t(long_ >> 16) & 0xff;
        press.extended = long_ & (1 << 24);
        press.down = down;
        press.repeats = down && (long_ & (1 << 30));
        press.modifiers = Modifiers();
        press.time = Now();
        return Key(press);
    }

    bool Stage::Key(KeyPress const& press)
    {
        if (!m_keyboard)
        {
            return false;
        }
        if (press.down)
        {
            HideTip();
        }
        bool tab = press.down && press.key == VK_TAB && (press.modifiers & ~LoomModifiers(LOOM_SHIFT)) == 0;
        if (m_spot != Spot::Page)
        {
            if (tab)
            {
                Tab(!(press.modifiers & LOOM_SHIFT));
            }
            return tab;
        }
        auto result = m_keyboard->Press(press, GetKeyboardLayout(0));
        Log("key " + NameOfKey(press, GetKeyboardLayout(0)) + (press.down ? " down" : " up") + " result " + std::to_string(result));
        if (result == LOOM_KEY_LEAVES_FORWARD || result == LOOM_KEY_LEAVES_BACK)
        {
            Tab(result == LOOM_KEY_LEAVES_FORWARD);
            return true;
        }
        if (press.down && result == LOOM_KEY_USED)
        {
            m_keyboard->Shows(true);
        }
        return result == LOOM_KEY_USED;
    }

    void Stage::Active(bool active)
    {
        m_active = active;
        Hold(m_spot);
    }

    void Stage::Hold(Spot spot)
    {
        m_spot = spot;
        if (m_keyboard)
        {
            m_keyboard->Have(m_active && spot == Spot::Page, Now());
        }
        for (int i = 0; i < 2 && m_controls[i]; ++i)
        {
            bool has = m_active && spot == (i == 0 ? Spot::Before : Spot::After);
            auto color = has ? winrt::Windows::UI::Color{ 255, 0x1e, 0x88, 0xe5 } : winrt::Windows::UI::Color{ 255, 0xcf, 0xd8, 0xdc };
            m_controls[i].Brush(m_controls[i].Compositor().CreateColorBrush(color));
        }
    }

    void Stage::Tab(bool forward)
    {
        int at = int(m_spot);
        for (int tries = 0; tries < 3; ++tries)
        {
            at = (at + (forward ? 1 : 2)) % 3;
            if (Spot(at) != Spot::Page && controls)
            {
                Hold(Spot(at));
                return;
            }
            if (Spot(at) == Spot::Page && m_keyboard->Enter(forward ? LOOM_FOCUS_FIRST : LOOM_FOCUS_LAST, Now()))
            {
                m_keyboard->Shows(true);
                Hold(Spot::Page);
                return;
            }
        }
    }

    void Stage::Events()
    {
        Obey(
            m_view, *m_renderer, [this](std::string const& event) { Log(event); },
            [this](LoomId item) {
                Log("focus " + std::to_string(item));
                Hold(item != 0 || !controls ? Spot::Page : Spot::Before);
            });
    }

    LoomModifiers Stage::Modifiers()
    {
        auto down = [](int key, LoomModifiers modifier) { return GetKeyState(key) < 0 ? modifier : 0; };
        return down(VK_SHIFT, LOOM_SHIFT) | down(VK_CONTROL, LOOM_CONTROL) | down(VK_MENU, LOOM_ALT) | down(VK_LWIN, LOOM_COMMAND) |
            down(VK_RWIN, LOOM_COMMAND);
    }

    LoomPointerResult Stage::Point(LoomPointer const& pointer, Redirect const& redirect)
    {
        if (!m_pointers)
        {
            return {};
        }
        if (pointer.action != LOOM_POINTER_MOVE)
        {
            HideTip();
        }
        if (pointer.action != LOOM_POINTER_MOVE)
        {
            Log("pointer " + std::to_string(pointer.kind) + " action " + std::to_string(pointer.action) + " button " +
                std::to_string(pointer.button) + " at " + std::to_string(pointer.position.x) + " " + std::to_string(pointer.position.y));
        }
        auto result = m_pointers->Take(pointer, [&](LoomId list, winrt::UIInteractions::VisualInteractionSource const& source) {
            if (redirect)
            {
                Log("redirect to " + std::to_string(list));
                redirect(list, source);
            }
        });
        if (result.flags & LOOM_POINTER_FOCUSES)
        {
            m_keyboard->Shows(false);
            m_keyboard->Enter(LOOM_FOCUS_PRESSED, Now());
            Hold(Spot::Page);
        }
        return result;
    }

    void Stage::Wheel(LoomPointer const& pointer)
    {
        if (m_pointers)
        {
            HideTip();
            m_pointers->Wheel(pointer);
        }
    }

    void Stage::HideTip()
    {
        m_tip_due = INFINITY;
        if (m_tip)
        {
            TTTOOLINFOW tool{ sizeof(tool) };
            tool.hwnd = handle;
            SendMessageW(m_tip, TTM_TRACKACTIVATE, FALSE, reinterpret_cast<LPARAM>(&tool));
        }
    }

    void Stage::Tip(double now)
    {
        if (now < m_tip_due)
        {
            return;
        }
        m_tip_due = INFINITY;
        LoomPoint corners[4];
        if (!loom_view_corners(m_view, now, m_tip_item, corners))
        {
            return;
        }
        TTTOOLINFOW tool{ sizeof(tool) };
        tool.uFlags = TTF_TRACK | TTF_ABSOLUTE;
        tool.hwnd = handle;
        tool.lpszText = m_tip_text.data();
        if (!m_tip)
        {
            INITCOMMONCONTROLSEX classes{ sizeof(classes), ICC_BAR_CLASSES };
            InitCommonControlsEx(&classes);
            m_tip = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TRANSPARENT, TOOLTIPS_CLASSW, nullptr, WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP, 0, 0,
                0, 0, handle, nullptr, GetModuleHandleW(nullptr), nullptr);
            SendMessageW(m_tip, TTM_ADDTOOLW, 0, reinterpret_cast<LPARAM>(&tool));
        }
        SendMessageW(m_tip, TTM_UPDATETIPTEXTW, 0, reinterpret_cast<LPARAM>(&tool));
        auto size = DWORD(SendMessageW(m_tip, TTM_GETBUBBLESIZE, 0, reinterpret_cast<LPARAM>(&tool)));
        auto [left, right] = std::minmax({ corners[0].x, corners[1].x, corners[2].x, corners[3].x });
        double top = std::min({ corners[0].y, corners[1].y, corners[2].y, corners[3].y });
        POINT at{ LONG((left + right) / 2 * scale) - LOWORD(size) / 2, LONG((top - TipAway) * scale) - HIWORD(size) };
        ClientToScreen(handle, &at);
        SendMessageW(m_tip, TTM_TRACKPOSITION, 0, MAKELPARAM(at.x, at.y));
        SendMessageW(m_tip, TTM_TRACKACTIVATE, TRUE, reinterpret_cast<LPARAM>(&tool));
    }

    void Stage::Log(std::string const& text) const
    {
        if (logs)
        {
            std::printf("%.3f %s\n", Now(), text.c_str());
            std::fflush(stdout);
        }
    }

    bool Stage::Update()
    {
        m_dirty = false;
        LoomUpdate const* update = nullptr;
        double now = Clock::NextFrame();
        if (loom_view_update(m_view, now, Clock::Utc(now), &update) != LOOM_OK)
        {
            Report("update");
            return false;
        }
        m_window->Keep(now);
        m_renderer->Apply(*update);
        m_pointers->Keeps(*update, now);
        Events();
        m_next = update->next;
        if (update->cursor != cursor)
        {
            cursor = update->cursor;
            if (cursor_changed)
            {
                cursor_changed(cursor);
            }
        }
        auto text = Wide(update->tooltip);
        if (update->tooltip_item != m_tip_item || text != m_tip_text)
        {
            HideTip();
            m_tip_item = update->tooltip_item;
            m_tip_text = std::move(text);
            m_tip_due = m_tip_item && !m_tip_text.empty() ? Now() + GetDoubleClickTime() / 1000.0 : INFINITY;
        }
        return true;
    }

    int Stage::Loop(double exit_after, std::function<void()> const& drawn)
    {
        double ends = exit_after > 0 ? Now() + exit_after : INFINITY;
        for (;;)
        {
            double now = Now();
            double until = std::min({ m_dirty ? now : m_next, m_retry, ends, m_pointers->Next(), m_tip_due });
            DWORD timeout = std::isinf(until) ? INFINITE : DWORD(std::max(0.0, std::ceil((until - now) * 1000)));
            HANDLE removed = m_graphics->removed.get();
            bool signalled = MsgWaitForMultipleObjectsEx(1, &removed, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_OBJECT_0;
            if (signalled || Now() >= m_retry)
            {
                m_retry = INFINITY;
                if (m_graphics->Lost() && !m_graphics->Replace())
                {
                    m_retry = Now() + 0.5;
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
            m_pointers->Tick(now);
            Tip(now);
            Hear(m_view, *m_renderer, now, [this](LoomId list, double at, double rest) {
                if (logs)
                {
                    Log("list " + std::to_string(list) + " at " + std::to_string(at) + " rest " + std::to_string(rest));
                }
            });
            Events();
            if (m_dirty || now >= m_next)
            {
                if (!Update())
                {
                    return 1;
                }
                if (drawn)
                {
                    drawn();
                }
            }
            if (now >= ends)
            {
                ends = INFINITY;
                DestroyWindow(handle);
            }
        }
    }
}
