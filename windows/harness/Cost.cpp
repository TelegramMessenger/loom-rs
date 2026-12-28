#include "Shared.h"

#include "Items.h"
#include "Renderer.h"
#include "Text.h"

#include <windows.ui.composition.interop.h>
#undef GetCurrentTime
#include <windows.ui.xaml.hosting.desktopwindowxamlsource.h>
#include <winrt/Windows.UI.Composition.Desktop.h>
#include <winrt/Windows.UI.Text.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.UI.ViewManagement.h>
#include <winrt/Windows.UI.Xaml.Controls.h>
#include <winrt/Windows.UI.Xaml.Documents.h>
#include <winrt/Windows.UI.Xaml.Hosting.h>
#include <winrt/Windows.UI.Xaml.Markup.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Xaml.h>

#include <pdh.h>
#include <pdhmsg.h>
#include <psapi.h>

#include <intrin.h>

#include <algorithm>
#include <cmath>
#include <functional>
#include <string>
#include <string_view>
#include <vector>

namespace Composition = winrt::Windows::UI::Composition;
namespace Xaml = winrt::Windows::UI::Xaml;

using namespace loom;
using namespace loom::harness;

namespace
{
    int64_t PrivateBytes()
    {
        PROCESS_MEMORY_COUNTERS_EX counters{};
        counters.cb = sizeof counters;
        K32GetProcessMemoryInfo(GetCurrentProcess(), reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters), sizeof counters);
        return int64_t(counters.PrivateUsage);
    }

    int64_t GpuBytes(DWORD process)
    {
        PDH_HQUERY query = nullptr;
        if (PdhOpenQueryW(nullptr, 0, &query) != ERROR_SUCCESS)
        {
            return 0;
        }
        PDH_HCOUNTER counters[2]{};
        PdhAddEnglishCounterW(query, L"\\GPU Process Memory(*)\\Dedicated Usage", 0, &counters[0]);
        PdhAddEnglishCounterW(query, L"\\GPU Process Memory(*)\\Shared Usage", 0, &counters[1]);
        PdhCollectQueryData(query);
        auto prefix = L"pid_" + std::to_wstring(process) + L"_";
        int64_t total = 0;
        for (auto counter : counters)
        {
            DWORD bytes = 0;
            DWORD count = 0;
            if (PdhGetRawCounterArrayW(counter, &bytes, &count, nullptr) != PDH_MORE_DATA)
            {
                continue;
            }
            std::vector<uint8_t> buffer(bytes);
            auto* items = reinterpret_cast<PDH_RAW_COUNTER_ITEM_W*>(buffer.data());
            if (PdhGetRawCounterArrayW(counter, &bytes, &count, items) != ERROR_SUCCESS)
            {
                continue;
            }
            for (DWORD i = 0; i < count; ++i)
            {
                if (std::wstring_view(items[i].szName).starts_with(prefix))
                {
                    total += items[i].RawValue.FirstValue;
                }
            }
        }
        PdhCloseQuery(query);
        return total;
    }

    struct Before
    {
        int64_t own = PrivateBytes();
        int64_t dwm = int64_t(loom_windows_dwm_private_bytes());
        int64_t gpu = GpuBytes(GetCurrentProcessId());
        int64_t dwm_gpu = GpuBytes(DwmProcess());
    };

    std::function<void()> pumped;

    void Wait(double seconds)
    {
        auto until = Now() + seconds;
        while (Now() < until)
        {
            MsgWaitForMultipleObjectsEx(0, nullptr, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            Pump();
            if (pumped)
            {
                pumped();
            }
        }
    }

    void Commit(Composition::Compositor const& compositor)
    {
        auto committed = compositor.RequestCommitAsync();
        while (committed.Status() == winrt::Windows::Foundation::AsyncStatus::Started)
        {
            MsgWaitForMultipleObjectsEx(0, nullptr, 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            Pump();
        }
    }

    void Finish(Before const& before, LoomWindowsCost* cost)
    {
        Wait(2.0);
        cost->private_bytes = PrivateBytes() - before.own;
        cost->dwm_bytes = int64_t(loom_windows_dwm_private_bytes()) - before.dwm;
        cost->gpu_bytes = GpuBytes(GetCurrentProcessId()) - before.gpu;
        cost->dwm_gpu_bytes = GpuBytes(DwmProcess()) - before.dwm_gpu;
    }

    struct Host
    {
        HWND handle = nullptr;
        double scale = 1;
        int width = 0;
        int height = 0;

        Host(double points_wide, double points_high)
        {
            static ATOM const atom = [] {
                WNDCLASSEXW type{};
                type.cbSize = sizeof type;
                type.lpfnWndProc = DefWindowProcW;
                type.hInstance = GetModuleHandleW(nullptr);
                type.lpszClassName = L"LoomCost";
                return RegisterClassExW(&type);
            }();
            (void)atom;
            scale = double(GetDpiForSystem()) / 96.0;
            width = int(std::lround(points_wide * scale));
            height = int(std::lround(points_high * scale));
            int left = GetSystemMetrics(SM_XVIRTUALSCREEN) - width - 64;
            handle = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, L"LoomCost", L"Loom cost", WS_POPUP,
                left, 0, width, height, nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
            winrt::check_bool(handle != nullptr);
            scale = double(GetDpiForWindow(handle)) / 96.0;
            ShowWindow(handle, SW_SHOWNOACTIVATE);
        }

        ~Host()
        {
            DestroyWindow(handle);
        }
    };

    template <typename Body>
    bool Guarded(Body&& body)
    {
        try
        {
            body();
            return true;
        }
        catch (winrt::hresult_error const& e)
        {
            Fail(winrt::to_string(e.message()));
        }
        catch (std::exception const& e)
        {
            Fail(e.what());
        }
        return false;
    }

    bool Check(LoomStatus status)
    {
        if (status == LOOM_OK)
        {
            return true;
        }
        LoomString text = loom_error();
        Fail(std::string(text.data, text.size));
        return false;
    }
}

namespace
{
    uint64_t ThreadCycles()
    {
        ULONG64 cycles = 0;
        QueryThreadCycleTime(GetCurrentThread(), &cycles);
        return cycles;
    }

    uint64_t OwnCycles()
    {
        ULONG64 cycles = 0;
        QueryProcessCycleTime(GetCurrentProcess(), &cycles);
        return cycles;
    }

    double CycleSeconds()
    {
        static double const seconds = [] {
#if defined(_M_ARM64)
            ULONG64 first = 0;
            QueryThreadCycleTime(GetCurrentThread(), &first);
            auto start = Now();
            while (Now() - start < 0.05)
            {
            }
            ULONG64 last = 0;
            QueryThreadCycleTime(GetCurrentThread(), &last);
            return (Now() - start) / double(last - first);
#else
            auto start = Now();
            auto first = __rdtsc();
            Sleep(50);
            return (Now() - start) / double(__rdtsc() - first);
#endif
        }();
        return seconds;
    }

    struct Spent
    {
        double at = Now();
        uint64_t thread = ThreadCycles();
        uint64_t own = OwnCycles();
        uint64_t dwm = DwmCycles();
    };

    template <typename Body>
    void Pushes(uint32_t pushes, double gap, double seconds, LoomWindowsScrollCost* cost, Body&& push)
    {
        CycleSeconds();
        Wait(2.0);
        Spent rest;
        Wait(1.0);
        Spent before;
        double still = before.at - rest.at;
        for (uint32_t i = 0; i < pushes; ++i)
        {
            push(i);
            Wait(gap);
        }
        Wait(std::max(0.0, seconds - pushes * gap));
        Spent after;
        double share = (after.at - before.at) / still;
        auto net = [&](uint64_t from, uint64_t start, uint64_t end) {
            return (double(end - start) - double(start - from) * share) * CycleSeconds();
        };
        cost->seconds = after.at - before.at;
        cost->thread_seconds = net(rest.thread, before.thread, after.thread);
        cost->process_seconds = net(rest.own, before.own, after.own);
        cost->dwm_seconds = net(rest.dwm, before.dwm, after.dwm);
    }
}

double loom::harness::ThreadSeconds()
{
    double each = CycleSeconds();
    return double(ThreadCycles()) * each;
}

bool loom_windows_cost_loom(LoomString source, double width, double height, uint32_t way, double amount, uint32_t pushes,
    double gap, double seconds, LoomWindowsCost* cost, LoomWindowsScrollCost* scrolled)
{
    *cost = {};
    *scrolled = {};
    bool done = false;
    bool ran = Guarded([&] {
        auto controller = Start();
        Host host(width, height);
        cost->scale = host.scale;
        Composition::Compositor compositor;
        auto interop = compositor.as<ABI::Windows::UI::Composition::Desktop::ICompositorDesktopInterop>();
        Composition::Desktop::DesktopWindowTarget target{ nullptr };
        winrt::check_hresult(interop->CreateDesktopWindowTarget(host.handle, false,
            reinterpret_cast<ABI::Windows::UI::Composition::Desktop::IDesktopWindowTarget**>(winrt::put_abi(target))));
        auto root = compositor.CreateSpriteVisual();
        root.Size({ float(host.width), float(host.height) });
        root.Brush(compositor.CreateColorBrush({ 255, 255, 255, 255 }));
        target.Root(root);
        auto page = compositor.CreateContainerVisual();
        page.Scale({ float(host.scale), float(host.scale), 1.0f });
        root.Children().InsertAtTop(page);
        auto graphics = Graphics::Create(compositor);
        auto window = std::make_unique<WindowRenderer>(compositor, host.scale, graphics, FolderImages());
        auto renderer = std::make_unique<Renderer>(*window, page);
        Commit(compositor);
        Wait(1.0);
        Before before;

        auto start = Now();
        LoomPage* compiled = nullptr;
        LoomCompile compile{};
        compile.source = source;
        PortUpdate const* update = nullptr;
        if (!Check(loom_page_compile(&compile, &compiled)))
        {
            return;
        }
        loom::Texts texts(loom::Fonts::System());
        LoomApp app = AppFor(texts);
        Engine engine;
        renderer->UseTexts(&texts, TextWay(TextWayValue()));
        renderer->Bars(BarLook{});
        bool opened = Check(engine.Create(compiled, app, FixedEnvironment(), SettingsAt(host.scale)));
        loom_page_free(compiled);
        if (!opened || !Check(engine.Resize(width, height, host.scale)) || !Check(engine.Update(Now(), Utc(), update)))
        {
            return;
        }
        auto built = Now();
        window->Freeze(built);
        renderer->Apply(*update);
        auto drawn = Now();
        Commit(compositor);
        auto end = Now();
        cost->build_seconds = built - start;
        cost->draw_seconds = drawn - built;
        cost->total_seconds = end - start;
        cost->objects = renderer->VisualCount();
        if (pushes > 0)
        {
            LoomId list = 0;
            Items const items(*update);
            for (size_t i = 0; i < items.Count(); ++i)
            {
                if (items[i].kind == LOOM_ITEM_SCROLL)
                {
                    list = items[i].id;
                }
            }
            auto next = update->next;
            pumped = [&] {
                auto now = Now();
                if (Hear(engine.Port(), *renderer, now) || now >= next)
                {
                    if (engine.Update(now, Utc(), update) == LOOM_OK)
                    {
                        renderer->Apply(*update);
                        Obey(engine, *renderer);
                        next = update->next;
                        ++scrolled->updates;
                        scrolled->slowest = std::max(scrolled->slowest, Now() - now);
                    }
                }
            };
            auto* scroller = renderer->ScrollerOf(list);
            winrt::check_bool(scroller != nullptr);
            auto point = [&](LoomPointerAction action, double y) {
                LoomPointer pointer{};
                pointer.action = action;
                pointer.kind = LOOM_POINTER_MOUSE;
                pointer.button = LOOM_BUTTON_LEFT;
                pointer.clicks = 1;
                pointer.position = { width / 2, y };
                pointer.time = Now();
                LoomPointerResult result{};
                winrt::check_bool(engine.Port().Pointer(pointer, result) == LOOM_OK);
                next = pointer.time;
                Wait(0.05);
            };
            Pushes(pushes, gap, seconds, scrolled, [&](uint32_t) {
                if (way == 1)
                {
                    scroller->Fling(amount);
                }
                else if (way == 3)
                {
                    scroller->Glide(amount, amount < 0 ? -INFINITY : INFINITY);
                }
                else if (way == 2)
                {
                    point(LOOM_POINTER_DOWN, 60);
                    point(LOOM_POINTER_MOVE, 70);
                    point(LOOM_POINTER_MOVE, amount);
                }
                else
                {
                    scroller->Notch(1);
                }
            });
            scrolled->at = scroller->At();
            cost->objects = renderer->VisualCount();
        }
        Finish(before, cost);
        pumped = {};

        renderer.reset();
        window.reset();
        graphics.reset();
        engine.Free();
        target = nullptr;
        Stop(controller);
        done = true;
    });
    return ran && done;
}

bool loom_windows_cost_xaml(uint32_t rows, bool texts, double width, double height, LoomWindowsCost* cost)
{
    *cost = {};
    return Guarded([&] {
        winrt::init_apartment(winrt::apartment_type::single_threaded);
        auto manager = Xaml::Hosting::WindowsXamlManager::InitializeForCurrentThread();
        Host host(width, height);
        cost->scale = host.scale;
        Xaml::Hosting::DesktopWindowXamlSource source;
        auto native = source.as<IDesktopWindowXamlSourceNative>();
        winrt::check_hresult(native->AttachToWindow(host.handle));
        HWND island = nullptr;
        winrt::check_hresult(native->get_WindowHandle(&island));
        SetWindowPos(island, nullptr, 0, 0, host.width, host.height, SWP_SHOWWINDOW | SWP_NOACTIVATE);

        Xaml::Controls::Grid grid;
        grid.Background(Xaml::Media::SolidColorBrush(winrt::Windows::UI::Color{ 255, 255, 255, 255 }));
        source.Content(grid);

        int rendered = 0;
        auto token = Xaml::Media::CompositionTarget::Rendered([&](auto&&, auto&&) { ++rendered; });
        auto compositor = Xaml::Hosting::ElementCompositionPreview::GetElementVisual(grid).Compositor();
        while (rendered == 0)
        {
            MsgWaitForMultipleObjectsEx(0, nullptr, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            Pump();
        }
        Xaml::Media::CompositionTarget::Rendered(token);
        Commit(compositor);
        Wait(1.0);
        Before before;

        auto start = Now();
        auto color = [](uint32_t rgb) {
            return Xaml::Media::SolidColorBrush(
                winrt::Windows::UI::Color{ 255, uint8_t(rgb >> 16), uint8_t(rgb >> 8), uint8_t(rgb) });
        };
        auto avatar = color(0x5c6bc0);
        auto bar = color(0xeeeeee);
        auto badge = color(0x1e88e5);
        auto white = color(0xffffff);
        auto gray = color(0x707579);
        Xaml::Media::FontFamily family(L"Segoe UI");
        Xaml::Controls::StackPanel list;
        list.VerticalAlignment(Xaml::VerticalAlignment::Top);
        list.HorizontalAlignment(Xaml::HorizontalAlignment::Left);
        auto children = list.Children();
        uint64_t elements = 1;
        for (uint32_t i = 0; i < rows; ++i)
        {
            Xaml::Controls::StackPanel row;
            row.Orientation(Xaml::Controls::Orientation::Horizontal);
            row.Spacing(8);
            row.Padding({ 6, 6, 6, 6 });
            auto cells = row.Children();
            Xaml::Controls::Border first;
            first.Width(40);
            first.Height(40);
            first.Background(avatar);
            first.CornerRadius({ 20, 20, 20, 20 });
            cells.Append(first);
            if (texts)
            {
                Xaml::Controls::StackPanel lines;
                lines.Width(200);
                lines.Spacing(2);
                Xaml::Controls::TextBlock name;
                name.Text(L"Name " + winrt::to_hstring(i));
                name.FontFamily(family);
                name.FontSize(15);
                name.FontWeight(winrt::Windows::UI::Text::FontWeights::SemiBold());
                name.TextTrimming(Xaml::TextTrimming::CharacterEllipsis);
                name.TextWrapping(Xaml::TextWrapping::NoWrap);
                lines.Children().Append(name);
                Xaml::Controls::TextBlock message;
                message.Text(L"Message number " + winrt::to_hstring(i) + L", a line long enough to be cut at the edge");
                message.FontFamily(family);
                message.FontSize(14);
                message.Foreground(gray);
                message.TextTrimming(Xaml::TextTrimming::CharacterEllipsis);
                message.TextWrapping(Xaml::TextWrapping::NoWrap);
                lines.Children().Append(message);
                cells.Append(lines);
                elements += 3;
            }
            else
            {
                Xaml::Controls::Border second;
                second.Width(200);
                second.Height(14);
                second.Background(bar);
                second.CornerRadius({ 4, 4, 4, 4 });
                cells.Append(second);
            }
            Xaml::Controls::Border third;
            third.Width(28);
            third.Height(18);
            third.Background(badge);
            third.CornerRadius({ 9, 9, 9, 9 });
            third.BorderBrush(white);
            third.BorderThickness({ 1.5, 1.5, 1.5, 1.5 });
            cells.Append(third);
            children.Append(row);
            elements += 4;
        }
        rendered = 0;
        token = Xaml::Media::CompositionTarget::Rendered([&](auto&&, auto&&) { ++rendered; });
        grid.Children().Append(list);
        auto built = Now();
        while (rendered == 0)
        {
            MsgWaitForMultipleObjectsEx(0, nullptr, 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            Pump();
        }
        Xaml::Media::CompositionTarget::Rendered(token);
        auto drawn = Now();
        Commit(compositor);
        auto end = Now();
        cost->build_seconds = built - start;
        cost->draw_seconds = drawn - built;
        cost->total_seconds = end - start;
        cost->objects = elements;
        Finish(before, cost);

        source.Close();
        manager.Close();
    });
}

bool loom_windows_measure_texts(const LoomWindowsTextCase* cases, size_t count, LoomTextSize* sizes)
{
    return Guarded([&] {
        Texts texts(Fonts::System());
        for (size_t i = 0; i < count; ++i)
        {
            auto const& one = cases[i];
            LoomRun run{};
            run.text = one.text;
            run.font.size = one.size;
            run.font.weight = one.weight;
            run.font.flags = one.flags;
            run.font.family = one.family;
            LoomText text{};
            text.layout = i + 1;
            text.max_width = one.max_width;
            text.runs = &run;
            text.run_count = 1;
            text.truncation = one.truncation;
            text.max_lines = one.max_lines;
            text.line_height = one.line_height;
            text.align = one.align;
            text.right_to_left = one.right_to_left;
            texts.Enlarge(one.text_scale);
            texts.Measure(text, sizes[i]);
        }
    });
}

namespace
{
    struct FirstFont : winrt::implements<FirstFont, IDWriteTextRenderer>
    {
        std::wstring name;

        HRESULT __stdcall IsPixelSnappingDisabled(void*, BOOL* disabled) noexcept override
        {
            *disabled = TRUE;
            return S_OK;
        }

        HRESULT __stdcall GetCurrentTransform(void*, DWRITE_MATRIX* transform) noexcept override
        {
            *transform = { 1, 0, 0, 1, 0, 0 };
            return S_OK;
        }

        HRESULT __stdcall GetPixelsPerDip(void*, FLOAT* pixels) noexcept override
        {
            *pixels = 1;
            return S_OK;
        }

        HRESULT __stdcall DrawGlyphRun(void*, FLOAT, FLOAT, DWRITE_MEASURING_MODE, DWRITE_GLYPH_RUN const* run,
            DWRITE_GLYPH_RUN_DESCRIPTION const*, IUnknown*) noexcept override
        {
            winrt::com_ptr<IDWriteFontFace> face;
            face.copy_from(run->fontFace);
            winrt::com_ptr<IDWriteLocalizedStrings> names;
            wchar_t text[128]{};
            if (name.empty() && SUCCEEDED(face.as<IDWriteFontFace3>()->GetFamilyNames(names.put())) &&
                SUCCEEDED(names->GetString(0, text, UINT32(std::size(text)))))
            {
                name = text;
            }
            return S_OK;
        }

        HRESULT __stdcall DrawUnderline(void*, FLOAT, FLOAT, DWRITE_UNDERLINE const*, IUnknown*) noexcept override
        {
            return S_OK;
        }

        HRESULT __stdcall DrawStrikethrough(void*, FLOAT, FLOAT, DWRITE_STRIKETHROUGH const*, IUnknown*) noexcept override
        {
            return S_OK;
        }

        HRESULT __stdcall DrawInlineObject(void*, FLOAT, FLOAT, IDWriteInlineObject*, BOOL, BOOL, IUnknown*) noexcept override
        {
            return S_OK;
        }
    };
}

bool loom_windows_text_font(LoomString const* languages, size_t count, LoomString words, LoomString* locale, LoomString* font)
{
    static thread_local std::string told[2];
    return Guarded([&] {
        std::vector<std::wstring> all;
        for (size_t i = 0; i < count; ++i)
        {
            all.emplace_back(winrt::to_hstring(std::string_view(languages[i].data, languages[i].size)));
        }
        Texts texts(Fonts::System(), Locales::Of(all));
        LoomRun run{};
        run.text = words;
        LoomText text{};
        text.layout = 1;
        text.max_width = INFINITY;
        text.runs = &run;
        text.run_count = 1;
        auto layout = texts.Layout(text);
        wchar_t name[LOCALE_NAME_MAX_LENGTH]{};
        winrt::check_hresult(layout->GetLocaleName(0, name, UINT32(std::size(name))));
        auto first = winrt::make_self<FirstFont>();
        winrt::check_hresult(layout->Draw(nullptr, first.get(), 0, 0));
        told[0] = winrt::to_string(name);
        told[1] = winrt::to_string(first->name);
        *locale = { told[0].data(), told[0].size() };
        *font = { told[1].data(), told[1].size() };
    });
}

bool loom_windows_xaml_texts(const LoomWindowsTextCase* cases, size_t count, LoomTextSize* sizes, double* scale, double* text_scale)
{
    return Guarded([&] {
        winrt::init_apartment(winrt::apartment_type::single_threaded);
        auto manager = Xaml::Hosting::WindowsXamlManager::InitializeForCurrentThread();
        Host host(400, 400);
        *scale = host.scale;
        *text_scale = winrt::Windows::UI::ViewManagement::UISettings().TextScaleFactor();
        Xaml::Hosting::DesktopWindowXamlSource source;
        auto native = source.as<IDesktopWindowXamlSourceNative>();
        winrt::check_hresult(native->AttachToWindow(host.handle));
        HWND island = nullptr;
        winrt::check_hresult(native->get_WindowHandle(&island));
        SetWindowPos(island, nullptr, 0, 0, host.width, host.height, SWP_SHOWWINDOW | SWP_NOACTIVATE);
        Xaml::Controls::Canvas canvas;
        source.Content(canvas);
        int rendered = 0;
        auto token = Xaml::Media::CompositionTarget::Rendered([&](auto&&, auto&&) { ++rendered; });
        while (rendered == 0)
        {
            MsgWaitForMultipleObjectsEx(0, nullptr, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            Pump();
        }
        Xaml::Media::CompositionTarget::Rendered(token);

        auto fonts = Fonts::System();
        for (size_t i = 0; i < count; ++i)
        {
            auto const& one = cases[i];
            Xaml::Controls::TextBlock block;
            block.Text(Wide(one.text));
            block.FontFamily(Xaml::Media::FontFamily((one.flags & LOOM_FONT_MONOSPACED) ? fonts.monospaced : fonts.family));
            block.FontSize(one.size);
            block.FontWeight(winrt::Windows::UI::Text::FontWeight{ uint16_t(one.weight == 0 ? 400 : one.weight) });
            if (one.flags & LOOM_FONT_ITALIC)
            {
                block.FontStyle(winrt::Windows::UI::Text::FontStyle::Italic);
            }
            if (one.flags & LOOM_FONT_EVEN_DIGITS)
            {
                Xaml::Documents::Typography::SetNumeralAlignment(block, Xaml::FontNumeralAlignment::Tabular);
            }
            bool finite = std::isfinite(one.max_width);
            block.TextWrapping(finite && one.max_lines != 1 ? Xaml::TextWrapping::Wrap : Xaml::TextWrapping::NoWrap);
            if (one.max_lines > 0)
            {
                block.MaxLines(int32_t(one.max_lines));
                block.TextTrimming(Xaml::TextTrimming::CharacterEllipsis);
            }
            if (one.line_height > 0)
            {
                block.LineHeight(one.line_height * TextPoints(one.size, *text_scale) / one.size);
                block.LineStackingStrategy(Xaml::LineStackingStrategy::BlockLineHeight);
            }
            canvas.Children().Append(block);
            block.Measure({ finite ? float(one.max_width) : INFINITY, INFINITY });
            auto desired = block.DesiredSize();
            sizes[i] = {};
            sizes[i].width = desired.Width;
            sizes[i].height = desired.Height;
            sizes[i].baseline = block.BaselineOffset();
        }
        source.Close();
        manager.Close();
    });
}

bool loom_windows_cost_list(uint32_t rows, double width, double height, uint32_t pushes, double step, double gap, double seconds,
    LoomWindowsCost* cost, LoomWindowsScrollCost* scrolled)
{
    *cost = {};
    *scrolled = {};
    return Guarded([&] {
        winrt::init_apartment(winrt::apartment_type::single_threaded);
        auto manager = Xaml::Hosting::WindowsXamlManager::InitializeForCurrentThread();
        Host host(width, height);
        cost->scale = host.scale;
        Xaml::Hosting::DesktopWindowXamlSource source;
        auto native = source.as<IDesktopWindowXamlSourceNative>();
        winrt::check_hresult(native->AttachToWindow(host.handle));
        HWND island = nullptr;
        winrt::check_hresult(native->get_WindowHandle(&island));
        SetWindowPos(island, nullptr, 0, 0, host.width, host.height, SWP_SHOWWINDOW | SWP_NOACTIVATE);
        Xaml::Controls::Grid grid;
        grid.Background(Xaml::Media::SolidColorBrush(winrt::Windows::UI::Color{ 255, 255, 255, 255 }));
        source.Content(grid);
        int rendered = 0;
        auto token = Xaml::Media::CompositionTarget::Rendered([&](auto&&, auto&&) { ++rendered; });
        auto frame = [&] {
            rendered = 0;
            while (rendered == 0)
            {
                MsgWaitForMultipleObjectsEx(0, nullptr, 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                Pump();
            }
        };
        auto compositor = Xaml::Hosting::ElementCompositionPreview::GetElementVisual(grid).Compositor();
        frame();
        Commit(compositor);
        Wait(1.0);
        Before before;

        auto start = Now();
        auto view = Xaml::Markup::XamlReader::Load(LR"(
<ListView xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
          FontFamily="Segoe UI" SelectionMode="None">
    <ListView.ItemContainerStyle>
        <Style TargetType="ListViewItem">
            <Setter Property="Padding" Value="0" />
            <Setter Property="MinHeight" Value="0" />
            <Setter Property="HorizontalContentAlignment" Value="Left" />
        </Style>
    </ListView.ItemContainerStyle>
    <ListView.ItemContainerTransitions>
        <TransitionCollection />
    </ListView.ItemContainerTransitions>
    <ListView.ItemTemplate>
        <DataTemplate>
            <StackPanel Orientation="Horizontal" Spacing="8" Padding="6">
                <Border Width="40" Height="40" Background="#5c6bc0" CornerRadius="20" />
                <StackPanel Width="200" Spacing="2">
                    <TextBlock FontSize="15" FontWeight="SemiBold" TextTrimming="CharacterEllipsis" TextWrapping="NoWrap" />
                    <TextBlock FontSize="14" Foreground="#707579" TextTrimming="CharacterEllipsis" TextWrapping="NoWrap" />
                </StackPanel>
                <Border Width="28" Height="18" Background="#1e88e5" CornerRadius="9" BorderBrush="#ffffff" BorderThickness="1.5" />
            </StackPanel>
        </DataTemplate>
    </ListView.ItemTemplate>
</ListView>)")
                        .as<Xaml::Controls::ListView>();
        view.ContainerContentChanging([](auto&&, Xaml::Controls::ContainerContentChangingEventArgs const& args) {
            if (args.InRecycleQueue())
            {
                return;
            }
            auto row = args.ItemContainer().ContentTemplateRoot().as<Xaml::Controls::StackPanel>();
            auto lines = row.Children().GetAt(1).as<Xaml::Controls::StackPanel>().Children();
            auto number = winrt::to_hstring(args.ItemIndex());
            lines.GetAt(0).as<Xaml::Controls::TextBlock>().Text(L"Name " + number);
            lines.GetAt(1).as<Xaml::Controls::TextBlock>().Text(L"Message number " + number + L", a line long enough to be cut at the edge");
            args.Handled(true);
        });
        std::vector<winrt::Windows::Foundation::IInspectable> items;
        items.reserve(rows);
        for (uint32_t i = 0; i < rows; ++i)
        {
            items.push_back(winrt::box_value(int32_t(i)));
        }
        view.ItemsSource(winrt::single_threaded_vector(std::move(items)));
        grid.Children().Append(view);
        auto built = Now();
        frame();
        auto drawn = Now();
        Commit(compositor);
        auto end = Now();
        cost->build_seconds = built - start;
        cost->draw_seconds = drawn - built;
        cost->total_seconds = end - start;

        auto find = [](auto&& self, Xaml::DependencyObject const& from) -> Xaml::Controls::ScrollViewer {
            if (auto found = from.try_as<Xaml::Controls::ScrollViewer>())
            {
                return found;
            }
            for (int32_t i = 0; i < Xaml::Media::VisualTreeHelper::GetChildrenCount(from); ++i)
            {
                if (auto found = self(self, Xaml::Media::VisualTreeHelper::GetChild(from, i)))
                {
                    return found;
                }
            }
            return nullptr;
        };
        auto count = [](auto&& self, Xaml::DependencyObject const& from) -> uint64_t {
            uint64_t total = 1;
            for (int32_t i = 0; i < Xaml::Media::VisualTreeHelper::GetChildrenCount(from); ++i)
            {
                total += self(self, Xaml::Media::VisualTreeHelper::GetChild(from, i));
            }
            return total;
        };
        auto scroller = find(find, view);
        winrt::check_bool(scroller != nullptr);
        if (pushes > 0)
        {
            auto layout = view.LayoutUpdated([&](auto&&, auto&&) { ++scrolled->updates; });
            Pushes(pushes, gap, seconds, scrolled, [&](uint32_t i) { scroller.ChangeView(nullptr, step * (i + 1), nullptr); });
            view.LayoutUpdated(layout);
            scrolled->at = scroller.VerticalOffset();
        }
        cost->objects = count(count, view);
        Xaml::Media::CompositionTarget::Rendered(token);
        Finish(before, cost);
        source.Close();
        manager.Close();
    });
}
