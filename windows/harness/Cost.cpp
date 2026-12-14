#include "Shared.h"

#include "Renderer.h"
#include "Text.h"

#include <windows.ui.composition.interop.h>
#undef GetCurrentTime
#include <windows.ui.xaml.hosting.desktopwindowxamlsource.h>
#include <winrt/Windows.UI.Composition.Desktop.h>
#include <winrt/Windows.UI.Text.h>
#include <winrt/Windows.UI.Xaml.Controls.h>
#include <winrt/Windows.UI.Xaml.Documents.h>
#include <winrt/Windows.UI.Xaml.Hosting.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Xaml.h>

#include <pdh.h>
#include <pdhmsg.h>
#include <psapi.h>

#include <cmath>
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

    void Wait(double seconds)
    {
        auto until = Now() + seconds;
        while (Now() < until)
        {
            MsgWaitForMultipleObjectsEx(0, nullptr, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            Pump();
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

bool loom_windows_cost_loom(LoomString source, double width, double height, LoomWindowsCost* cost)
{
    *cost = {};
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
        auto renderer = std::make_unique<Renderer>(compositor, page, host.scale, graphics, Materials{}, FolderImages());
        Commit(compositor);
        Wait(1.0);
        Before before;

        auto start = Now();
        LoomPage* compiled = nullptr;
        LoomCompile compile{};
        compile.source = source;
        LoomView* view = nullptr;
        LoomUpdate const* update = nullptr;
        if (!Check(loom_page_compile(&compile, &compiled)))
        {
            return;
        }
        loom::Texts texts(loom::Fonts::System());
        LoomApp app = AppFor(texts);
        texts.RightToLeft(FixedTheme().right_to_left);
        renderer->UseTexts(&texts, TextWay(TextWayValue()));
        LoomStatus status = loom_view_create(LOOM_INTERFACE, compiled, &app, &view);
        loom_page_free(compiled);
        if (!Check(status) || !Check(loom_view_theme(view, &FixedTheme())) || !Check(loom_view_resize(view, width, height, host.scale)) ||
            !Check(loom_view_update(view, Now(), Utc(), &update)))
        {
            if (view)
            {
                loom_view_free(view);
            }
            return;
        }
        auto built = Now();
        renderer->Freeze(built);
        renderer->Apply(*update);
        auto drawn = Now();
        Commit(compositor);
        auto end = Now();
        cost->build_seconds = built - start;
        cost->draw_seconds = drawn - built;
        cost->total_seconds = end - start;
        cost->objects = renderer->VisualCount();
        Finish(before, cost);

        renderer.reset();
        graphics.reset();
        loom_view_free(view);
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
            LoomText text{};
            text.layout = i + 1;
            text.max_width = one.max_width;
            text.runs = &run;
            text.run_count = 1;
            text.truncation = one.truncation;
            text.max_lines = one.max_lines;
            text.line_height = one.line_height;
            texts.Measure(text, sizes[i]);
        }
    });
}

bool loom_windows_xaml_texts(const LoomWindowsTextCase* cases, size_t count, LoomTextSize* sizes, double* scale)
{
    return Guarded([&] {
        winrt::init_apartment(winrt::apartment_type::single_threaded);
        auto manager = Xaml::Hosting::WindowsXamlManager::InitializeForCurrentThread();
        Host host(400, 400);
        *scale = host.scale;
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
                block.LineHeight(one.line_height);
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
