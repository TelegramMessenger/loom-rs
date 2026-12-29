#include "Shared.h"

#include "Devices.h"
#include "Keyboard.h"
#include "Effect.h"
#include "Items.h"
#include "Materials.h"
#include "Pointer.h"
#include "Renderer.h"
#include "Text.h"

#include <d3d11_4.h>
#include <d3d12.h>
#include <dxgi.h>
#include <winternl.h>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <deque>
#include <iterator>
#include <memory>
#include <mutex>
#include <optional>
#include <stdexcept>
#include <string>
#include <thread>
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
        thread_local std::wstring text_family;
        thread_local SpringWay springs = SpringWay::Expression;
        thread_local int spring_steps = 0;
        thread_local bool removable = false;
        thread_local bool shares_device = false;
        thread_local LoomWindowsGiven gives_device = LOOM_WINDOWS_GIVES_NO_FUNCTION;
        thread_local bool settles = true;

        struct Refuses : winrt::implements<Refuses, winrt::Windows::Foundation::IInspectable,
                             winrt::UICompositionInterop::ICompositionGraphicsDeviceInterop>
        {
            HRESULT STDMETHODCALLTYPE GetRenderingDevice(IUnknown** device) noexcept override
            {
                *device = nullptr;
                return E_FAIL;
            }

            HRESULT STDMETHODCALLTYPE SetRenderingDevice(IUnknown*) noexcept override
            {
                return DXGI_ERROR_DEVICE_REMOVED;
            }
        };

        void FinishDrawingBeforeRemoval(Graphics const& graphics)
        {
            winrt::com_ptr<ID3D11DeviceContext> context;
            graphics.d3d->GetImmediateContext(context.put());
            context->Flush();
            winrt::com_ptr<ID3D12Fence> drawn;
            winrt::check_hresult(graphics.d3d12.as<ID3D12Device>()->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(drawn.put())));
            winrt::check_hresult(graphics.queue.as<ID3D12CommandQueue>()->Signal(drawn.get(), 1));
            winrt::check_hresult(drawn->SetEventOnCompletion(1, nullptr));
        }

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
    }

    namespace
    {
        template <typename Read>
        auto OfDwm(Read&& read) -> decltype(read(std::declval<SYSTEM_PROCESS_INFORMATION const&>()))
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
                return {};
            }
            for (size_t offset = 0;;)
            {
                auto const& process = *reinterpret_cast<SYSTEM_PROCESS_INFORMATION const*>(buffer.data() + offset);
                if (process.ImageName.Buffer && process.ImageName.Length == 14 &&
                    _wcsnicmp(process.ImageName.Buffer, L"dwm.exe", 7) == 0 && process.SessionId == session)
                {
                    return read(process);
                }
                if (process.NextEntryOffset == 0)
                {
                    return {};
                }
                offset += process.NextEntryOffset;
            }
        }
    }

    DWORD DwmProcess()
    {
        return OfDwm([](auto const& process) { return DWORD(reinterpret_cast<uintptr_t>(process.UniqueProcessId)); });
    }

    uint64_t DwmCycles()
    {
        constexpr size_t CycleTime = 24;
        return OfDwm([](auto const& process) {
            uint64_t cycles = 0;
            std::memcpy(&cycles, reinterpret_cast<uint8_t const*>(&process) + CycleTime, sizeof cycles);
            return cycles;
        });
    }

    void Fail(std::string message)
    {
        error = std::move(message);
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

    uint32_t TextWayValue()
    {
        return uint32_t(text_way);
    }
}

using namespace loom;
using namespace loom::harness;

namespace
{
    winrt::Windows::UI::Color ColorOf(LoomColor color)
    {
        return { uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) };
    }

    class TestMaterial final : public Material
    {
    public:
        TestMaterial(uint32_t kind, LoomColor color, double blur) : m_kind(kind), m_color(color), m_blur(blur)
        {
        }

        std::string Shape() const override
        {
            switch (m_kind)
            {
            case LOOM_WINDOWS_MATERIAL_FLAT:
                return "flat";
            case LOOM_WINDOWS_MATERIAL_BLURRED:
                return "blurred " + std::to_string(m_blur);
            default:
                return "fading";
            }
        }

        CompositionBrush Make(Compositor const& compositor) const override
        {
            if (m_kind == LOOM_WINDOWS_MATERIAL_FLAT)
            {
                return compositor.CreateColorBrush(ColorOf(m_color));
            }
            if (m_kind == LOOM_WINDOWS_MATERIAL_BLURRED)
            {
                auto blurred = BlurEffect(float(m_blur), true, CompositionEffectSourceParameter(L"Backdrop"));
                auto factory = compositor.CreateEffectFactory(OverEffect(blurred, FloodEffect(L"Tint", ColorOf(m_color))), { L"Tint.Color" });
                auto brush = factory.CreateBrush();
                brush.SetSourceParameter(L"Backdrop", compositor.CreateBackdropBrush());
                return brush;
            }
            auto brush = compositor.CreateLinearGradientBrush();
            brush.ColorStops().Append(compositor.CreateColorGradientStop(0, ColorOf(m_color)));
            brush.ColorStops().Append(compositor.CreateColorGradientStop(1, ColorOf(m_color & 0x00ffffffu)));
            return brush;
        }

        void Recolor(CompositionBrush const& brush) const override
        {
            if (m_kind == LOOM_WINDOWS_MATERIAL_FLAT)
            {
                brush.as<CompositionColorBrush>().Color(ColorOf(m_color));
                return;
            }
            if (m_kind == LOOM_WINDOWS_MATERIAL_BLURRED)
            {
                brush.as<CompositionEffectBrush>().Properties().InsertColor(L"Tint.Color", ColorOf(m_color));
                return;
            }
            auto stops = brush.as<CompositionLinearGradientBrush>().ColorStops();
            stops.GetAt(0).Color(ColorOf(m_color));
            stops.GetAt(1).Color(ColorOf(m_color & 0x00ffffffu));
        }

    private:
        uint32_t m_kind;
        LoomColor m_color;
        double m_blur;
    };

    struct GivenMaterial
    {
        std::string name;
        uint32_t kind = 0;
        LoomColor color = 0;
        double blur = 0;
    };
}

struct AppWithDevice
{
    std::shared_ptr<Graphics> graphics;
    CompositionGraphicsDevice device{ nullptr };
    std::shared_ptr<Devices::Given> answers;
    std::shared_ptr<Devices::Given> also_answers;
    bool has = true;
    uint32_t asked = 0;
    bool replaces_in_a_picture = false;
    std::thread draws;
    std::atomic<bool> stops{ false };
    std::atomic<uint32_t> drawn{ 0 };
    std::atomic<uint32_t> failed{ 0 };

    ~AppWithDevice()
    {
        Rest();
    }

    std::shared_ptr<Devices::Given> Answers()
    {
        return std::make_shared<Devices::Given>([this](Compositor const&) -> CompositionGraphicsDevice {
            ++asked;
            return has ? device : nullptr;
        });
    }

    void DropDirect2D()
    {
        auto interop = device.as<winrt::UICompositionInterop::ICompositionGraphicsDeviceInterop>();
        winrt::check_hresult(interop->SetRenderingDevice(graphics->d3d.get()));
    }

    void Draw()
    {
        draws = std::thread([this, device = graphics->device] {
            winrt::com_ptr<ID2D1DeviceContext> context;
            winrt::com_ptr<ID2D1Bitmap1> target;
            winrt::com_ptr<ID2D1SolidColorBrush> brush;
            auto properties =
                D2D1::BitmapProperties1(D2D1_BITMAP_OPTIONS_TARGET, D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED));
            if (FAILED(device->CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE, context.put())) ||
                FAILED(context->CreateBitmap(D2D1::SizeU(256, 256), nullptr, 0, properties, target.put())) ||
                FAILED(context->CreateSolidColorBrush(D2D1::ColorF(0xff0000), brush.put())))
            {
                ++failed;
                return;
            }
            context->SetTarget(target.get());
            while (!stops)
            {
                context->BeginDraw();
                for (int i = 0; i < 50; ++i)
                {
                    context->FillEllipse(D2D1::Ellipse({ 128, 128 }, float(i), 90), brush.get());
                }
                ++(SUCCEEDED(context->EndDraw()) ? drawn : failed);
            }
        });
    }

    void Rest()
    {
        stops = true;
        if (draws.joinable())
        {
            draws.join();
        }
        stops = false;
    }
};

struct LoomWindowsSession
{
    winrt::Windows::System::DispatcherQueueController controller{ nullptr };
    Compositor compositor{ nullptr };
    SpriteVisual root{ nullptr };
    ContainerVisual page{ nullptr };
    SpriteVisual guest{ nullptr };
    std::shared_ptr<AppWithDevice> gives;
    std::shared_ptr<Devices> devices;
    std::shared_ptr<Graphics> graphics;
    winrt::com_ptr<IUnknown> removed;
    bool sparkles = false;
    std::unique_ptr<WindowRenderer> window;
    std::unique_ptr<Renderer> renderer;
    std::unique_ptr<Pointers> pointers;
    std::unique_ptr<Keyboard> keyboard;
    std::deque<std::string> events;
    std::string event;
    std::optional<BarLook> bars;
    std::optional<ControlLook> controls;
    std::unique_ptr<loom::Texts> texts;
    MaterialTable materials;
    std::vector<GivenMaterial> given;
    std::shared_ptr<MaterialKit> kit;
    std::deque<std::string> color_names;
    std::vector<LoomNamedColor> colors;
    std::string body;
    LoomNamedFont font{};
    LoomEnvironment environment{};
    LoomApp app{};
    loom::Engine engine;
    loom::PortUpdate const* update = nullptr;
    double now = 0;
    bool moving = false;
    double at = 0;
    bool live = false;
    uint32_t width = 0;
    uint32_t height = 0;
    double points_wide = 0;
    double points_high = 0;
    double scale = 1;
    double thought = 0;
    double applied = 0;
    std::vector<LoomPlace> places;
    std::deque<LoomItem> items;
    std::deque<LoomStyle> styles;
    LoomChange change{};
    loom::PortUpdate patched;
    CompositionPropertySet timeline{ nullptr };

    ~LoomWindowsSession()
    {
        keyboard.reset();
        pointers.reset();
        renderer.reset();
        window.reset();
        materials.clear();
        kit.reset();
        graphics.reset();
        devices.reset();
        timeline = nullptr;
        guest = nullptr;
        page = nullptr;
        root = nullptr;
        compositor = nullptr;
        engine.Free();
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

    Images ImagesOf(LoomWindowsSession const& session)
    {
        if (!session.gives)
        {
            return FolderImages();
        }
        return [app = session.gives, images = FolderImages()](std::string const& name) {
            if (std::exchange(app->replaces_in_a_picture, false))
            {
                app->graphics->Replace();
            }
            return images(name);
        };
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
        auto fonts = loom::Fonts::System();
        if (!text_family.empty())
        {
            fonts.family = text_family;
        }
        session->texts = std::make_unique<loom::Texts>(fonts);
        session->app = AppFor(*session->texts);
        session->compositor = Compositor();
        session->root = session->compositor.CreateSpriteVisual();
        session->root.Size({ float(session->width), float(session->height) });
        session->root.Brush(session->compositor.CreateColorBrush({ 255, 255, 255, 255 }));
        session->page = session->compositor.CreateContainerVisual();
        session->page.Scale({ float(scale), float(scale), 1.0f });
        session->root.Children().InsertAtTop(session->page);

        if (gives_device)
        {
            session->gives = std::make_shared<AppWithDevice>();
            session->gives->graphics = Graphics::Create(session->compositor, removable, D2D1_FACTORY_TYPE_MULTI_THREADED);
            session->gives->has = gives_device != LOOM_WINDOWS_GIVES_NOTHING;
            if (gives_device == LOOM_WINDOWS_GIVES_A_LOST_DEVICE)
            {
                session->removed = session->gives->graphics->d3d12;
                session->gives->graphics->Remove();
            }
            session->gives->device = session->gives->graphics->composition;
            if (gives_device == LOOM_WINDOWS_GIVES_NO_DIRECT2D)
            {
                session->gives->DropDirect2D();
            }
            else if (gives_device == LOOM_WINDOWS_GIVES_ANOTHER_COMPOSITORS)
            {
                session->gives->device = Graphics::Create(Compositor())->composition;
            }
            session->gives->answers = session->gives->Answers();
            session->devices = Devices::For(session->compositor, session->gives->answers);
            session->graphics = session->devices->Shared();
        }
        else if (shares_device)
        {
            session->devices = Devices::For(session->compositor);
            session->graphics = session->devices->Shared();
            session->graphics->removable = removable;
            if (!session->graphics->Replace())
            {
                throw std::runtime_error("the shared device was not replaced");
            }
        }
        else
        {
            session->graphics = Graphics::Create(session->compositor, removable);
        }
        session->window = std::make_unique<WindowRenderer>(session->compositor, scale, session->graphics, ImagesOf(*session));
        session->renderer = std::make_unique<Renderer>(*session->window, session->page);
        session->window->Paths(paths);
        session->window->Springs(springs, spring_steps);
        session->renderer->UseTexts(session->texts.get(), text_way);
        session->renderer->Recovers([session = session.get()] {
            session->sparkles = session->renderer->Watch(session->points_wide, session->points_high, true);
        });
        return session;
    }

    Graphics& MadeBy(LoomWindowsSession& session)
    {
        return session.gives ? *session.gives->graphics : *session.graphics;
    }

    std::shared_ptr<Material const> MaterialOf(LoomWindowsSession& session, LoomWindowsMaterial const& material)
    {
        if (material.kind < LOOM_WINDOWS_MATERIAL_ACRYLIC)
        {
            return std::make_shared<TestMaterial>(material.kind, material.color, material.blur);
        }
        if (!session.kit)
        {
            session.kit = std::make_shared<MaterialKit>(session.compositor, session.graphics);
        }
        LoomPresenterMaterial given{ material.name, material.color, material.opacity, material.luminosity, material.color,
            material.kind - LOOM_WINDOWS_MATERIAL_ACRYLIC, material.saturation };
        auto look = LookOf(given);
        if (!look)
        {
            throw winrt::hresult_invalid_argument(L"the presenter refuses the material");
        }
        return loom::MaterialOf(session.kit, *look);
    }

    LoomEnvironment const& EnvironmentOf(LoomWindowsSession& session)
    {
        session.environment = FixedEnvironment();
        if (!session.colors.empty())
        {
            session.environment.colors = session.colors.data();
            session.environment.color_count = session.colors.size();
        }
        if (session.font.name.size)
        {
            session.environment.fonts = &session.font;
            session.environment.font_count = 1;
        }
        session.environment.text_scale = session.texts->TextScale();
        session.environment.parts |= LOOM_ENVIRONMENT_TEXT_SCALE;
        return session.environment;
    }

    bool Surround(LoomWindowsSession& session)
    {
        return Check(session.engine.Environment(EnvironmentOf(session))) && loom_windows_update(&session, session.now);
    }

    void ApplyWhole(Renderer& renderer, PortUpdate const& update)
    {
        std::vector<LoomChange> changes(update.frame.place_count);
        for (size_t i = 0; i < changes.size(); ++i)
        {
            changes[i] = { uint32_t(i), LOOM_CHANGE_ADDED | LOOM_CHANGE_CHILDREN };
        }
        PortUpdate full = update;
        full.changed.changes = changes.data();
        full.changed.change_count = changes.size();
        full.changed.removed = nullptr;
        full.changed.removed_count = 0;
        renderer.Apply(full);
    }

    Scrolled ScrolledIn(LoomWindowsSession const& session)
    {
        Scrolled scrolled;
        Items const items(session.update);
        for (size_t i = 0; i < items.Count(); ++i)
        {
            if (auto const* scroller = session.renderer->ScrollerOf(items[i].id))
            {
                scrolled[items[i].id] = scroller->At();
            }
        }
        return scrolled;
    }

    void Listen(LoomWindowsSession& session)
    {
        Obey(
            session.engine, *session.renderer, [&](std::string const& event) { session.events.push_back(event); },
            [&](LoomId item) { session.events.push_back("focus " + std::to_string(item)); });
    }

    Pointers& PointersOf(LoomWindowsSession& session)
    {
        if (!session.pointers)
        {
            session.pointers = std::make_unique<Pointers>(session.engine.Port(), *session.renderer, PointerRules{});
        }
        return *session.pointers;
    }

    Keyboard& KeyboardOf(LoomWindowsSession& session)
    {
        if (!session.keyboard)
        {
            session.keyboard = std::make_unique<Keyboard>(session.engine.Port(), *session.renderer);
        }
        return *session.keyboard;
    }

    KeyPress PressOf(LoomWindowsKey const& key)
    {
        return { key.key, key.scan, key.extended, key.down, key.repeats, key.modifiers, key.time };
    }

    LoomItem const* ScrollAt(LoomWindowsSession* session, uint32_t index)
    {
        Items const items(session->update);
        if (index >= items.Count() || items[index].kind != LOOM_ITEM_SCROLL)
        {
            error = "no scroll is there";
            return nullptr;
        }
        return &items[index];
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

    constexpr double Patience = 60;
    constexpr double Doubt = 5;
    constexpr uint64_t MostFrames = 20'000;

    template <typename Ready>
    std::optional<double> Within(double seconds, Ready&& ready)
    {
        double begun = Now();
        while (!ready())
        {
            if (Now() - begun > seconds)
            {
                return std::nullopt;
            }
            Pump();
            Sleep(1);
        }
        return Now() - begun;
    }

    template <typename Ready>
    void Await(char const* otherwise, Ready&& ready)
    {
        if (!Within(Patience, ready))
        {
            throw std::runtime_error(otherwise);
        }
    }

    CompositionPropertySet const& TimelineOf(LoomWindowsSession& session)
    {
        if (!session.timeline)
        {
            constexpr double Span = 1e6;
            session.timeline = session.compositor.CreatePropertySet();
            session.timeline.InsertScalar(L"t", 0);
            auto linear = session.compositor.CreateLinearEasingFunction();
            auto runs = session.compositor.CreateScalarKeyFrameAnimation();
            runs.InsertKeyFrame(0, 0, linear);
            runs.InsertKeyFrame(1, float(Span), linear);
            runs.Duration(winrt::Windows::Foundation::TimeSpan(int64_t(Span * 1e7)));
            session.timeline.StartAnimation(L"t", runs);
            session.compositor.GlobalPlaybackRate(1);
        }
        return session.timeline;
    }

    class Echo
    {
    public:
        explicit Echo(LoomWindowsSession& session)
            : m_session(session), m_marks(session.compositor.CreatePropertySet()), m_probe(session.compositor, [this](ClockSample const& sample) {
                  m_answered = int(std::lround(sample.value));
                  m_at = sample.clock;
              })
        {
            m_marks.InsertScalar(L"mark", 0);
            m_probe.Follow("v.mark", TimelineOf(session), m_marks);
        }

        void Ask()
        {
            if (Answered())
            {
                m_since = Now();
            }
            m_marks.InsertScalar(L"mark", float(++m_asked));
        }

        double Wait()
        {
            Ask();
            while (!Answers())
            {
                Pump();
                Sleep(1);
            }
            return m_at;
        }

        bool Answers()
        {
            if (!Answered() && Now() - m_since > Doubt)
            {
                Examine();
            }
            return Answered();
        }

    private:
        bool Answered() const
        {
            return m_answered == m_asked;
        }

        void Examine()
        {
            using winrt::Windows::Foundation::AsyncStatus;
            int question = m_asked;
            auto answered = [this] { return Answered(); };
            auto came = [](std::optional<double> const& seconds) {
                char text[40];
                std::snprintf(text, sizeof text, "%.3f s", seconds.value_or(0));
                return seconds ? std::string(text) : std::string("nothing");
            };
            auto commit = m_session.compositor.RequestCommitAsync();
            auto committed = Within(Doubt, [&] { return commit.Status() != AsyncStatus::Started; });
            auto late = Within(Doubt, answered);
            Ask();
            auto again = Within(Doubt, answered);
            Echo other(m_session);
            other.Ask();
            auto anew = Within(Doubt, [&] { return other.Answered(); });
            char asked[80];
            std::snprintf(asked, sizeof asked, "no answer to question %d in %g s, at rate %g", question, Doubt,
                m_session.compositor.GlobalPlaybackRate());
            std::string facts = std::string(asked) + ". Then a commit: " + came(committed) + ", the answer: " + came(late) +
                ", a second question: " + came(again) + ", a new probe: " + came(anew);
            std::fprintf(stderr, "the compositor: %s\n", facts.c_str());
            if (!again && !Within(Patience - (Now() - m_since), answered))
            {
                throw std::runtime_error("the compositor doesn't answer: " + facts);
            }
        }

        LoomWindowsSession& m_session;
        CompositionPropertySet m_marks;
        int m_asked = 0;
        int m_answered = 0;
        double m_since = 0;
        double m_at = 0;
        ClockProbe m_probe;
    };

    double Pace(LoomWindowsSession& session, double rate)
    {
        Echo echo(session);
        echo.Wait();
        session.compositor.GlobalPlaybackRate(float(rate));
        echo.Wait();
        return echo.Wait();
    }

    void Give(Picture&& picture, LoomWindowsPicture* out)
    {
        out->width = picture.width;
        out->height = picture.height;
        out->pixels = new uint32_t[picture.pixels.size()];
        std::memcpy(out->pixels, picture.pixels.data(), picture.pixels.size() * sizeof(uint32_t));
    }

    template<typename Read>
    LoomWindowsSession* Open(double width, double height, double scale, Read read)
    {
        return Guard(
            [&]() -> LoomWindowsSession* {
                auto session = Prepare(width, height, scale);
                LoomPage* page = nullptr;
                if (!Check(read(&page)))
                {
                    return nullptr;
                }
                bool opened = Check(session->engine.Create(page, session->app, EnvironmentOf(*session), SettingsAt(scale)));
                loom_page_free(page);
                if (!opened || !Check(session->engine.Resize(width, height, scale)) || !loom_windows_update(session.get(), Now()))
                {
                    return nullptr;
                }
                return session.release();
            },
            nullptr);
    }
}

extern "C" {

LoomString loom_windows_error(void)
{
    return Text(error);
}

LoomWindowsSession* loom_windows_open(LoomString source, double width, double height, double scale)
{
    LoomCompile compile{};
    compile.source = source;
    return Open(width, height, scale, [&](LoomPage** page) { return loom_page_compile(&compile, page); });
}

LoomWindowsSession* loom_windows_load(void const* page, size_t size, double width, double height, double scale)
{
    return Open(width, height, scale, [&](LoomPage** loaded) { return loom_page_load(page, size, LoomString{}, loaded); });
}

void loom_windows_close(LoomWindowsSession* session)
{
    delete session;
}

bool loom_windows_update(LoomWindowsSession* session, double now)
{
    return Guard(
        [&] {
            double asked = Now();
            if (session->engine.Update(now, Utc(), session->update) != LOOM_OK)
            {
                auto why = session->engine.WhyNoUpdate();
                Fail(std::string(why.data, why.size));
                return false;
            }
            session->thought = Now() - asked;
            session->now = now;
            session->at = now;
            if (session->live)
            {
                session->window->Keep(now);
            }
            else
            {
                session->window->Freeze(now);
            }
            LARGE_INTEGER start, end, frequency;
            QueryPerformanceCounter(&start);
            session->renderer->Apply(*session->update);
            if (session->pointers)
            {
                session->pointers->Keeps(*session->update, now);
            }
            Listen(*session);
            QueryPerformanceCounter(&end);
            QueryPerformanceFrequency(&frequency);
            session->applied = double(end.QuadPart - start.QuadPart) / double(frequency.QuadPart);
            bool moving = session->update->frame.moving_until >= now;
            if (settles && !session->live && (moving || session->moving))
            {
                Settle(session->compositor);
            }
            session->moving = moving;
            return true;
        },
        false);
}

bool loom_windows_set(LoomWindowsSession* session, LoomString name, LoomValue const* value)
{
    return Check(session->engine.Port().Set(session->now, name, *value));
}

bool loom_windows_send(LoomWindowsSession* session, LoomString event, LoomValue const* arguments, size_t count)
{
    return Check(session->engine.Port().Send(session->now, event, arguments, count));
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
            return Check(session->engine.Resize(width, height, session->scale));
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

bool loom_windows_software_adapter(void)
{
    winrt::com_ptr<IDXGIFactory1> factory;
    winrt::com_ptr<IDXGIAdapter1> adapter;
    DXGI_ADAPTER_DESC1 description{};
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(factory.put()))) || FAILED(factory->EnumAdapters1(0, adapter.put()))
        || FAILED(adapter->GetDesc1(&description)))
    {
        return true;
    }
    return (description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) || (description.VendorId == 0x1414 && description.DeviceId == 0x8c);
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
            ReferenceMaterials materials;
            for (auto const& given : session->given)
            {
                if (given.kind == LOOM_WINDOWS_MATERIAL_BLURRED)
                {
                    materials[given.name] = { given.color, given.blur };
                }
            }
            Give(DrawReference(sampled.Update(), session->width, session->height, session->scale, Background, FolderImages(),
                     session->texts.get(), session->update, ScrolledIn(*session), materials),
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
    return session->window->BrushCount() + session->renderer->MaterialCount();
}

size_t loom_windows_material_count(LoomWindowsSession* session)
{
    return session->renderer->MaterialCount();
}

bool loom_windows_theme(LoomWindowsSession* session, const LoomNamedColor* colors, size_t count)
{
    return Guard(
        [&] {
            auto const& fixed = FixedEnvironment();
            session->color_names.clear();
            session->colors.assign(fixed.colors, fixed.colors + fixed.color_count);
            auto own = [&](LoomString text) {
                auto const& kept = session->color_names.emplace_back(text.data ? text.data : "", text.size);
                return LoomString{ kept.data(), kept.size() };
            };
            for (size_t i = 0; i < count; ++i)
            {
                auto color = colors[i];
                color.name = own(color.name);
                color.gradient = nullptr;
                color.material = own(color.material);
                session->colors.push_back(color);
            }
            if (count == 0)
            {
                session->colors.clear();
            }
            return Surround(*session);
        },
        false);
}

bool loom_windows_materials(LoomWindowsSession* session, const LoomWindowsMaterial* materials, size_t count)
{
    return Guard(
        [&] {
            MaterialTable table;
            session->given.clear();
            for (size_t i = 0; i < count; ++i)
            {
                auto const& material = materials[i];
                auto& given = session->given.emplace_back(
                    GivenMaterial{ std::string(material.name.data, material.name.size), material.kind, material.color, material.blur });
                table[given.name] = MaterialOf(*session, material);
            }
            session->materials = table;
            session->renderer->Materials(std::move(table));
            Settle(session->compositor);
            return true;
        },
        false);
}

void loom_windows_removable_device(bool value)
{
    removable = value;
}

void loom_windows_shared_device(bool value)
{
    shares_device = value;
}

void loom_windows_given_device(LoomWindowsGiven value)
{
    gives_device = value;
}

void loom_windows_app_has_device(LoomWindowsSession* session, bool has)
{
    session->gives->has = has;
}

uint32_t loom_windows_app_was_asked(LoomWindowsSession* session)
{
    return session->gives->asked;
}

bool loom_windows_app_opens_another_context(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            session->gives->also_answers = session->gives->Answers();
            return Devices::For(session->compositor, session->gives->also_answers) == session->devices;
        },
        false);
}

void loom_windows_app_closes_its_first_context(LoomWindowsSession* session)
{
    session->gives->answers.reset();
}

bool loom_windows_waits_for_a_device(LoomWindowsSession* session)
{
    return session->devices->Waits();
}

bool loom_windows_app_replaces(LoomWindowsSession* session, LoomWindowsReplaces where)
{
    return Guard(
        [&] {
            auto& app = *session->gives;
            bool replaced = true;
            if (where == LOOM_WINDOWS_REPLACES_IN_A_PICTURE)
            {
                app.replaces_in_a_picture = true;
            }
            else if (where == LOOM_WINDOWS_REPLACES_WITH_NO_DIRECT2D)
            {
                app.DropDirect2D();
            }
            else if (where == LOOM_WINDOWS_REPLACES_ON_A_WORKER)
            {
                std::thread([&] { replaced = app.graphics->Replace(); }).join();
            }
            else
            {
                replaced = app.graphics->Replace();
            }
            return replaced;
        },
        false);
}

bool loom_windows_app_draws(LoomWindowsSession* session, bool draws, uint32_t* drawn)
{
    auto& app = *session->gives;
    app.Rest();
    *drawn = app.drawn;
    if (draws)
    {
        app.Draw();
    }
    return app.failed == 0;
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
            session->window->Rescale(scale);
            return Check(session->engine.Resize(session->points_wide, session->points_high, scale)) &&
                loom_windows_update(session, session->now);
        },
        false);
}

bool loom_windows_use_fonts(LoomString folder, LoomString const* files, size_t count)
{
    return Guard(
        [&] {
            std::vector<std::wstring> names;
            std::transform(files, files + count, std::back_inserter(names), Wide);
            if (!loom::Fonts::Use(Wide(folder), names))
            {
                error = "a font file could not be read";
                return false;
            }
            return true;
        },
        false);
}

bool loom_windows_halves_up(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            auto settings = SettingsAt(session->scale);
            settings.halves_up = true;
            return Check(session->engine.Settings(settings)) && loom_windows_update(session, session->now);
        },
        false);
}

bool loom_windows_enlarge(LoomWindowsSession* session, double text_scale)
{
    return Guard(
        [&] {
            if (session->texts->Enlarge(text_scale))
            {
                session->renderer->Repaint();
            }
            return Surround(*session);
        },
        false);
}

bool loom_windows_body(LoomWindowsSession* session, LoomString family, double size)
{
    return Guard(
        [&] {
            session->body.assign(family.data ? family.data : "", family.size);
            session->font = { Text("body"), { { session->body.data(), session->body.size() }, size, 400, 0 }, 0 };
            session->renderer->Titles(EnvironmentOf(*session));
            return Surround(*session);
        },
        false);
}

bool loom_windows_lose_device(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            auto& made = MadeBy(*session);
            if (made.d3d12)
            {
                FinishDrawingBeforeRemoval(made);
            }
            session->removed = made.d3d12;
            made.Remove();
            return session->graphics->Lost();
        },
        false);
}

void loom_windows_hear_no_loss(LoomWindowsSession* session)
{
    session->graphics->d3d.as<ID3D11Device4>()->UnregisterDeviceRemoved(session->graphics->cookie);
    session->graphics->cookie = 0;
}

bool loom_windows_device_is_lost(LoomWindowsSession* session)
{
    return session->graphics->Lost();
}

bool loom_windows_shake(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            session->renderer->Watch(session->points_wide, session->points_high, true);
            session->sparkles = session->renderer->Shake();
            return session->sparkles;
        },
        false);
}

bool loom_windows_sparkles(LoomWindowsSession* session)
{
    return session->sparkles;
}

bool loom_windows_fail_to_recover(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            session->graphics->removable = true;
            bool replaced = session->graphics->Replace();
            session->graphics->removable = false;
            return !replaced;
        },
        false);
}

void loom_windows_devices_fail(LoomWindowsSession* session, bool fail)
{
    session->graphics->removable = fail;
}

void loom_windows_doubt_device(LoomWindowsSession* session)
{
    session->graphics->Lose();
}

bool loom_windows_device_outlives_its_page(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            std::weak_ptr<Graphics> kept = session->graphics;
            session->keyboard.reset();
            session->pointers.reset();
            session->renderer.reset();
            session->window.reset();
            session->materials.clear();
            session->kit.reset();
            session->graphics.reset();
            session->devices.reset();
            Settle(session->compositor);
            auto before = kept.lock();
            session->devices = Devices::For(session->compositor);
            return before && before == session->devices->Shared();
        },
        false);
}

bool loom_windows_refuse_device(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            CompositionGraphicsDevice refuses{ winrt::detach_abi(winrt::make<Refuses>()), winrt::take_ownership_from_abi };
            std::swap(session->graphics->composition, refuses);
            bool replaced = session->graphics->Replace();
            std::swap(session->graphics->composition, refuses);
            return !replaced;
        },
        false);
}

bool loom_windows_replace_device(LoomWindowsSession* session)
{
    return Guard([&] { return session->graphics->Replace(); }, false);
}

bool loom_windows_recover(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            auto& made = MadeBy(*session);
            if (made.Lost() && !made.Replace())
            {
                error = "the device was not replaced";
                return false;
            }
            session->removed = nullptr;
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
            session->keyboard.reset();
            session->pointers.reset();
            session->renderer.reset();
            session->window = std::make_unique<WindowRenderer>(session->compositor, session->scale, session->graphics, ImagesOf(*session));
            session->renderer = std::make_unique<Renderer>(*session->window, session->page, session->materials);
            session->window->Paths(paths);
            session->window->Springs(springs, spring_steps);
            session->renderer->UseTexts(session->texts.get(), text_way);
            session->renderer->Bars(session->bars);
            if (session->controls)
            {
                session->renderer->Controls(*session->controls);
            }
            session->window->Freeze(session->at);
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
    return session->window->SurfaceCount();
}

size_t loom_windows_path_animation_count(LoomWindowsSession* session)
{
    return session->window->PathAnimationCount();
}

size_t loom_windows_created_count(LoomWindowsSession* session)
{
    return session->window->CreatedCount();
}

bool loom_windows_seek(LoomWindowsSession* session, double at)
{
    return Guard(
        [&] {
            session->at = at;
            session->window->Freeze(at);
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

bool loom_windows_controls(LoomWindowsSession* session, bool dark, bool animates)
{
    bool first = !session->controls;
    session->controls = dark ? ControlLook::Dark(0xff2080f0) : ControlLook::Light(0xff2080f0);
    session->controls->animates = animates;
    if (first)
    {
        return loom_windows_reopen(session);
    }
    return Guard(
        [&] {
            session->renderer->Controls(*session->controls);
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

bool loom_windows_point(LoomWindowsSession* session, LoomPointer const* pointer, LoomPointerResult* result, LoomId redirected[2])
{
    return Guard(
        [&] {
            redirected[0] = redirected[1] = 0;
            *result = PointersOf(*session).Take(*pointer, [&](LoomId list, auto const&) { redirected[redirected[0] != 0] = list; });
            Listen(*session);
            return true;
        },
        false);
}

bool loom_windows_wheel(LoomWindowsSession* session, LoomPointer const* pointer)
{
    return Guard(
        [&] {
            PointersOf(*session).Wheel(*pointer);
            Listen(*session);
            return true;
        },
        false);
}

bool loom_windows_key(LoomWindowsSession* session, LoomWindowsKey const* key, LoomKeyResult* result)
{
    return Guard(
        [&] {
            *result = KeyboardOf(*session).Press(PressOf(*key), GetKeyboardLayout(0));
            Listen(*session);
            return true;
        },
        false);
}

LoomString loom_windows_key_name(LoomWindowsKey const* key, uint64_t layout)
{
    static std::string name;
    name = NameOfKey(PressOf(*key), reinterpret_cast<HKL>(uintptr_t(layout)));
    return Text(name);
}

bool loom_windows_enter(LoomWindowsSession* session, LoomFocus from, double now, bool* took)
{
    return Guard(
        [&] {
            *took = KeyboardOf(*session).Enter(from, now);
            Listen(*session);
            return true;
        },
        false);
}

bool loom_windows_keyboard(LoomWindowsSession* session, bool has, double now)
{
    return Guard(
        [&] {
            KeyboardOf(*session).Have(has, now);
            Listen(*session);
            return true;
        },
        false);
}

LoomId loom_windows_focused(LoomWindowsSession* session, uint32_t* part)
{
    *part = session->update ? session->update->frame.focused_part : LOOM_NO_INDEX;
    return session->update ? session->update->frame.focused : 0;
}

double loom_windows_tick(LoomWindowsSession* session, double now)
{
    return Guard(
        [&] {
            auto& pointers = PointersOf(*session);
            pointers.Tick(now);
            return pointers.Next();
        },
        0.0);
}

bool loom_windows_cancel(LoomWindowsSession* session, double now)
{
    return Guard(
        [&] {
            bool pressed = PointersOf(*session).Cancel(now);
            Listen(*session);
            return pressed;
        },
        false);
}

bool loom_windows_kept(LoomWindowsSession* session)
{
    return Guard([&] { return PointersOf(*session).Kept(); }, false);
}

bool loom_windows_ripens(LoomWindowsSession* session, double before)
{
    return Guard([&] { return PointersOf(*session).Ripens(before); }, false);
}

LoomString loom_windows_next_event(LoomWindowsSession* session)
{
    if (session->events.empty())
    {
        return {};
    }
    session->event = std::move(session->events.front());
    session->events.pop_front();
    return Text(session->event);
}

LoomCursor loom_windows_cursor(LoomWindowsSession* session)
{
    return session->update ? session->update->changed.cursor : LOOM_CURSOR_ARROW;
}

LoomString loom_windows_tooltip(LoomWindowsSession* session)
{
    return session->update ? session->update->changed.tooltip : LoomString{};
}

bool loom_windows_give(LoomWindowsSession* session, uint32_t index, LoomRect const* at)
{
    return Guard(
        [&] {
            if (!session->guest)
            {
                session->guest = session->compositor.CreateSpriteVisual();
                session->guest.Brush(session->compositor.CreateColorBrush({ 255, 0, 0, 0 }));
            }
            session->renderer->Give(Items(session->update)[index].id, at ? session->guest : nullptr, at ? *at : LoomRect{});
            Settle(session->compositor);
            return true;
        },
        false);
}

LoomId loom_windows_item_id(LoomWindowsSession* session, uint32_t index)
{
    Items const items(session->update);
    return index < items.Count() ? items[index].id : 0;
}

uint32_t loom_windows_scroll_index(LoomWindowsSession* session, uint32_t nth)
{
    Items const items(session->update);
    for (uint32_t i = 0; i < items.Count(); ++i)
    {
        if (items[i].kind == LOOM_ITEM_SCROLL && nth-- == 0)
        {
            return i;
        }
    }
    return LOOM_NO_INDEX;
}

bool loom_windows_scrolled(LoomWindowsSession* session, uint32_t index, double to)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (!item)
            {
                return false;
            }
            auto id = item->id;
            double start = Now();
            bool taken = Check(session->engine.Port().Scrolled(session->now, id, to, to));
            double told = Now() - start;
            if (!taken || !loom_windows_update(session, session->now))
            {
                return false;
            }
            session->thought += told;
            session->renderer->ScrollerOf(id)->Jump(to);
            return true;
        },
        false);
}

bool loom_windows_scroll_to(LoomWindowsSession* session, uint32_t index, double to)
{
    return Guard(
        [&] {
            if (!loom_windows_scrolled(session, index, to))
            {
                return false;
            }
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

bool loom_windows_scroll_touch(LoomWindowsSession* session, uint32_t index, bool* on, bool* listed)
{
    auto const* item = ScrollAt(session, index);
    auto const* scroller = item ? session->renderer->ScrollerOf(item->id) : nullptr;
    auto source = scroller ? scroller->Source() : nullptr;
    if (!source)
    {
        return false;
    }
    auto mode = scroller->Across() ? source.PositionXSourceMode() : source.PositionYSourceMode();
    *on = mode != winrt::UIInteractions::InteractionSourceMode::Disabled;
    *listed = scroller->Tracker().InteractionSources().Count() == 1;
    return true;
}

bool loom_windows_scroll_hear(LoomWindowsSession* session, bool* heard)
{
    return Guard(
        [&] {
            double now = Now();
            *heard = Hear(session->engine.Port(), *session->renderer, now);
            return !*heard || loom_windows_update(session, now);
        },
        false);
}

bool loom_windows_scroll_halt(LoomWindowsSession* session, uint32_t index, double* at)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (!item)
            {
                return false;
            }
            auto& scroller = *session->renderer->ScrollerOf(item->id);
            *at = scroller.At();
            scroller.Jump(*at);
            return true;
        },
        false);
}

bool loom_windows_scroll_notches(
    LoomWindowsSession* session, uint32_t index, double first, double const* notches, size_t count, double* rest, double* apart)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (!item)
            {
                return false;
            }
            auto& scroller = *session->renderer->ScrollerOf(item->id);
            auto push = [&] { std::for_each_n(notches, count, [&](double notch) { scroller.Notch(notch); }); };
            *rest = scroller.Rest();
            *apart = 0;
            if (first == 0)
            {
                push();
                return true;
            }
            Echo echo(*session);
            echo.Wait();
            double start = scroller.At();
            scroller.Notch(first);
            double begun = echo.Wait();
            Await("the list never moved", [&] { return scroller.Moving() || scroller.At() != start; });
            *rest = scroller.Rest();
            push();
            *apart = echo.Wait() - begun;
            return true;
        },
        false);
}

bool loom_windows_scroll_pace(LoomWindowsSession* session, double rate, double* at)
{
    return Guard(
        [&] {
            *at = Pace(*session, rate);
            return true;
        },
        false);
}

bool loom_windows_scroll_pass(LoomWindowsSession* session, double seconds, double* at)
{
    return Guard(
        [&] {
            double until = Pace(*session, 1) + seconds;
            double now = 0;
            ClockProbe probe(session->compositor, [&](ClockSample const& sample) { now = sample.clock; });
            probe.Follow("0", session->timeline);
            Await("the compositor's clock stands still", [&] { return now >= until; });
            *at = Pace(*session, 0);
            return true;
        },
        false);
}

bool loom_windows_scroll_watch(LoomWindowsSession* session, uint32_t index, double velocity, double notches, uint32_t times, double gap,
    uint32_t until, double value, double busy, bool updates, double rate, LoomWindowsScrolling* scrolling, LoomWindowsSample* samples, size_t* count)
{
    return Guard(
        [&] {
            auto const* item = ScrollAt(session, index);
            if (!item)
            {
                return false;
            }
            auto id = item->id;
            auto scroller = [&]() -> Scroller& { return *session->renderer->ScrollerOf(id); };
            auto content = scroller().Content();
            auto properties = content.Properties();
            std::string axis = item->as.scroll->flags & LOOM_SCROLL_ACROSS ? "X" : "Y";
            *scrolling = {};
            scrolling->room = scrolling->promised = scrolling->spare = scrolling->ahead = INFINITY;
            scrolling->farthest = -INFINITY;
            double told = scroller().At();
            auto tell = [&] {
                told = scroller().At();
                Items const items(session->update);
                scrolling->items = std::max<uint64_t>(scrolling->items, items.Count());
                for (size_t i = 0; i < items.Count(); ++i)
                {
                    auto const& found = items[i];
                    if (found.id == id)
                    {
                        auto const& s = *found.as.scroll;
                        double length = s.flags & LOOM_SCROLL_ACROSS ? found.frame.width : found.frame.height;
                        double from = s.ready_from <= s.min + 0.5 ? -1e7 : s.ready_from;
                        double to = s.ready_to >= s.max + length - 0.5 ? 1e7 : s.ready_to;
                        double left = scroller().Rest() - told;
                        double reach = length + std::min(std::abs(left), length);
                        double ahead = std::min(left < 0 ? INFINITY : to - told - length, left > 0 ? INFINITY : told - from);
                        scrolling->spare = std::min(scrolling->spare, ahead - reach);
                        if (std::abs(left) >= length)
                        {
                            scrolling->ahead = std::min(scrolling->ahead, ahead);
                        }
                        properties.InsertVector4(L"ready", { float(from), float(to), float(length), float(told) });
                        properties.InsertVector2(L"span", { float(s.min), float(s.max) });
                        properties.InsertScalar(L"reach", float(reach));
                    }
                }
            };
            tell();
            std::string shown = "Clamp(-v.Offset." + axis + ",v.span.X,v.span.Y)";
            std::string rows = "Min(" + shown + "-v.ready.X,v.ready.Y-" + shown + "-v.ready.Z)";
            std::string past = "Abs(" + shown + "-v.ready.W)";
            auto const& clock = TimelineOf(*session);
            bool held = updates && until != LOOM_WINDOWS_UNTIL_TIME;
            if (held)
            {
                Pace(*session, 0);
            }
            double least = INFINITY;
            double last = NAN;
            double changed = Now();
            uint64_t drawn = 0;
            double ticked = 0;
            double judged_at = NAN;
            double moved_at = NAN;
            auto count_judged = [&] { scrolling->judged += judged_at == moved_at; };
            std::deque<double> unheard;
            ClockProbe room(session->compositor, [&](ClockSample const& sample) { scrolling->room = std::min(scrolling->room, sample.value); });
            ClockProbe behind(session->compositor, [&](ClockSample const& sample) { scrolling->behind = std::max(scrolling->behind, sample.value); });
            constexpr double Unjudged = 9'999'999;
            ClockProbe promised(session->compositor, [&](ClockSample const& sample) {
                if (sample.value != Unjudged)
                {
                    scrolling->promised = std::min(scrolling->promised, sample.value);
                    judged_at = sample.clock;
                    count_judged();
                }
            });
            size_t capacity = *count;
            size_t taken = 0;
            ClockProbe where(session->compositor, [&](ClockSample const& sample) {
                ++drawn;
                if (taken < capacity)
                {
                    samples[taken++] = { sample.clock, sample.value };
                }
                if (sample.clock - ticked > 0.001 && !std::isnan(last))
                {
                    scrolling->fastest = std::max(scrolling->fastest, std::abs(sample.value - last) / (sample.clock - ticked));
                }
                if (sample.value != last)
                {
                    unheard.push_back(sample.value);
                    ++scrolling->frames;
                    changed = Now();
                }
                if (!std::isnan(last))
                {
                    scrolling->unseen = std::max(scrolling->unseen, sample.clock - ticked);
                    if (sample.value != last)
                    {
                        moved_at = sample.clock;
                        count_judged();
                    }
                }
                last = sample.value;
                ticked = sample.clock;
                scrolling->farthest = std::max(scrolling->farthest, sample.value);
                least = std::min(least, sample.value);
            });
            room.Follow(rows, clock, content);
            behind.Follow(past, clock, content);
            promised.Follow("((" + past + "<=v.reach)?" + rows + ":" + std::to_string(int(Unjudged)) + ")", clock, content);
            where.Follow("-v.Offset." + axis, clock, content);
            Echo echo(*session);
            double start = scroller().At();
            double next = Now();
            uint32_t sent = 0;
            uint64_t frames_before = 0;
            int still = 0;
            auto ends = [&](bool rests) {
                auto const& list = scroller();
                switch (until)
                {
                case LOOM_WINDOWS_UNTIL_MOVING:
                    return list.Moving() && std::abs(list.Rest() - list.At()) >= 1 && list.At() != start;
                case LOOM_WINDOWS_UNTIL_PAST:
                    return value > start ? scrolling->farthest > value : least < value;
                case LOOM_WINDOWS_UNTIL_REST:
                    return rests && sent >= times;
                case LOOM_WINDOWS_UNTIL_REST_AT:
                    return rests && std::abs(list.At() - value) < 0.01;
                default:
                    return false;
                }
            };
            auto due = [&] {
                bool there = until == LOOM_WINDOWS_UNTIL_REST_AT && std::abs(scroller().Rest() - value) < 0.01;
                bool unmoved = until == LOOM_WINDOWS_UNTIL_REST_AT && scrolling->frames == frames_before;
                bool under_way = sent > 0 && still < 2 && (until == LOOM_WINDOWS_UNTIL_MOVING || unmoved);
                return sent < times && Now() >= next && !there && !under_way;
            };
            auto step = [&] {
                Pump();
                bool pushes = due();
                if (pushes)
                {
                    ++sent;
                    frames_before = scrolling->frames;
                    next += gap;
                    if (notches != 0)
                    {
                        scroller().Notch(notches);
                    }
                    else
                    {
                        scroller().Fling(velocity);
                    }
                }
                auto started = Now();
                bool heard = Hear(session->engine.Port(), *session->renderer, started) || std::exchange(updates, false);
                if (heard)
                {
                    if (!loom_windows_update(session, started))
                    {
                        return false;
                    }
                    tell();
                    ++scrolling->updates;
                    scrolling->slowest = std::max(scrolling->slowest, Now() - started);
                }
                auto nearest = std::min_element(
                    unheard.rbegin(), unheard.rend(), [&](double a, double b) { return std::abs(a - told) < std::abs(b - told); });
                scrolling->late = std::max<uint64_t>(scrolling->late, nearest - unheard.rbegin());
                if (nearest != unheard.rend())
                {
                    unheard.erase(unheard.begin(), nearest.base() - 1);
                }
                if (pushes || heard)
                {
                    still = 0;
                    echo.Ask();
                }
                else if (echo.Answers() && !scroller().Moving())
                {
                    ++still;
                    ++drawn;
                    echo.Ask();
                }
                return true;
            };
            bool timed = until == LOOM_WINDOWS_UNTIL_TIME;
            for (double begun = Now(); timed ? Now() - begun < value : !ends(still >= 2);)
            {
                bool stays = still >= 2 && sent >= times;
                if (!timed && (stays || drawn > MostFrames || Now() - changed > Patience))
                {
                    Fail("the list is at " + std::to_string(scroller().At()) + ", on the way to " + std::to_string(scroller().Rest()) +
                        ", and never got where it was awaited");
                    return false;
                }
                auto started = Now();
                if (!step())
                {
                    return false;
                }
                if (std::exchange(held, false))
                {
                    echo.Wait();
                    session->compositor.GlobalPlaybackRate(float(rate));
                }
                if (ends(still >= 2))
                {
                    break;
                }
                Sleep(DWORD(std::max(1.0, busy * 1000)));
                scrolling->longest = std::max(scrolling->longest, Now() - started);
            }
            scrolling->at = scroller().At();
            scrolling->rest = scroller().Rest();
            *count = taken;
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
            WindowRenderer window(session->compositor, session->scale, session->graphics, FolderImages());
            window.Paths(paths);
            window.Springs(springs, spring_steps);
            Renderer fresh(window, scratch, session->materials);
            fresh.UseTexts(session->texts.get(), text_way);
            window.Freeze(session->at);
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
    return Items(session->update).Count();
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
    Items const items(session->update);
    for (size_t i = 0; i < items.Count(); ++i)
    {
        auto const& item = items[i];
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
            if (index >= update.frame.place_count)
            {
                Fail("no item at that index");
                return false;
            }
            std::vector<LoomPlace> places(update.frame.places, update.frame.places + update.frame.place_count);
            auto& item = session->items.emplace_back(*places[index].item);
            places[index].item = &item;
            LoomStyle style{};
            if (item.style)
            {
                style = *item.style;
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
            style.mirrored = restyle->mirrored;
            session->styles.push_back(style);
            item.style = &session->styles.back();
            session->places.swap(places);
            session->change = { index, LOOM_CHANGE_STYLE };
            session->patched = update;
            session->patched.frame.places = session->places.data();
            session->patched.changed.changes = &session->change;
            session->patched.changed.change_count = 1;
            session->patched.changed.removed = nullptr;
            session->patched.changed.removed_count = 0;
            session->update = &session->patched;
            session->renderer->Apply(session->patched);
            return true;
        },
        false);
}

double loom_windows_engine_seconds(LoomWindowsSession* session)
{
    return session->thought;
}

double loom_windows_apply_seconds(LoomWindowsSession* session)
{
    return session->applied;
}

double loom_windows_commit_seconds(LoomWindowsSession* session)
{
    return Guard(
        [&] {
            double start = ThreadSeconds();
            auto committed = session->compositor.RequestCommitAsync();
            while (committed.Status() == winrt::Windows::Foundation::AsyncStatus::Started)
            {
                MsgWaitForMultipleObjectsEx(0, nullptr, 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                Pump();
            }
            return ThreadSeconds() - start;
        },
        0.0);
}

size_t loom_windows_dwm_private_bytes(void)
{
    return OfDwm([](auto const& process) { return size_t(process.PagefileUsage); });
}

bool loom_windows_play(LoomWindowsSession* session, double seconds, LoomWindowsPlay* play)
{
    return Guard(
        [&] {
            session->window->Run(session->at);
            auto dwm = DwmSeconds();
            auto own = OwnSeconds();
            play->frames = Watch(session->root, seconds);
            play->dwm_seconds = DwmSeconds() - dwm;
            play->own_seconds = OwnSeconds() - own;
            session->window->Freeze(session->at);
            return true;
        },
        false);
}

double loom_windows_now(void)
{
    return Now();
}

double loom_windows_utc_at(double now)
{
    return loom::Clock::Utc(now);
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
            session->window->Run(Now());
            double least = Now() + wait;
            Await("the clock did not anchor", [&] {
                session->window->Keep(Now());
                return Now() >= least && session->window->ClockNow().anchored;
            });
            return true;
        },
        false);
}

size_t loom_windows_probe(LoomWindowsSession* session, uint32_t index, LoomString value, double seconds, LoomWindowsSample* samples,
    size_t capacity)
{
    return Guard(
        [&]() -> size_t {
            Items const items(session->update);
            if (index >= items.Count())
            {
                error = "no such item";
                return 0;
            }
            auto visual = session->renderer->VisualOf(items[index].id);
            if (!visual)
            {
                error = "the item has no visual";
                return 0;
            }
            auto& clock = session->window->Time();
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
            Items const items(session->update);
            if (index >= items.Count())
            {
                error = "no such item";
                return false;
            }
            Sampled sampled(*session->update, at);
            auto const& item = Items(sampled.Update())[index];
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
            auto& clock = session->window->Time();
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
                session->window->Keep(Now());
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

void loom_windows_text_family(LoomString family)
{
    text_family = Wide(family);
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
