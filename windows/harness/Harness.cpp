#include "Shared.h"

#include "Renderer.h"
#include "Text.h"

#include <winternl.h>

#include <chrono>
#include <cmath>
#include <cstring>
#include <deque>
#include <memory>
#include <mutex>
#include <unordered_map>
#include <vector>

using namespace winrt::Windows::UI::Composition;

namespace loom::harness
{
    namespace
    {
        thread_local std::string error;
        thread_local PathWay paths = PathWay::Shape;
        thread_local TextWay text_way = TextWay::Coverage;
        thread_local SpringWay springs = SpringWay::Expression;
        thread_local int spring_steps = 0;
        thread_local bool removable = false;
        thread_local bool settles = true;

        double DwmSeconds()
        {
            DWORD session = 0;
            ProcessIdToSessionId(GetCurrentProcessId(), &session);
            std::vector<uint8_t> buffer(1 << 20);
            ULONG needed = 0;
            NTSTATUS status;
            while ((status = NtQuerySystemInformation(SystemProcessInformation, buffer.data(), ULONG(buffer.size()), &needed)) ==
                   NTSTATUS(0xC0000004))
            {
                buffer.resize(needed + (64 << 10));
            }
            if (status < 0)
            {
                return 0;
            }
            for (size_t offset = 0;;)
            {
                auto const& process = *reinterpret_cast<SYSTEM_PROCESS_INFORMATION const*>(buffer.data() + offset);
                if (process.ImageName.Buffer && process.ImageName.Length == 14 && _wcsnicmp(process.ImageName.Buffer, L"dwm.exe", 7) == 0 &&
                    process.SessionId == session)
                {
                    auto const* times = reinterpret_cast<LARGE_INTEGER const*>(reinterpret_cast<uint8_t const*>(&process) + 32);
                    return double(times[1].QuadPart + times[2].QuadPart) / 1e7;
                }
                if (process.NextEntryOffset == 0)
                {
                    return 0;
                }
                offset += process.NextEntryOffset;
            }
        }

        double OwnSeconds()
        {
            FILETIME created, exited, kernel, user;
            GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user);
            auto value = [](FILETIME const& t) { return double((uint64_t(t.dwHighDateTime) << 32) | t.dwLowDateTime) / 1e7; };
            return value(kernel) + value(user);
        }

        void MeasureText(void* context, LoomText const* text, LoomTextSize* size)
        {
            MeasureWith(*static_cast<loom::Texts*>(context), text, size);
        }

        uint32_t TextAt(void* context, LoomText const* text, LoomPoint size, LoomPoint point)
        {
            return TextAtWith(*static_cast<loom::Texts*>(context), text, size, point);
        }

        void ForgetText(void* context, uint64_t layout)
        {
            ForgetWith(*static_cast<loom::Texts*>(context), layout);
        }

        struct Folder
        {
            std::mutex lock;
            std::wstring path;
            std::unordered_map<std::string, std::shared_ptr<Bitmap const>> images;
        };

        Folder& TheFolder()
        {
            static Folder folder;
            return folder;
        }

        std::shared_ptr<Bitmap const> Decode(std::wstring const& file)
        {
            auto imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
            winrt::com_ptr<IWICBitmapDecoder> decoder;
            if (FAILED(imaging->CreateDecoderFromFilename(file.c_str(), nullptr, GENERIC_READ, WICDecodeMetadataCacheOnDemand, decoder.put())))
            {
                return nullptr;
            }
            winrt::com_ptr<IWICBitmapFrameDecode> frame;
            winrt::check_hresult(decoder->GetFrame(0, frame.put()));
            winrt::com_ptr<IWICFormatConverter> converter;
            winrt::check_hresult(imaging->CreateFormatConverter(converter.put()));
            winrt::check_hresult(
                converter->Initialize(frame.get(), GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, nullptr, 0, WICBitmapPaletteTypeCustom));
            auto bitmap = std::make_shared<Bitmap>();
            winrt::check_hresult(converter->GetSize(&bitmap->width, &bitmap->height));
            bitmap->pixels.resize(size_t(bitmap->width) * bitmap->height);
            winrt::check_hresult(converter->CopyPixels(nullptr, bitmap->width * 4, UINT(bitmap->pixels.size() * 4),
                reinterpret_cast<BYTE*>(bitmap->pixels.data())));
            return bitmap;
        }

        std::shared_ptr<Bitmap const> ImageNamed(std::string const& name)
        {
            auto& folder = TheFolder();
            std::lock_guard hold(folder.lock);
            auto found = folder.images.find(name);
            if (found != folder.images.end())
            {
                return found->second;
            }
            std::shared_ptr<Bitmap const> bitmap;
            if (!folder.path.empty() && name.find_first_of("/\\:") == std::string::npos)
            {
                bitmap = Decode(folder.path + L"\\" + Wide(Text(name)) + L".png");
            }
            folder.images.emplace(name, bitmap);
            return bitmap;
        }

        bool Measure(void*, LoomMeasure const* what, LoomPoint* size)
        {
            if (what->kind != LOOM_ITEM_IMAGE || !what->as.image)
            {
                return false;
            }
            auto bitmap = ImageNamed(std::string(what->as.image->name.data, what->as.image->name.size));
            if (!bitmap)
            {
                return false;
            }
            *size = { double(bitmap->width), double(bitmap->height) };
            return true;
        }


        LoomNamedColor const colors[] = { { { "text", 4 }, 0xff111111u }, { { "accent", 6 }, 0xff2080f0u } };

        LoomTheme MakeTheme()
        {
            LoomTheme theme;
            std::memset(&theme, 0, sizeof theme);
            theme.colors = colors;
            theme.color_count = 2;
            return theme;
        }
    }

    DWORD DwmProcess()
    {
        DWORD session = 0;
        ProcessIdToSessionId(GetCurrentProcessId(), &session);
        std::vector<uint8_t> buffer(1 << 20);
        ULONG needed = 0;
        NTSTATUS status;
        while ((status = NtQuerySystemInformation(SystemProcessInformation, buffer.data(), ULONG(buffer.size()), &needed)) ==
               NTSTATUS(0xC0000004))
        {
            buffer.resize(needed + (64 << 10));
        }
        if (status < 0)
        {
            return 0;
        }
        for (size_t offset = 0;;)
        {
            auto const& process = *reinterpret_cast<SYSTEM_PROCESS_INFORMATION const*>(buffer.data() + offset);
            if (process.ImageName.Buffer && process.ImageName.Length == 14 && _wcsnicmp(process.ImageName.Buffer, L"dwm.exe", 7) == 0 &&
                process.SessionId == session)
            {
                return DWORD(reinterpret_cast<uintptr_t>(process.UniqueProcessId));
            }
            if (process.NextEntryOffset == 0)
            {
                return 0;
            }
            offset += process.NextEntryOffset;
        }
    }

    void Fail(std::string message)
    {
        error = std::move(message);
    }

    LoomString Text(std::string_view text)
    {
        return { text.data(), text.size() };
    }

    void SetImageFolder(std::wstring path)
    {
        auto& folder = TheFolder();
        std::lock_guard hold(folder.lock);
        if (folder.path != path)
        {
            folder.path = std::move(path);
            folder.images.clear();
        }
    }

    Images const& FolderImages()
    {
        static Images const images = ImageNamed;
        return images;
    }

    std::wstring Wide(LoomString text)
    {
        int length = MultiByteToWideChar(CP_UTF8, 0, text.data, int(text.size), nullptr, 0);
        std::wstring wide(size_t(length), L'\0');
        MultiByteToWideChar(CP_UTF8, 0, text.data, int(text.size), wide.data(), length);
        return wide;
    }

    winrt::Windows::System::DispatcherQueueController Start()
    {
        static CO_MTA_USAGE_COOKIE const usage = [] {
            CO_MTA_USAGE_COOKIE cookie{};
            winrt::check_hresult(CoIncrementMTAUsage(&cookie));
            return cookie;
        }();
        HRESULT result = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
        if (FAILED(result) && result != RPC_E_CHANGED_MODE)
        {
            winrt::throw_hresult(result);
        }
        if (winrt::Windows::System::DispatcherQueue::GetForCurrentThread())
        {
            return nullptr;
        }
        DispatcherQueueOptions options{ sizeof(options), DQTYPE_THREAD_CURRENT, DQTAT_COM_STA };
        winrt::Windows::System::DispatcherQueueController controller{ nullptr };
        winrt::check_hresult(CreateDispatcherQueueController(options,
            reinterpret_cast<ABI::Windows::System::IDispatcherQueueController**>(winrt::put_abi(controller))));
        return controller;
    }

    void Stop(winrt::Windows::System::DispatcherQueueController& controller)
    {
        if (!controller)
        {
            return;
        }
        auto stopping = controller.ShutdownQueueAsync();
        while (stopping.Status() == winrt::Windows::Foundation::AsyncStatus::Started)
        {
            MsgWaitForMultipleObjectsEx(0, nullptr, 10, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            Pump();
        }
        controller = nullptr;
    }

    void Pump()
    {
        MSG message;
        while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE))
        {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    uint32_t TextWayValue()
    {
        return uint32_t(text_way);
    }

    LoomApp AppFor(loom::Texts& texts)
    {
        LoomApp app;
        std::memset(&app, 0, sizeof app);
        app.context = &texts;
        app.measure_text = MeasureText;
        app.text_at = TextAt;
        app.forget_text = ForgetText;
        app.measure = Measure;
        return app;
    }

    void MeasureWith(loom::Texts& texts, LoomText const* text, LoomTextSize* size)
    {
        try
        {
            texts.Measure(*text, *size);
        }
        catch (...)
        {
            *size = {};
        }
    }

    uint32_t TextAtWith(loom::Texts& texts, LoomText const* text, LoomPoint size, LoomPoint point)
    {
        try
        {
            return texts.At(*text, size, point);
        }
        catch (...)
        {
            return LOOM_NO_INDEX;
        }
    }

    bool Hear(LoomView* view, Renderer& renderer, double now)
    {
        bool heard = false;
        LoomId id = 0;
        double at = 0;
        double rest = 0;
        while (renderer.NextScrolled(id, at, rest))
        {
            heard |= loom_view_scrolled(view, now, id, at, rest) == LOOM_OK;
        }
        return heard;
    }

    void Obey(LoomView* view, Renderer& renderer)
    {
        while (auto const* event = loom_view_next_event(view))
        {
            if (event->kind == LOOM_EVENT_SCROLL)
            {
                if (auto* scroller = renderer.ScrollerOf(event->item))
                {
                    scroller->Jump(event->to);
                }
            }
        }
    }

    void ForgetWith(loom::Texts& texts, uint64_t layout)
    {
        texts.Forget(layout);
    }

    LoomTheme const& FixedTheme()
    {
        static LoomTheme const theme = MakeTheme();
        return theme;
    }

    double Now()
    {
        LARGE_INTEGER counter, frequency;
        QueryPerformanceCounter(&counter);
        QueryPerformanceFrequency(&frequency);
        return double(counter.QuadPart) / double(frequency.QuadPart);
    }

    double Utc()
    {
        FILETIME time;
        GetSystemTimePreciseAsFileTime(&time);
        uint64_t ticks = (uint64_t(time.dwHighDateTime) << 32) | time.dwLowDateTime;
        return double(ticks - 116444736000000000ull) / 1e7;
    }
}

using namespace loom;
using namespace loom::harness;

struct LoomWindowsSession
{
    winrt::Windows::System::DispatcherQueueController controller{ nullptr };
    Compositor compositor{ nullptr };
    SpriteVisual root{ nullptr };
    ContainerVisual page{ nullptr };
    std::shared_ptr<Graphics> graphics;
    std::unique_ptr<Renderer> renderer;
    std::optional<BarLook> bars;
    std::unique_ptr<loom::Texts> texts;
    LoomApp app{};
    LoomView* view = nullptr;
    LoomUpdate const* update = nullptr;
    double now = 0;
    bool moving = false;
    double at = 0;
    bool live = false;
    uint32_t width = 0;
    uint32_t height = 0;
    double points_wide = 0;
    double points_high = 0;
    double scale = 1;
    double applied = 0;
    std::vector<LoomItem> items;
    std::deque<LoomStyle> styles;
    LoomChange change{};
    LoomUpdate patched{};

    ~LoomWindowsSession()
    {
        renderer.reset();
        graphics.reset();
        page = nullptr;
        root = nullptr;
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

namespace
{
    template <typename Body>
    auto Guard(Body&& body, decltype(body()) failed) -> decltype(body())
    {
        try
        {
            return body();
        }
        catch (winrt::hresult_error const& e)
        {
            char buffer[32];
            std::snprintf(buffer, sizeof buffer, "0x%08x ", uint32_t(e.code()));
            Fail(buffer + winrt::to_string(e.message()));
        }
        catch (std::exception const& e)
        {
            Fail(e.what());
        }
        return failed;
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

    std::unique_ptr<LoomWindowsSession> Prepare(double width, double height, double scale)
    {
        auto session = std::make_unique<LoomWindowsSession>();
        session->controller = Start();
        session->width = uint32_t(std::lround(width * scale));
        session->height = uint32_t(std::lround(height * scale));
        session->points_wide = width;
        session->points_high = height;
        session->scale = scale;
        session->texts = std::make_unique<loom::Texts>(loom::Fonts::System());
        session->app = AppFor(*session->texts);
        session->compositor = Compositor();
        session->root = session->compositor.CreateSpriteVisual();
        session->root.Size({ float(session->width), float(session->height) });
        session->root.Brush(session->compositor.CreateColorBrush({ 255, 255, 255, 255 }));
        session->page = session->compositor.CreateContainerVisual();
        session->page.Scale({ float(scale), float(scale), 1.0f });
        session->root.Children().InsertAtTop(session->page);

        session->graphics = Graphics::Create(session->compositor, removable);
        session->renderer =
            std::make_unique<Renderer>(session->compositor, session->page, scale, session->graphics, Materials{}, FolderImages());
        session->renderer->Paths(paths);
        session->renderer->Springs(springs, spring_steps);
        session->renderer->UseTexts(session->texts.get(), text_way);
        return session;
    }

    bool Begin(LoomWindowsSession& session, double width, double height)
    {
        session.texts->RightToLeft(FixedTheme().right_to_left);
        return Check(loom_view_theme(session.view, &FixedTheme())) &&
            Check(loom_view_resize(session.view, width, height, session.scale)) && loom_windows_update(&session, Now());
    }

    void ApplyWhole(Renderer& renderer, LoomUpdate const& update)
    {
        std::vector<LoomChange> changes(update.item_count);
        for (size_t i = 0; i < changes.size(); ++i)
        {
            changes[i] = { uint32_t(i), LOOM_CHANGE_ADDED | LOOM_CHANGE_CHILDREN };
        }
        LoomUpdate full = update;
        full.changes = changes.data();
        full.change_count = changes.size();
        full.removed = nullptr;
        full.removed_count = 0;
        renderer.Apply(full);
    }

    Scrolled ScrolledIn(LoomWindowsSession const& session)
    {
        Scrolled scrolled;
        for (size_t i = 0; session.update && i < session.update->item_count; ++i)
        {
            if (auto const* scroller = session.renderer->ScrollerOf(session.update->items[i].id))
            {
                scrolled[session.update->items[i].id] = scroller->At();
            }
        }
        return scrolled;
    }

    LoomItem const* ScrollAt(LoomWindowsSession* session, uint32_t index)
    {
        if (!session->update || index >= session->update->item_count || session->update->items[index].kind != LOOM_ITEM_SCROLL)
        {
            error = "no scroll is there";
            return nullptr;
        }
        return &session->update->items[index];
    }

    void Settle(Compositor const& compositor)
    {
        auto until = GetTickCount64() + 40;
        while (GetTickCount64() < until)
        {
            Pump();
            Sleep(1);
        }
        auto committed = compositor.RequestCommitAsync();
        auto deadline = GetTickCount64() + 5000;
        while (committed.Status() == winrt::Windows::Foundation::AsyncStatus::Started && GetTickCount64() < deadline)
        {
            Pump();
            Sleep(1);
        }
    }

    void Give(Picture&& picture, LoomWindowsPicture* out)
    {
        out->width = picture.width;
        out->height = picture.height;
        out->pixels = new uint32_t[picture.pixels.size()];
        std::memcpy(out->pixels, picture.pixels.data(), picture.pixels.size() * sizeof(uint32_t));
    }
}

extern "C" {

LoomString loom_windows_error(void)
{
    return Text(error);
}

LoomWindowsSession* loom_windows_open(LoomString source, double width, double height, double scale)
{
    return Guard(
        [&]() -> LoomWindowsSession* {
            auto session = Prepare(width, height, scale);
            LoomPage* page = nullptr;
            LoomCompile compile{};
            compile.source = source;
            if (!Check(loom_page_compile(&compile, &page)))
            {
                return nullptr;
            }
            LoomStatus status = loom_view_create(LOOM_INTERFACE, page, &session->app, &session->view);
            loom_page_free(page);
            if (!Check(status) || !Begin(*session, width, height))
            {
                return nullptr;
            }
            return session.release();
        },
        nullptr);
}

LoomWindowsSession* loom_windows_open_saved(LoomString json, double width, double height, double scale)
{
    return Guard(
        [&]() -> LoomWindowsSession* {
            auto session = Prepare(width, height, scale);
            if (!Check(loom_saved_open(LOOM_INTERFACE, json, &session->app, &session->view)) || !Begin(*session, width, height))
            {
                return nullptr;
            }
            return session.release();
        },
        nullptr);
}

void loom_windows_close(LoomWindowsSession* session)
{
    delete session;
}

bool loom_windows_update(LoomWindowsSession* session, double now)
{
    return Guard(
        [&] {
            if (!Check(loom_view_update(session->view, now, Utc(), &session->update)))
            {
                return false;
            }
            session->now = now;
            session->at = now;
            if (session->live)
            {
                session->renderer->Keep(now);
            }
            else
            {
                session->renderer->Freeze(now);
            }
            LARGE_INTEGER start, end, frequency;
            QueryPerformanceCounter(&start);
            session->renderer->Apply(*session->update);
            Obey(session->view, *session->renderer);
            QueryPerformanceCounter(&end);
            QueryPerformanceFrequency(&frequency);
            session->applied = double(end.QuadPart - start.QuadPart) / double(frequency.QuadPart);
            bool moving = session->update->moving_until >= now;
            if (settles && !session->live && (moving || session->moving))
            {
                Settle(session->compositor);
            }
            session->moving = moving;
            return true;
        },
        false);
}

bool loom_windows_next_saved(LoomWindowsSession* session, double now)
{
    return loom_saved_next(session->view) && loom_windows_update(session, now);
}

bool loom_windows_set(LoomWindowsSession* session, LoomString name, LoomValue const* value)
{
    return Check(loom_view_set(session->view, session->now, name, value));
}

bool loom_windows_send(LoomWindowsSession* session, LoomString event, LoomValue const* arguments, size_t count)
{
    return Check(loom_view_send(session->view, session->now, event, arguments, count));
}

bool loom_windows_resize(LoomWindowsSession* session, double width, double height)
{
    return Guard(
        [&] {
            session->points_wide = width;
            session->points_high = height;
            session->width = uint32_t(std::lround(width * session->scale));
            session->height = uint32_t(std::lround(height * session->scale));
            session->root.Size({ float(session->width), float(session->height) });
            return Check(loom_view_resize(session->view, width, height, session->scale));
        },
        false);
}

double loom_windows_next(LoomWindowsSession* session)
{
    return session->update ? session->update->next : INFINITY;
}

void loom_windows_settles(bool value)
{
    settles = value;
}

void loom_windows_pump(void)
{
    Pump();
}

bool loom_windows_capture(LoomWindowsSession* session, LoomWindowsPicture* picture)
{
    return Guard(
        [&] {
            Give(Capture(session->root, session->width, session->height), picture);
            return true;
        },
        false);
}

bool loom_windows_reference(LoomWindowsSession* session, LoomWindowsPicture* picture)
{
    return Guard(
        [&] {
            Sampled sampled(*session->update, session->at);
            Give(DrawReference(sampled.Update(), session->width, session->height, session->scale, Background, FolderImages(),
                     session->texts.get(), session->update, ScrolledIn(*session)),
                picture);
            return true;
        },
        false);
}

size_t loom_windows_visual_count(LoomWindowsSession* session)
{
    return session->renderer->VisualCount();
}

size_t loom_windows_brush_count(LoomWindowsSession* session)
{
    return session->renderer->BrushCount();
}

void loom_windows_removable_device(bool value)
{
    removable = value;
}

bool loom_windows_rescale(LoomWindowsSession* session, double scale)
{
    return Guard(
        [&] {
            session->scale = scale;
            session->width = uint32_t(std::lround(session->points_wide * scale));
            session->height = uint32_t(std::lround(session->points_high * scale));
            session->root.Size({ float(session->width), float(session->height) });
            session->page.Scale({ float(scale), float(scale), 1.0f });
            session->renderer->Rescale(scale);
            return Check(loom_view_resize(session->view, session->points_wide, session->points_high, scale)) &&
                loom_windows_update(session, session->now);
        },
        false);
}

bool loom_windows_lose_device(LoomWindowsSession* session)
{
    session->graphics->Remove();
    return session->graphics->Lost();
}

bool loom_windows_recover(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            if (session->graphics->Lost() && !session->graphics->Replace())
            {
                error = "the device was not replaced";
                return false;
            }
            Settle(session->compositor);
            return !session->graphics->Lost();
        },
        false);
}

bool loom_windows_reopen(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            auto scrolled = ScrolledIn(*session);
            session->renderer.reset();
            session->renderer = std::make_unique<Renderer>(
                session->compositor, session->page, session->scale, session->graphics, Materials{}, FolderImages());
            session->renderer->Paths(paths);
            session->renderer->Springs(springs, spring_steps);
            session->renderer->UseTexts(session->texts.get(), text_way);
            session->renderer->Bars(session->bars);
            session->renderer->Freeze(session->at);
            ApplyWhole(*session->renderer, *session->update);
            for (auto const& [id, at] : scrolled)
            {
                session->renderer->ScrollerOf(id)->Jump(at);
            }
            Settle(session->compositor);
            return true;
        },
        false);
}

size_t loom_windows_repaint_count(LoomWindowsSession* session)
{
    return session->renderer->RepaintCount();
}

size_t loom_windows_surface_count(LoomWindowsSession* session)
{
    return session->renderer->SurfaceCount();
}

size_t loom_windows_created_count(LoomWindowsSession* session)
{
    return session->renderer->CreatedCount();
}

bool loom_windows_seek(LoomWindowsSession* session, double at)
{
    return Guard(
        [&] {
            session->at = at;
            session->renderer->Freeze(at);
            Settle(session->compositor);
            return true;
        },
        false);
}

bool loom_windows_bars(LoomWindowsSession* session, bool shows, bool dark, bool always, bool animates)
{
    return Guard(
        [&] {
            session->bars.reset();
            if (shows)
            {
                session->bars = dark ? BarLook::Dark() : BarLook();
                session->bars->always = always;
                session->bars->animates = animates;
            }
            session->renderer->Bars(session->bars);
            Settle(session->compositor);
            return true;
        },
        false);
}

bool loom_windows_bar_hover(LoomWindowsSession* session, uint32_t index, double x, double y)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (item)
            {
                session->renderer->ScrollerOf(item->id)->Hover(x, y);
            }
            return item != nullptr;
        },
        false);
}

bool loom_windows_bar_leave(LoomWindowsSession* session, uint32_t index)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (item)
            {
                session->renderer->ScrollerOf(item->id)->Leave();
            }
            return item != nullptr;
        },
        false);
}

uint32_t loom_windows_scroll_index(LoomWindowsSession* session, uint32_t nth)
{
    for (uint32_t i = 0; session->update && i < session->update->item_count; ++i)
    {
        if (session->update->items[i].kind == LOOM_ITEM_SCROLL && nth-- == 0)
        {
            return i;
        }
    }
    return LOOM_NO_INDEX;
}

bool loom_windows_scroll_to(LoomWindowsSession* session, uint32_t index, double to)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (!item)
            {
                return false;
            }
            auto id = item->id;
            if (!Check(loom_view_scrolled(session->view, session->now, id, to, to)) || !loom_windows_update(session, session->now))
            {
                return false;
            }
            session->renderer->ScrollerOf(id)->Jump(to);
            Settle(session->compositor);
            return true;
        },
        false);
}

bool loom_windows_scroll_at(LoomWindowsSession* session, uint32_t index, double* at, double* rest)
{
    auto const* item = ScrollAt(session, index);
    if (!item)
    {
        return false;
    }
    auto const* scroller = session->renderer->ScrollerOf(item->id);
    *at = scroller->At();
    *rest = scroller->Rest();
    return true;
}

bool loom_windows_scroll_watch(LoomWindowsSession* session, uint32_t index, double velocity, double notches, uint32_t times, double gap,
    double seconds, LoomWindowsScrolling* scrolling)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (!item)
            {
                return false;
            }
            auto id = item->id;
            auto content = session->renderer->ScrollerOf(id)->Content();
            auto properties = content.Properties();
            std::string axis = item->as.scroll->flags & LOOM_SCROLL_ACROSS ? "X" : "Y";
            auto tell = [&] {
                scrolling->items = std::max<uint64_t>(scrolling->items, session->update->item_count);
                for (size_t i = 0; i < session->update->item_count; ++i)
                {
                    auto const& found = session->update->items[i];
                    if (found.id == id)
                    {
                        auto const& s = *found.as.scroll;
                        double length = s.flags & LOOM_SCROLL_ACROSS ? found.frame.width : found.frame.height;
                        properties.InsertVector4(L"ready", { s.ready_from <= s.min + 0.5 ? -1e7f : float(s.ready_from),
                                                             s.ready_to >= s.max + length - 0.5 ? 1e7f : float(s.ready_to), float(length),
                                                             float(session->renderer->ScrollerOf(id)->At()) });
                        properties.InsertVector2(L"span", { float(s.min), float(s.max) });
                    }
                }
            };
            *scrolling = {};
            scrolling->room = INFINITY;
            scrolling->farthest = -INFINITY;
            tell();
            Settle(session->compositor);
            std::string shown = "Clamp(-v.Offset." + axis + ",v.span.X,v.span.Y)";
            auto clock = session->renderer->Time().Properties();
            double last = NAN;
            double ticked = 0;
            ClockProbe room(session->compositor, [&](ClockSample const& sample) { scrolling->room = std::min(scrolling->room, sample.value); });
            ClockProbe behind(session->compositor, [&](ClockSample const& sample) {
                scrolling->behind = std::max(scrolling->behind, std::abs(sample.value));
            });
            ClockProbe where(session->compositor, [&](ClockSample const& sample) {
                if (sample.clock - ticked > 0.001 && !std::isnan(last))
                {
                    scrolling->fastest = std::max(scrolling->fastest, std::abs(sample.value - last) / (sample.clock - ticked));
                }
                scrolling->frames += sample.value != last;
                last = sample.value;
                ticked = sample.clock;
                scrolling->farthest = std::max(scrolling->farthest, sample.value);
            });
            room.Follow("Min(" + shown + "-v.ready.X,v.ready.Y-" + shown + "-v.ready.Z)", clock, content);
            behind.Follow(shown + "-v.ready.W", clock, content);
            where.Follow("-v.Offset." + axis, clock, content);
            auto until = Now() + seconds;
            double next = Now();
            uint32_t sent = 0;
            while (Now() < until)
            {
                if (sent < times && Now() >= next)
                {
                    ++sent;
                    next += gap;
                    auto* scroller = session->renderer->ScrollerOf(id);
                    if (notches != 0)
                    {
                        scroller->Notch(notches);
                    }
                    else
                    {
                        scroller->Fling(velocity);
                    }
                }
                Pump();
                auto started = Now();
                if (Hear(session->view, *session->renderer, started))
                {
                    if (!loom_windows_update(session, started))
                    {
                        return false;
                    }
                    tell();
                    ++scrolling->updates;
                    scrolling->slowest = std::max(scrolling->slowest, Now() - started);
                }
                Sleep(1);
                scrolling->longest = std::max(scrolling->longest, Now() - started);
            }
            auto const* scroller = session->renderer->ScrollerOf(id);
            scrolling->at = scroller->At();
            scrolling->rest = scroller->Rest();
            return true;
        },
        false);
}

void loom_windows_images(LoomString folder)
{
    SetImageFolder(Wide(folder));
}

bool loom_windows_check(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            auto scratch = session->compositor.CreateContainerVisual();
            Renderer fresh(session->compositor, scratch, session->scale, session->graphics, Materials{}, FolderImages());
            fresh.Paths(paths);
            fresh.Springs(springs, spring_steps);
            fresh.UseTexts(session->texts.get(), text_way);
            fresh.Freeze(session->at);
            ApplyWhole(fresh, *session->update);
            auto mine = session->renderer->Dump();
            auto theirs = fresh.Dump();
            if (mine == theirs)
            {
                return true;
            }
            size_t start = 0;
            size_t line = 1;
            while (start < mine.size() && start < theirs.size())
            {
                auto a = mine.find('\n', start);
                auto b = theirs.find('\n', start);
                if (a != b || mine.compare(start, a - start, theirs, start, b - start) != 0)
                {
                    break;
                }
                start = a + 1;
                ++line;
            }
            auto take = [&](std::string const& text) {
                auto end = text.find('\n', start);
                return start < text.size() ? text.substr(start, end == std::string::npos ? std::string::npos : end - start) : std::string("(end)");
            };
            Fail("line " + std::to_string(line) + " differs from a fresh renderer's:\n  " + take(mine) + "\n  " + take(theirs) +
                "\nwhole tree:\n" + mine + "fresh tree:\n" + theirs);
            return false;
        },
        false);
}

size_t loom_windows_item_count(LoomWindowsSession* session)
{
    return session->update ? session->update->item_count : 0;
}

size_t loom_windows_text_count(LoomWindowsSession* session)
{
    return session->texts->Kept();
}

void* loom_windows_texts_open(LoomApp* app)
{
    try
    {
        auto texts = std::make_unique<loom::Texts>(loom::Fonts::System());
        texts->RightToLeft(FixedTheme().right_to_left);
        *app = AppFor(*texts);
        return texts.release();
    }
    catch (...)
    {
        return nullptr;
    }
}

size_t loom_windows_texts_kept(void* texts)
{
    return static_cast<loom::Texts*>(texts)->Kept();
}

void loom_windows_texts_close(void* texts)
{
    delete static_cast<loom::Texts*>(texts);
}

uint32_t loom_windows_text_at(LoomWindowsSession* session, LoomString name, double x, double y)
{
    std::string_view wanted(name.data, name.size);
    for (size_t i = 0; session->update && i < session->update->item_count; ++i)
    {
        auto const& item = session->update->items[i];
        if (item.kind == LOOM_ITEM_TEXT && item.as.text && std::string_view(item.name.data, item.name.size) == wanted)
        {
            return TextAtWith(*session->texts, item.as.text, { item.frame.width, item.frame.height }, { x, y });
        }
    }
    return LOOM_NO_INDEX;
}

bool loom_windows_restyle(LoomWindowsSession* session, uint32_t index, LoomWindowsRestyle const* restyle)
{
    return Guard(
        [&] {
            auto const& update = *session->update;
            if (index >= update.item_count)
            {
                Fail("no item at that index");
                return false;
            }
            std::vector<LoomItem> items(update.items, update.items + update.item_count);
            LoomStyle style{};
            if (items[index].style)
            {
                style = *items[index].style;
            }
            else
            {
                style.opacity = 1;
                style.fade = 1;
                style.anchor = { 0.5, 0.5 };
                style.scale = { 1, 1 };
                style.grow = { 1, 1 };
            }
            style.tilt = { restyle->tilt_x, restyle->tilt_y };
            style.perspective = restyle->perspective;
            style.blur = restyle->blur;
            style.hides_back = restyle->hides_back;
            session->styles.push_back(style);
            items[index].style = &session->styles.back();
            session->items.swap(items);
            session->change = { index, LOOM_CHANGE_STYLE };
            session->patched = update;
            session->patched.items = session->items.data();
            session->patched.changes = &session->change;
            session->patched.change_count = 1;
            session->patched.removed = nullptr;
            session->patched.removed_count = 0;
            session->update = &session->patched;
            session->renderer->Apply(session->patched);
            return true;
        },
        false);
}

double loom_windows_apply_seconds(LoomWindowsSession* session)
{
    return session->applied;
}

size_t loom_windows_dwm_private_bytes(void)
{
    DWORD session = 0;
    ProcessIdToSessionId(GetCurrentProcessId(), &session);
    std::vector<uint8_t> buffer(1 << 20);
    ULONG needed = 0;
    NTSTATUS status;
    while ((status = NtQuerySystemInformation(SystemProcessInformation, buffer.data(), ULONG(buffer.size()), &needed)) ==
           NTSTATUS(0xC0000004))
    {
        buffer.resize(needed + (64 << 10));
    }
    if (status < 0)
    {
        return 0;
    }
    for (size_t offset = 0;;)
    {
        auto const& process = *reinterpret_cast<SYSTEM_PROCESS_INFORMATION const*>(buffer.data() + offset);
        if (process.ImageName.Buffer && process.ImageName.Length == 14 && _wcsnicmp(process.ImageName.Buffer, L"dwm.exe", 7) == 0 &&
            process.SessionId == session)
        {
            return process.PagefileUsage;
        }
        if (process.NextEntryOffset == 0)
        {
            return 0;
        }
        offset += process.NextEntryOffset;
    }
}

bool loom_windows_play(LoomWindowsSession* session, double seconds, LoomWindowsPlay* play)
{
    return Guard(
        [&] {
            session->renderer->Run(session->at);
            auto dwm = DwmSeconds();
            auto own = OwnSeconds();
            play->frames = Watch(session->root, seconds);
            play->dwm_seconds = DwmSeconds() - dwm;
            play->own_seconds = OwnSeconds() - own;
            session->renderer->Freeze(session->at);
            return true;
        },
        false);
}

double loom_windows_now(void)
{
    return Now();
}

double loom_windows_next_frame(void)
{
    return Clock::NextFrame();
}

double loom_windows_refresh_period(void)
{
    return Clock::RefreshPeriod();
}

bool loom_windows_live(LoomWindowsSession* session, double wait)
{
    return Guard(
        [&] {
            session->live = true;
            session->renderer->Run(Now());
            auto until = Now() + wait;
            while (Now() < until)
            {
                Pump();
                Sleep(1);
            }
            return session->renderer->ClockNow().anchored;
        },
        false);
}

size_t loom_windows_probe(LoomWindowsSession* session, uint32_t index, LoomString value, double seconds, LoomWindowsSample* samples,
    size_t capacity)
{
    return Guard(
        [&]() -> size_t {
            if (!session->update || index >= session->update->item_count)
            {
                error = "no such item";
                return 0;
            }
            auto visual = session->renderer->VisualOf(session->update->items[index].id);
            if (!visual)
            {
                error = "the item has no visual";
                return 0;
            }
            auto& clock = session->renderer->Time();
            size_t count = 0;
            ClockProbe probe(session->compositor, [&](ClockSample const& sample) {
                if (count < capacity)
                {
                    samples[count++] = { clock.Media(sample.clock), sample.value };
                }
            });
            probe.Follow(std::string(value.data, value.size), clock.Properties(), visual);
            auto until = Now() + seconds;
            while (Now() < until)
            {
                Pump();
                Sleep(1);
            }
            probe.Stop();
            return count;
        },
        size_t(0));
}

bool loom_windows_model(LoomWindowsSession* session, uint32_t index, LoomString what, double at, double* value)
{
    return Guard(
        [&] {
            if (!session->update || index >= session->update->item_count)
            {
                error = "no such item";
                return false;
            }
            Sampled sampled(*session->update, at);
            auto const& item = sampled.Update().items[index];
            std::string name(what.data, what.size);
            LoomStyle plain{};
            plain.opacity = 1;
            auto const& style = item.style ? *item.style : plain;
            if (name == "x")
            {
                *value = item.frame.x;
            }
            else if (name == "width")
            {
                *value = item.frame.width;
            }
            else if (name == "offset.x")
            {
                *value = style.offset.x;
            }
            else if (name == "opacity")
            {
                *value = style.opacity;
            }
            else
            {
                error = "unknown model value " + name;
                return false;
            }
            return true;
        },
        false);
}

size_t loom_windows_anchor_marks(LoomWindowsSession* session, uint32_t count, double spacing, LoomWindowsSample* errors)
{
    return Guard(
        [&]() -> size_t {
            auto& clock = session->renderer->Time();
            auto properties = session->compositor.CreatePropertySet();
            properties.InsertScalar(L"mark", 0);
            struct Placed
            {
                ClockFrame frame;
                double seen = std::numeric_limits<double>::quiet_NaN();
            };
            std::vector<Placed> placed(count);
            ClockProbe probe(session->compositor, [&](ClockSample const& sample) {
                auto number = size_t(std::lround(sample.value));
                if (number >= 1 && number <= placed.size() && std::isnan(placed[number - 1].seen))
                {
                    placed[number - 1].seen = clock.Media(sample.clock);
                }
            });
            probe.Follow("v.mark", clock.Properties(), properties);
            for (uint32_t i = 0; i < count; ++i)
            {
                auto until = Now() + spacing;
                while (Now() < until)
                {
                    Pump();
                    Sleep(1);
                }
                session->renderer->Keep(Now());
                placed[i].frame = Clock::Frame();
                properties.InsertScalar(L"mark", float(i + 1));
            }
            auto until = Now() + 0.2;
            while (Now() < until)
            {
                Pump();
                Sleep(1);
            }
            probe.Stop();
            for (uint32_t i = 0; i < count; ++i)
            {
                auto const& frame = placed[i].frame;
                double next = Clock::Seconds(frame.target + frame.period);
                errors[i] = { placed[i].seen - next, frame.period > 0 ? Clock::Seconds(frame.period) : 0 };
            }
            return count;
        },
        size_t(0));
}

void loom_windows_spring_way(uint32_t value, uint32_t steps)
{
    springs = SpringWay(value);
    spring_steps = int(steps);
}

void loom_windows_path_way(uint32_t value)
{
    paths = PathWay(value);
}

void loom_windows_text_way(uint32_t value)
{
    text_way = TextWay(value);
}

void loom_windows_picture_free(LoomWindowsPicture* picture)
{
    delete[] picture->pixels;
    picture->pixels = nullptr;
}

bool loom_windows_save_png(LoomWindowsPicture const* picture, LoomString path)
{
    return Guard(
        [&] {
            Picture copy{ picture->width, picture->height,
                std::vector<uint32_t>(picture->pixels, picture->pixels + size_t(picture->width) * picture->height) };
            SavePng(copy, Wide(path));
            return true;
        },
        false);
}
}
