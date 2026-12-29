#include "Presenter.h"

#include <algorithm>
#include <chrono>
#include <cstring>
#include <optional>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIControls;
    using namespace winrt::UIXamlInput;

    using winrt::UIHosting::ElementCompositionPreview;
    using winrt::UIMedia::VisualTreeHelper;

    namespace
    {
        LoomNamedColor const PlainLight[] = { { { "text", 4 }, 0xff1b1b1bu } };
        LoomNamedColor const PlainDark[] = { { { "text", 4 }, 0xffffffffu } };

        LoomColor AccentOf(LoomEnvironment const& environment, winrt::Windows::UI::ViewManagement::UISettings const& settings)
        {
            for (size_t i = 0; i < environment.color_count; ++i)
            {
                if (std::string_view(environment.colors[i].name.data, environment.colors[i].name.size) == "accent")
                {
                    return environment.colors[i].color;
                }
            }
            using winrt::Windows::UI::ViewManagement::UIColorType;
            auto color = settings.GetColorValue(environment.dark ? UIColorType::AccentLight2 : UIColorType::AccentDark1);
            return LoomColor(color.A) << 24 | LoomColor(color.R) << 16 | LoomColor(color.G) << 8 | color.B;
        }

        double Now()
        {
            LARGE_INTEGER counter, frequency;
            QueryPerformanceCounter(&counter);
            QueryPerformanceFrequency(&frequency);
            return double(counter.QuadPart) / double(frequency.QuadPart);
        }

        struct Busy
        {
            explicit Busy(bool& flag) : flag(flag), before(std::exchange(flag, true))
            {
            }

            ~Busy()
            {
                flag = before;
            }

            Busy(Busy const&) = delete;
            Busy& operator=(Busy const&) = delete;

            bool& flag;
            bool before;
        };

        LoomModifiers Modifiers()
        {
            auto down = [](int key, LoomModifiers modifier) { return GetKeyState(key) < 0 ? modifier : 0; };
            return down(VK_SHIFT, LOOM_SHIFT) | down(VK_CONTROL, LOOM_CONTROL) | down(VK_MENU, LOOM_ALT) | down(VK_LWIN, LOOM_COMMAND) |
                down(VK_RWIN, LOOM_COMMAND);
        }

        bool TabStopsAt(LoomItem const& item)
        {
            return (item.flags & LOOM_TAKES_FOCUS) && !(item.flags & (LOOM_IS_LEAVING | LOOM_IS_DISABLED | LOOM_TAB_PASSES));
        }

        bool Menus(KeyPress const& press)
        {
            return press.key == VK_APPS || (press.key == VK_F10 && press.modifiers == LOOM_SHIFT);
        }
    }

    Presenter::Presenter(Panel const& host, std::shared_ptr<WindowPart> window) :
        m_window{ std::move(window) }, m_host(winrt::get_abi(host)), m_speech(std::make_shared<Speech>(*this))
    {
    }

    Presenter::~Presenter()
    {
        auto attempt = [](auto const& body) {
            try
            {
                body();
            }
            catch (...)
            {
            }
        };
        attempt([this] { Close(); });
        attempt([this] {
            if (m_present)
            {
                Window().Present(false);
            }
        });
        attempt([this] { m_speech->Detach(); });
        attempt([this] {
            if (auto port = std::exchange(m_engine, {}))
            {
                Window().Remove(*this);
                Context().Remove(port.Id());
            }
        });
        attempt([this] {
            if (m_rooted)
            {
                m_rooted.Changed(m_root_changes);
            }
        });
    }

    Panel Presenter::Host() const
    {
        Panel host{ nullptr };
        winrt::copy_from_abi(host, m_host);
        return host;
    }

    void Presenter::Begin()
    {
        auto host = Host();
        host.Background(winrt::UIMedia::SolidColorBrush(winrt::Windows::UI::Color{}));
        host.FlowDirection(FlowDirection::LeftToRight);
        host.TabFocusNavigation(KeyboardNavigationMode::Once);

        m_page = Border();
        m_page.IsHitTestVisible(false);
        host.Children().Append(m_page);
        m_keys = m_speech->MakeKeys();
        m_keys.IsHitTestVisible(false);
        m_keys.IsTabStop(false);
        m_keys.UseSystemFocusVisuals(false);
        host.Children().Append(m_keys);

        m_scroll = ElementCompositionPreview::GetElementVisual(m_page).Compositor().CreatePropertySet();
        m_scroll.InsertVector3(L"Translation", {});
        m_scroll.InsertScalar(L"start", 0);

        host.Loaded([this](auto const&, auto const&) { Entered(); });
        host.Unloaded([this](auto const&, auto const&) { Left(); });

        auto pointed = winrt::box_value(PointerEventHandler([this](auto const&, PointerRoutedEventArgs const& args) { Pointed(args); }));
        host.AddHandler(UIElement::PointerPressedEvent(), pointed, true);
        host.AddHandler(UIElement::PointerMovedEvent(), pointed, true);
        host.AddHandler(UIElement::PointerReleasedEvent(), pointed, true);
        auto away = [this](LoomPointerAction action) {
            return winrt::box_value(PointerEventHandler([this, action](auto const&, PointerRoutedEventArgs const& args) { Away(args, action); }));
        };
        host.AddHandler(UIElement::PointerExitedEvent(), away(LOOM_POINTER_LEAVE), true);
        host.AddHandler(UIElement::PointerCanceledEvent(), away(LOOM_POINTER_CANCEL), true);
        host.AddHandler(UIElement::PointerCaptureLostEvent(), away(LOOM_POINTER_CANCEL), true);

        host.ContextRequested([this](auto const&, ContextRequestedEventArgs const& args) {
            winrt::Windows::Foundation::Point at{};
            bool points = args.TryGetPosition(Host(), at);
            if (points ? m_pointers && m_pointers->Kept() : m_speech->Menu(args.OriginalSource()))
            {
                args.Handled(true);
            }
        });

        host.KeyDown([this](auto const&, KeyRoutedEventArgs const& args) { Pressed(args, true); });
        host.KeyUp([this](auto const&, KeyRoutedEventArgs const& args) { Pressed(args, false); });
        host.PreviewKeyDown([this](auto const&, KeyRoutedEventArgs const& args) { Typing(args, true); });
        host.PreviewKeyUp([this](auto const&, KeyRoutedEventArgs const& args) { Typing(args, false); });
        host.GettingFocus([this](auto const&, GettingFocusEventArgs const& args) { Arriving(args); });
        m_got = m_keys.GotFocus(winrt::auto_revoke, [this](auto const&, auto const&) { Hold(true); });
        m_lost = m_keys.LostFocus(winrt::auto_revoke, [this](auto const&, auto const&) { Hold(false); });
        m_shown = m_keys.BringIntoViewRequested(
            winrt::auto_revoke, [](auto const&, BringIntoViewRequestedEventArgs const& args) { args.Handled(true); });
    }

    void Presenter::Do(std::function<void(Presenter&)> call)
    {
        auto port = m_engine.Id();
        if (!Context().Refuses(port))
        {
            call(*this);
            return;
        }
        Context().Later(port, [&context = Context(), port, call = std::move(call)] {
            if (auto* page = context.PageOf(port))
            {
                call(*page);
            }
        });
    }

    bool Presenter::MeasureField(LoomFieldItem const& field, double max_width, LoomTextSize& size)
    {
        Guests();
        LoomPoint wished{};
        bool wishes = m_fields->Measure(field, max_width, wished);
        size = { wished.x, wished.y };
        return wishes;
    }

    LoomStatus Presenter::Open(LoomPage const* page, uint64_t tag, LoomPresenterApp const& owner)
    {
        Close();
        auto compositor = ElementCompositionPreview::GetElementVisual(m_page).Compositor();
        if (auto status = Window().Begin(compositor, ScaleNow()); status != LOOM_OK)
        {
            return status;
        }
        m_owner = owner;
        Context().Opening();
        if (!Context().Refuses())
        {
            auto status = Window().Surround();
            if (status == LOOM_OK && !Window().Themed() && Window().IsOnlyFor(nullptr))
            {
                status = Window().Surround(SurroundingsNow().environment);
            }
            if (status != LOOM_OK)
            {
                m_owner = {};
                Window().End();
                return status;
            }
        }
        LoomPort port = 0;
        if (auto status = loom_port_create(Context().Handle(), Window().Id(), page, tag, &port); status != LOOM_OK)
        {
            m_owner = {};
            Window().End();
            return status;
        }
        m_engine = { Context().Handle(), port };
        Context().Add(*this, port);
        Window().Add(*this);
        if (m_largest.x > 0 || m_largest.y > 0)
        {
            Do([](Presenter& page) { page.Limits(); });
        }
        ++m_opened;
        m_failed = false;
        m_told.clear();
        m_shows = true;
        m_rethemed = true;
        m_differs = false;
        m_speech->Open(Window().Speaks());

        m_root = compositor.CreateContainerVisual();
        m_root.RelativeSizeAdjustment({ 1, 1 });
        ElementCompositionPreview::SetElementChildVisual(m_page, m_root);
        m_width = m_height = 0;
        m_materials_due = false;
        if (m_loaded)
        {
            WatchEffects();
        }
        m_renderer = std::make_unique<Renderer>(Window().Renderer(), m_root, MaterialsNow());
        m_renderer->UseTexts(&Context().Words(), TextWay::Coverage);
        m_renderer->Listen([this] { Plan(); });
        m_renderer->Recovers([this] { Watch(); });
        m_pointers = std::make_unique<Pointers>(m_engine, *m_renderer);
        m_pointers->Choosing([this](LoomId item) { m_opens = item; });
        m_keyboard = std::make_unique<Keyboard>(m_engine, *m_renderer);
        m_drawn = m_takes = m_focused = m_touched = m_arrived = m_stays = false;
        if (auto status = Surround(); status != LOOM_OK)
        {
            Close();
            return status;
        }
        Show();
        m_keys.IsTabStop(true);
        m_keyboard->Shows(m_rings);
        m_keyboard->Have(IsHeld(), Now());
        Host().InvalidateMeasure();
        m_speech->Opened();
        return LOOM_OK;
    }

    void Presenter::Close()
    {
        if (!m_engine)
        {
            return;
        }
        ++m_opened;
        Lower();
        m_speech->Close();
        HideTip();
        Cursor(LOOM_CURSOR_ARROW);
        if (m_dust)
        {
            m_dust.Stop();
        }
        if (m_choices)
        {
            m_choices->Close();
        }
        m_contents.reset();
        m_fields.reset();
        m_overlay.reset();
        m_guests.clear();
        m_editing = 0;
        if (m_over)
        {
            uint32_t index = 0;
            if (Host().Children().IndexOf(m_over, index))
            {
                Host().Children().RemoveAt(index);
            }
            m_over = nullptr;
        }
        Track(nullptr);
        m_restore = NAN;
        m_rings = m_keyboard->Showing();
        m_keyboard.reset();
        m_pointers.reset();
        m_renderer.reset();
        m_update = nullptr;
        m_port = {};
        Window().Remove(*this);
        Context().Remove(std::exchange(m_engine, {}).Id());
        Window().End();
        ElementCompositionPreview::SetElementChildVisual(m_page, nullptr);
        m_root = nullptr;
        m_tip_item = 0;
        m_tip_text.clear();
        m_natural = {};
        m_fit = {};
        m_keys.IsTabStop(false);
        m_owner = {};
        Release();
    }

    winrt::UIPeers::AutomationPeer Presenter::Peer()
    {
        return m_speech->MakePage(Host());
    }

    size_t Presenter::Spoken(LoomSpoken const*& spoken, LoomId& focused, uint32_t& focused_part) const
    {
        return m_speech->Spoken(spoken, focused, focused_part);
    }

    LoomStatus Presenter::Environment(LoomEnvironment const& environment)
    {
        m_surroundings.Set(environment);
        m_themed = m_rethemed = true;
        return m_engine ? Surround() : LoomStatus(LOOM_OK);
    }

    LoomStatus Presenter::Materials(LoomPresenterMaterial const* materials, size_t count)
    {
        if (!count && m_materials.empty())
        {
            return LOOM_OK;
        }
        auto owned = LooksOf(materials, count);
        if (!owned)
        {
            return LOOM_BAD_CALL;
        }
        m_materials = std::move(*owned);
        if (m_loaded)
        {
            WatchEffects();
        }
        DrawMaterials();
        return LOOM_OK;
    }

    bool Presenter::HasMaterials() const
    {
        return !m_materials.empty() || !Window().Materials().empty();
    }

    MaterialTable Presenter::MaterialsNow()
    {
        MaterialTable table;
        if (!HasMaterials())
        {
            return table;
        }
        m_effects = m_policy.On();
        if (!m_effects)
        {
            return table;
        }
        auto const& kit = Window().Device().Materials();
        for (auto const* materials : { &Window().Materials(), &std::as_const(m_materials) })
        {
            for (auto const& one : *materials)
            {
                table.insert_or_assign(one.name, MaterialOf(kit, one.look));
            }
        }
        return table;
    }

    void Presenter::DrawMaterials()
    {
        if (m_engine)
        {
            m_materials_due = true;
            Wake();
        }
    }

    void Presenter::WatchEffects()
    {
        if (!HasMaterials())
        {
            m_policy.Stop();
            return;
        }
        m_policy.Watch([this, host = winrt::make_weak(Host())] {
            if (host.get())
            {
                EffectsChanged();
            }
        });
    }

    void Presenter::EffectsChanged()
    {
        if (HasMaterials() && m_policy.On() != m_effects)
        {
            DrawMaterials();
        }
    }

    Surroundings Presenter::SurroundingsNow() const
    {
        auto host = Host();
        bool follows = !m_themed && Window().Themed();
        auto now = follows ? Window().Around() : m_surroundings.now;
        auto& environment = now.environment;
        if (!now.Has(LOOM_ENVIRONMENT_DARK))
        {
            environment.dark = host.ActualTheme() == ElementTheme::Dark;
        }
        if (!m_themed && !follows)
        {
            environment.colors = environment.dark ? PlainDark : PlainLight;
            environment.color_count = 1;
        }
        auto around = VisualTreeHelper::GetParent(host).try_as<FrameworkElement>();
        bool turned = around && around.FlowDirection() == FlowDirection::RightToLeft;
        environment.right_to_left = turned || (now.Has(LOOM_ENVIRONMENT_RIGHT_TO_LEFT) && environment.right_to_left);
        environment.reduced_motion = !Context().Settings().AnimationsEnabled() || (now.Has(LOOM_ENVIRONMENT_REDUCED_MOTION) && environment.reduced_motion);
        environment.text_scale = Context().Words().TextScale();
        environment.parts |= LOOM_ENVIRONMENT_DARK | LOOM_ENVIRONMENT_RIGHT_TO_LEFT | LOOM_ENVIRONMENT_REDUCED_MOTION | LOOM_ENVIRONMENT_TEXT_SCALE;
        return now;
    }

    void Presenter::Dress(Surroundings const& around)
    {
        std::optional<WholeSurroundings> whole;
        if (auto const* window = Window().Themed(); window && m_themed)
        {
            whole.emplace(around.environment, &window->environment);
        }
        auto const& environment = whole ? whole->environment : around.environment;
        auto const& settings = Context().Settings();
        bool animates = settings.AnimationsEnabled();
        m_dark = environment.dark;
        m_accent = AccentOf(environment, settings);
        auto bars = m_dark ? BarLook::Dark() : BarLook{};
        auto hiding = settings.try_as<winrt::Windows::UI::ViewManagement::IUISettings5>();
        bars.always = hiding && !hiding.AutoHideScrollBars();
        bars.animates = animates;
        m_renderer->Bars(bars);
        m_keyboard->Look(m_dark ? RingLook::Dark() : RingLook{});
        if (m_fields)
        {
            m_fields->Theme(m_dark, m_accent);
        }
        auto controls = m_dark ? ControlLook::Dark(m_accent) : ControlLook::Light(m_accent);
        controls.animates = animates;
        m_renderer->Controls(controls);
        LoomColor text = (m_dark ? PlainDark : PlainLight)[0].color;
        for (size_t i = 0; i < environment.color_count; ++i)
        {
            if (std::string_view(environment.colors[i].name.data, environment.colors[i].name.size) == "text")
            {
                text = environment.colors[i].color;
            }
        }
        m_renderer->GlyphColor(text);
        m_renderer->Titles(environment);
    }

    LoomStatus Presenter::Surround()
    {
        if (Context().Refuses(m_engine.Id()))
        {
            Do([](Presenter& page) { page.Surround(); });
            return LOOM_OK;
        }
        auto status = Context().Refuses() ? LoomStatus(LOOM_OK) : Window().Surround();
        auto around = SurroundingsNow();
        Dress(around);
        auto const& now = around.environment;
        if (m_rethemed || now.dark != m_given.dark || now.right_to_left != m_given.right_to_left || now.reduced_motion != m_given.reduced_motion ||
            now.text_scale != m_given.text_scale)
        {
            m_rethemed = false;
            m_given = now;
            if (!m_differs && !Window().Themed() && Window().IsOnlyFor(this) && !Context().Refuses())
            {
                status = Window().Surround(now);
            }
            else if (m_differs || !Window().Has(now))
            {
                status = m_engine.Environment(now);
                m_differs |= status == LOOM_OK;
            }
            m_rethemed |= status != LOOM_OK;
        }
        Wake();
        return status;
    }

    void Presenter::Retheme()
    {
        m_rethemed |= !m_themed || !m_differs;
        if (m_loaded)
        {
            WatchEffects();
        }
        DrawMaterials();
        Surround();
    }

    void Presenter::Enlarged()
    {
        m_renderer->Repaint();
        if (m_fields)
        {
            m_fields->Enlarge();
        }
        Surround();
    }

    void Presenter::Renewed()
    {
        if (m_fields)
        {
            m_fields->Renew();
        }
        Host().InvalidateMeasure();
    }

    bool Presenter::IsGone() const
    {
        return m_loaded && !IsInWindow(Host());
    }

    bool Presenter::Enters() const
    {
        return !m_loaded && IsInWindow(Host());
    }

    std::optional<LoomRect> Presenter::Place()
    {
        auto host = Host();
        if (IsInWindow(host))
        {
            m_place = IsScrolled(host) ? std::nullopt : std::optional(PlaceOf(host));
        }
        return m_place;
    }

    void Presenter::TrackPlace()
    {
        auto host = Host();
        if (m_moves)
        {
            host.EffectiveViewportChanged(std::exchange(m_moves, {}));
        }
        if (m_loaded && Place())
        {
            m_moves = host.EffectiveViewportChanged([this](auto const&, auto const&) {
                if (m_loaded && IsInWindow(Host()))
                {
                    m_place = PlaceOf(Host());
                }
                if (m_engine && (m_fits_across || m_fits_down) && RoomNow() != m_fit.room)
                {
                    Host().InvalidateMeasure();
                }
            });
        }
    }

    void Presenter::Flies(FrameworkElement const& over)
    {
        if (m_port.frame.flying_until >= Clock::NextFrame())
        {
            m_raised.Above(Host(), over);
            m_raised_until = m_port.frame.flying_until;
        }
    }

    void Presenter::Lower()
    {
        if (std::exchange(m_raised_until, -INFINITY) != -INFINITY)
        {
            m_raised.Lower();
        }
    }

    void Presenter::Show()
    {
        if (m_shows == m_loaded)
        {
            return;
        }
        if (Context().Refuses(m_engine.Id()))
        {
            Do([](Presenter& page) { page.Show(); });
        }
        else if (m_engine.Show(m_loaded) == LOOM_OK)
        {
            m_shows = m_loaded;
        }
    }

    double Presenter::ScaleNow() const
    {
        auto root = Host().XamlRoot();
        return root && root.RasterizationScale() > 0 ? root.RasterizationScale() : Window().Scale();
    }

    winrt::Windows::Foundation::Size Presenter::RoomNow() const
    {
        auto root = Host().XamlRoot();
        return root ? root.Size() : m_fit.room;
    }

    LoomStatus Presenter::Limit(LoomPoint largest)
    {
        if (!(largest.x >= 0 && largest.y >= 0 && std::isfinite(largest.x) && std::isfinite(largest.y)))
        {
            return LOOM_BAD_CALL;
        }
        m_largest = largest;
        if (m_engine)
        {
            Do([](Presenter& page) { page.Limits(); });
        }
        return LOOM_OK;
    }

    void Presenter::Limits()
    {
        m_engine.Largest(m_largest);
        m_fit.width = m_fit.height = NAN;
        Host().InvalidateMeasure();
    }

    void Presenter::Entered()
    {
        m_loaded = true;
        TrackPlace();
        Rooted();
        WatchEffects();
        if (m_engine)
        {
            Show();
            Surround();
            EffectsChanged();
            Host().InvalidateMeasure();
        }
    }

    void Presenter::Left()
    {
        if (Host().IsLoaded())
        {
            return;
        }
        m_loaded = false;
        TrackPlace();
        Lower();
        Watch();
        m_policy.Stop();
        HideTip();
        Rooted();
        if (m_engine)
        {
            Do([](Presenter& page) {
                if ((!page.m_pointers->Cancel(Now()) || page.Events()) && !IsInWindow(page.Host()))
                {
                    page.Show();
                }
            });
        }
        Window().Rest();
        Release();
    }

    void Presenter::Release()
    {
        auto host = Host();
        if (std::exchange(m_held, 0) && host.XamlRoot())
        {
            host.ReleasePointerCaptures();
        }
    }

    void Presenter::Rooted()
    {
        if (m_rooted)
        {
            m_rooted.Changed(m_root_changes);
        }
        m_rooted = m_loaded ? Host().XamlRoot() : nullptr;
        if (m_present != m_loaded)
        {
            m_present = m_loaded;
            Window().Present(m_present);
        }
        if (m_loaded)
        {
            Window().Follow(m_rooted);
        }
        if (m_rooted)
        {
            m_root_changes = m_rooted.Changed([this](auto const&, auto const&) {
                if (m_engine && ScaleNow() != Window().Scale())
                {
                    Host().InvalidateMeasure();
                }
            });
        }
    }

    void Presenter::Resize(double width, double height)
    {
        if (Context().Refuses(m_engine.Id()))
        {
            Do([](Presenter& page) { page.Host().InvalidateMeasure(); });
            return;
        }
        bool scales = Window().Rescale(ScaleNow());
        if (width == m_width && height == m_height && !scales)
        {
            return;
        }
        m_width = width;
        m_height = height;
        m_engine.Resize(width, height);
        HideTip();
        Wake();
    }

    winrt::Windows::Foundation::Size Presenter::Measure(winrt::Windows::Foundation::Size available)
    {
        for (auto const& child : Host().Children())
        {
            child.Measure({ 0, 0 });
        }
        m_fits_across = std::isinf(available.Width);
        m_fits_down = std::isinf(available.Height);
        if (m_engine && (m_fits_across || m_fits_down))
        {
            auto size = Fit(available.Width, available.Height);
            return { m_fits_across ? float(size.x) : available.Width, m_fits_down ? float(size.y) : available.Height };
        }
        return { m_fits_across ? 0 : available.Width, m_fits_down ? 0 : available.Height };
    }

    LoomPoint Presenter::Fit(double width, double height)
    {
        auto room = RoomNow();
        Window().Rescale(ScaleNow());
        if (Host().XamlRoot())
        {
            Window().Limit({ room.Width, room.Height });
        }
        bool fits = m_fit.width == width && m_fit.height == height && m_fit.room == room;
        if (!fits || Window().IsDirty() || !m_shows)
        {
            Follow();
        }
        if (fits && !Window().IsDirty())
        {
            return m_fit.size;
        }
        Resize(width, height);
        if (m_failed || Context().Refuses(m_engine.Id()))
        {
            return m_fit.size;
        }
        double now = Clock::NextFrame();
        LoomPoint size{};
        if (m_engine.Measure(now, Clock::Utc(now), size) == LOOM_OK)
        {
            m_fit = { width, height, room, size };
        }
        Dirty();
        return m_fit.size;
    }

    void Presenter::Follow()
    {
        if (m_laid)
        {
            return;
        }
        m_laid = Host().LayoutUpdated([this](auto const&, auto const&) {
            auto host = Host();
            host.LayoutUpdated(std::exchange(m_laid, {}));
            if (m_engine && IsInWindow(host))
            {
                Reveal();
                Window().Laid();
            }
        });
    }

    void Presenter::Reveal()
    {
        if (!m_shows && IsInWindow(Host()) && !Context().Refuses(m_engine.Id()))
        {
            m_shows = m_engine.Show(true) == LOOM_OK;
        }
    }

    winrt::Windows::Foundation::Size Presenter::Arrange(winrt::Windows::Foundation::Size size)
    {
        winrt::Windows::Foundation::Rect all{ 0, 0, size.Width, size.Height };
        m_page.Arrange(all);
        if (m_over)
        {
            m_over.Arrange(all);
        }
        m_keys.Arrange(all);
        if (m_engine)
        {
            Resize(m_fits_across ? INFINITY : size.Width, m_fits_down ? INFINITY : size.Height);
            if ((m_fits_across || m_fits_down) && Window().IsDirty())
            {
                Follow();
            }
            Plan();
        }
        return size;
    }

    void Presenter::Dirty()
    {
        m_due = true;
        Window().Dirty();
    }

    void Presenter::Wake()
    {
        m_due = true;
        Window().Wake();
    }

    void Presenter::Refresh()
    {
        if (m_engine)
        {
            Wake();
        }
    }

    void Presenter::Plan()
    {
        if (m_engine)
        {
            m_due = true;
            Window().Plan();
        }
    }

    bool Presenter::Update()
    {
        return Window().Update() && m_update;
    }

    bool Presenter::Before(double now)
    {
        m_pointers->Tick(now);
        ShowTip(now);
        bool moved = Hear(now);
        if (moved)
        {
            Watch();
        }
        if (m_overlay)
        {
            m_overlay->Settle();
        }
        return moved;
    }

    bool Presenter::After()
    {
        if (Now() > m_raised_until)
        {
            Lower();
        }
        return Arrive();
    }

    double Presenter::Due() const
    {
        return std::min({ m_pointers->Next(), m_tip_due, m_raised_until > 0 ? m_raised_until : INFINITY });
    }

    bool Presenter::Hear(double now)
    {
        LoomId list = 0;
        double at = 0;
        double rest = 0;
        bool moved = false;
        while (m_renderer->NextScrolled(list, at, rest))
        {
            Ran(m_engine.Scrolled(now, list, at, rest));
            moved = m_due = true;
        }
        return moved;
    }

    winrt::UIComposition::CompositionPropertySet const& Presenter::Scroll() const
    {
        return m_scroll;
    }

    double Presenter::Scrolled() const
    {
        if (!std::isnan(m_restore))
        {
            return m_restore;
        }
        auto* scroller = m_list ? m_renderer->ScrollerOf(m_list) : nullptr;
        return scroller ? std::max(0.0, scroller->At() - m_list_start) : 0;
    }

    void Presenter::ScrollTo(double position)
    {
        if (m_engine)
        {
            m_restore = std::max(0.0, position);
            Wake();
        }
    }

    void Presenter::Ring(bool shows)
    {
        if (m_keyboard)
        {
            m_keyboard->Shows(shows);
        }
    }

    bool Presenter::Restore()
    {
        auto* scroller = !std::isnan(m_restore) && m_list ? m_renderer->ScrollerOf(m_list) : nullptr;
        if (!scroller)
        {
            return false;
        }
        scroller->Jump(m_list_start + std::exchange(m_restore, NAN));
        return true;
    }

    void Presenter::Track(LoomItem const* list)
    {
        auto* scroller = list ? m_renderer->ScrollerOf(list->id) : nullptr;
        winrt::UIComposition::ContainerVisual content{ nullptr };
        if (scroller)
        {
            content = scroller->Content();
        }
        double start = scroller ? list->as.scroll->min : 0;
        m_list = scroller ? list->id : 0;
        if (start != m_list_start)
        {
            m_list_start = start;
            m_scroll.InsertScalar(L"start", float(start));
        }
        if (content == m_tracked)
        {
            return;
        }
        m_tracked = content;
        m_scroll.StopAnimation(L"Translation");
        if (!content)
        {
            m_scroll.InsertVector3(L"Translation", {});
            return;
        }
        auto follow = m_scroll.Compositor().CreateExpressionAnimation(L"Vector3(0,c.Offset.Y+p.start,0)");
        follow.SetReferenceParameter(L"c", content);
        follow.SetReferenceParameter(L"p", m_scroll);
        m_scroll.StartAnimation(L"Translation", follow);
    }

    void Presenter::Starts()
    {
        if (std::exchange(m_materials_due, false))
        {
            m_renderer->Materials(MaterialsNow());
        }
        m_speech->Forget();
        m_update = nullptr;
        m_port.frame = {};
        m_port.Settle();
    }

    void Presenter::Takes(LoomPortFrame const* frame, double next)
    {
        m_port.frame = frame ? *frame : LoomPortFrame{};
        m_port.next = next;
    }

    void Presenter::Takes(LoomPortUpdate const& changed)
    {
        m_port.changed = changed;
        m_due = true;
    }

    void Presenter::Applies()
    {
        auto const* update = &m_port;
        if (m_failed || update->frame.port == 0)
        {
            return;
        }
        if (update->frame.state != LOOM_PORT_READY)
        {
            Fails(update->frame.state == LOOM_PORT_WAITS ? LOOM_NOT_READY : LOOM_FAILED, update->frame.why);
            return;
        }
        if (!std::exchange(m_due, false))
        {
            m_update = update;
            m_speech->Keep(*update);
            return;
        }
        m_told.clear();
        m_drawn = true;
        m_stays = std::exchange(m_arrived, false);
        m_update = update;
        m_focused = update->frame.focused != 0;
        m_renderer->Apply(*update);
        bool kept = m_pointers->Kept();
        m_pointers->Keeps(*update, Now());
        bool keeps = !kept && m_pointers->Kept();
        Reach(*update);
        bool changed = update->changed.change_count || update->changed.removed_count;
        bool holds = !m_guests.empty() || (m_fields && m_fields->Any()) || (m_contents && m_contents->Any());
        if (changed ? holds : m_fields && m_fields->Stale())
        {
            Guests();
            m_overlay->Begin();
            if (m_contents)
            {
                m_contents->Apply(*update, m_guests);
            }
            m_fields->Apply(*update, m_guests, m_contents.get());
            m_overlay->End();
        }
        Watch();
        Cursor(update->changed.cursor);
        Tip(*update);
        m_speech->Heard(*update);
        bool fits = m_width == m_fit.width && m_height == m_fit.height;
        auto known = fits ? m_fit.size : m_natural;
        m_natural = { update->frame.width, update->frame.height };
        if (fits)
        {
            m_fit.size = m_natural;
        }
        else
        {
            m_fit.width = m_fit.height = NAN;
        }
        if ((m_fits_across && m_natural.x != known.x) || (m_fits_down && m_natural.y != known.y))
        {
            Host().InvalidateMeasure();
        }
        if (keeps)
        {
            Host().CancelDirectManipulations();
        }
    }

    void Presenter::Fails(LoomStatus status, LoomString why)
    {
        m_failed = status != LOOM_NOT_READY;
        if (m_failed && !m_drawn && !IsHeld() && !IsUnderPopup())
        {
            m_keys.IsTabStop(false);
        }
        if (m_failed || Runs())
        {
            Tell(status, why);
        }
    }

    void Presenter::Tell(LoomStatus status, LoomString why)
    {
        std::string text(why.data, why.size);
        if (!m_owner.update_failed || text == m_told)
        {
            return;
        }
        m_told = text;
        winrt::UIDispatching::DispatcherQueue::GetForCurrentThread().TryEnqueue(
            [this, host = winrt::make_weak(Host()), opened = m_opened, status, text = std::move(text)] {
                auto kept = host.get();
                if (kept && opened == m_opened && text == m_told)
                {
                    m_owner.update_failed(m_owner.context, status, { text.data(), text.size() });
                }
            });
    }

    void Presenter::Ran(LoomStatus status)
    {
        if (status == LOOM_FAILED && !m_failed)
        {
            Dirty();
        }
    }

    void Presenter::Reach(PortUpdate const& update)
    {
        if (!update.changed.change_count && !update.changed.removed_count)
        {
            return;
        }
        bool takes = false;
        LoomItem const* list = nullptr;
        m_guests.clear();
        Items const items(update);
        for (uint32_t i = 0; i < items.Count(); ++i)
        {
            auto const& item = items[i];
            takes |= TabStopsAt(item);
            if (item.kind == LOOM_ITEM_FIELD || (item.kind == LOOM_ITEM_CONTENT && m_owner.make))
            {
                m_guests.push_back(i);
            }
            if (!list && item.kind == LOOM_ITEM_SCROLL && !(item.flags & LOOM_IS_LEAVING) && !(item.as.scroll->flags & LOOM_SCROLL_ACROSS))
            {
                list = &item;
            }
        }
        Track(list);
        m_takes = takes;
        if (takes != m_keys.IsTabStop() && (takes || (!IsHeld() && !IsUnderPopup())))
        {
            m_keys.IsTabStop(takes);
        }
    }

    bool Presenter::Events()
    {
        auto opened = m_opened;
        if (!Context().Events() || m_busy)
        {
            Plan();
            return true;
        }
        if (opened != m_opened)
        {
            Plan();
            return false;
        }
        Ran(m_pointers->Status());
        Ran(m_keyboard->Status());
        return true;
    }

    void Presenter::Take(LoomEvent const& event)
    {
        Busy busy(m_busy);
        if (event.kind == LOOM_EVENT_SCROLL)
        {
            auto* scroller = m_renderer->ScrollerOf(event.item);
            if (scroller && Stays(event.item))
            {
                Dirty();
                Ran(m_engine.Scrolled(Now(), event.item, scroller->At(), scroller->Rest()));
            }
            else if (scroller)
            {
                scroller->Go(event.to, event.duration, event.curve);
            }
            return;
        }
        if (event.kind == LOOM_EVENT_GLIDE)
        {
            if (auto* scroller = m_renderer->ScrollerOf(event.item))
            {
                scroller->Glide(event.to, event.until);
            }
            return;
        }
        if (event.kind == LOOM_EVENT_CHOOSE)
        {
            Choose(event.item);
            return;
        }
        if (event.kind == LOOM_EVENT_FOCUS)
        {
            Focus(event.item);
        }
        if ((event.kind != LOOM_EVENT_FOCUS || event.item == 0) && m_owner.event)
        {
            m_owner.event(m_owner.context, &event);
        }
    }

    LoomPointer Presenter::PointerOf(winrt::UIInput::PointerPoint const& point) const
    {
        LoomPointer pointer{};
        auto kind = point.PointerDeviceType();
        pointer.kind = kind == winrt::UIPointerKind::Touch ? LOOM_POINTER_TOUCH
            : kind == winrt::UIPointerKind::Pen            ? LOOM_POINTER_PEN
                                                           : LOOM_POINTER_MOUSE;
        pointer.id = point.PointerId();
        pointer.modifiers = Modifiers();
        pointer.position = { point.Position().X, point.Position().Y };
        double now = Now();
        double then = double(point.Timestamp()) / 1e6;
        pointer.time = then <= now && now - then < 1 ? then : now;
        return pointer;
    }

    void Presenter::Pointed(PointerRoutedEventArgs const& args)
    {
        if (!m_engine)
        {
            return;
        }
        using Kind = winrt::UIInput::PointerUpdateKind;
        auto host = Host();
        auto point = args.GetCurrentPoint(host);
        auto pointer = PointerOf(point);
        auto kind = point.Properties().PointerUpdateKind();
        bool right = kind == Kind::RightButtonPressed || kind == Kind::RightButtonReleased;
        bool middle = kind == Kind::MiddleButtonPressed || kind == Kind::MiddleButtonReleased;
        bool down = kind == Kind::LeftButtonPressed || kind == Kind::RightButtonPressed || kind == Kind::MiddleButtonPressed;
        bool up = kind == Kind::LeftButtonReleased || kind == Kind::RightButtonReleased || kind == Kind::MiddleButtonReleased;
        pointer.button = right ? LOOM_BUTTON_RIGHT : middle ? LOOM_BUTTON_MIDDLE : LOOM_BUTTON_LEFT;
        Act(pointer, down, up);
        bool ours = !args.Handled();
        if (ours && pointer.action == LOOM_POINTER_DOWN)
        {
            host.CapturePointer(args.Pointer());
        }
        auto flags = Point(pointer, ours, [&](LoomId, winrt::UIInteractions::VisualInteractionSource const& source) { source.TryRedirectForManipulation(point); });
        if (ours && pointer.kind != LOOM_POINTER_TOUCH && pointer.action == LOOM_POINTER_UP && !point.IsInContact())
        {
            host.ReleasePointerCapture(args.Pointer());
        }
        if (ours && (flags & LOOM_POINTER_USED))
        {
            args.Handled(true);
        }
    }

    void Presenter::Act(LoomPointer& pointer, bool down, bool up)
    {
        if (pointer.kind == LOOM_POINTER_TOUCH)
        {
            pointer.action = down ? LOOM_POINTER_DOWN : up ? LOOM_POINTER_UP : LOOM_POINTER_MOVE;
        }
        else if (down || up)
        {
            auto held = std::exchange(m_held, down ? m_held | 1u << pointer.button : m_held & ~(1u << pointer.button));
            pointer.action = held == m_held ? LOOM_POINTER_MOVE : down ? LOOM_POINTER_DOWN : LOOM_POINTER_UP;
        }
        if (pointer.action != LOOM_POINTER_MOVE)
        {
            HideTip();
        }
        if (pointer.action == LOOM_POINTER_DOWN)
        {
            m_touched = true;
            m_keyboard->Shows(false);
        }
    }

    LoomPointerFlags Presenter::Point(LoomPointer pointer, bool ours, Redirect const& redirect)
    {
        pointer.taken = !ours && pointer.action == LOOM_POINTER_DOWN;
        m_opens = 0;
        auto result = m_pointers->Take(pointer, redirect);
        Cursor(m_pointers->Cursor());
        if (ours && (result.flags & LOOM_POINTER_FOCUSES))
        {
            m_enters = LOOM_FOCUS_NONE;
            m_keys.IsTabStop(true);
            auto editing = std::exchange(m_editing, 0);
            m_keys.Focus(FocusState::Pointer);
            if (!m_engine)
            {
                return result.flags;
            }
            if (m_keys.FocusState() == FocusState::Unfocused)
            {
                m_editing = editing;
            }
            else
            {
                m_keyboard->Enter(LOOM_FOCUS_PRESSED, Now());
            }
        }
        if (auto item = std::exchange(m_opens, 0))
        {
            Choose(item);
        }
        if (Events())
        {
            Plan();
        }
        return result.flags;
    }

    void Presenter::Away(PointerRoutedEventArgs const& args, LoomPointerAction action)
    {
        if (!m_engine)
        {
            return;
        }
        auto host = Host();
        auto pointer = PointerOf(args.GetCurrentPoint(host));
        if (action == LOOM_POINTER_LEAVE && args.OriginalSource() != host)
        {
            auto const& at = pointer.position;
            if (at.x >= 0 && at.y >= 0 && at.x < host.ActualWidth() && at.y < host.ActualHeight())
            {
                return;
            }
        }
        Leave(pointer, action);
    }

    void Presenter::Leave(LoomPointer pointer, LoomPointerAction action)
    {
        pointer.action = action;
        if (action == LOOM_POINTER_CANCEL && pointer.kind != LOOM_POINTER_TOUCH)
        {
            m_held = 0;
        }
        HideTip();
        m_pointers->Take(pointer);
        Cursor(m_pointers->Cursor());
        if (Events())
        {
            Plan();
        }
    }

    KeyPress Presenter::PressOf(KeyRoutedEventArgs const& args, bool down) const
    {
        auto status = args.KeyStatus();
        KeyPress press;
        press.key = uint32_t(args.Key());
        press.scan = status.ScanCode;
        press.extended = status.IsExtendedKey;
        press.down = down;
        press.repeats = down && status.WasKeyDown;
        press.modifiers = Modifiers();
        press.time = Now();
        return press;
    }

    void Presenter::Pressed(KeyRoutedEventArgs const& args, bool down)
    {
        if (m_engine && IsHeld() && !(m_drawn && m_keyboard->Has()))
        {
            Hold(true);
        }
        if (!m_engine || !m_keyboard->Has())
        {
            return;
        }
        if (down)
        {
            HideTip();
        }
        auto press = PressOf(args, down);
        if (down)
        {
            m_backwards = press.key == VK_TAB && (press.modifiers & LOOM_SHIFT);
            if (m_backwards && !m_focused && !m_touched)
            {
                return;
            }
        }
        auto result = m_keyboard->Press(press, GetKeyboardLayout(0));
        if (result == LOOM_KEY_USED)
        {
            args.Handled(true);
            if (down)
            {
                m_touched |= press.key == VK_TAB;
                m_arrived = false;
                m_keyboard->Shows(true);
            }
        }
        else if (down && result == LOOM_KEY_UNUSED && Menus(press) && m_speech->Menu())
        {
            args.Handled(true);
        }
        if (Events())
        {
            Plan();
        }
    }

    void Presenter::Typing(KeyRoutedEventArgs const& args, bool down)
    {
        if (!m_engine || !m_editing || IsHeld())
        {
            return;
        }
        if (down)
        {
            HideTip();
        }
        auto press = PressOf(args, down);
        if (down)
        {
            m_backwards = press.key == VK_TAB && (press.modifiers & LOOM_SHIFT);
        }
        if (down && m_contents && press.key == VK_TAB)
        {
            bool keeps = m_contents->Keeps(m_editing, m_backwards);
            Host().TabFocusNavigation(keeps ? KeyboardNavigationMode::Local : KeyboardNavigationMode::Once);
            if (keeps)
            {
                return;
            }
        }
        press.field = m_editing;
        press.sends = down && !press.repeats && m_fields->Sends(m_editing, press.key, press.modifiers);
        auto result = m_keyboard->Press(press, GetKeyboardLayout(0));
        if (down && result == LOOM_KEY_USED)
        {
            m_keyboard->Shows(true);
        }
        if (result == LOOM_KEY_USED || (result == LOOM_KEY_UNUSED && down && m_fields->Press(m_editing, press.key, press.modifiers, press.repeats)))
        {
            args.Handled(true);
        }
        if (Events())
        {
            Plan();
        }
    }

    LoomPointerFlags Presenter::Pretend(LoomPointerKind kind, LoomPointerAction action, LoomButton button, LoomModifiers modifiers, LoomPoint at, LoomPoint wheel, bool handled)
    {
        if (!m_engine)
        {
            return 0;
        }
        LoomPointer pointer{};
        pointer.kind = kind;
        pointer.id = 1;
        pointer.button = button;
        pointer.modifiers = modifiers;
        pointer.position = at;
        pointer.time = Now();
        if (action == LOOM_POINTER_LEAVE || action == LOOM_POINTER_CANCEL)
        {
            Leave(pointer, action);
            return 0;
        }
        if (action == LOOM_POINTER_WHEEL)
        {
            pointer.action = LOOM_POINTER_WHEEL;
            pointer.wheel = wheel;
            m_pointers->Wheel(pointer);
            if (Events())
            {
                Plan();
            }
            return 0;
        }
        Act(pointer, action == LOOM_POINTER_DOWN, action == LOOM_POINTER_UP);
        return Point(pointer, !handled, {});
    }

    namespace
    {
        thread_local bool passing = false;
        thread_local uint64_t round = 0;
    }

    void Presenter::Arriving(GettingFocusEventArgs const& args)
    {
        m_enters = LOOM_FOCUS_NONE;
        m_arrives = false;
        m_strays = LOOM_FOCUS_NONE;
        if (args.NewFocusedElement() != m_keys)
        {
            m_passes = LOOM_FOCUS_NONE;
        }
        bool keyed = passing || args.FocusState() == FocusState::Keyboard;
        bool programmatic = !keyed && args.FocusState() == FocusState::Programmatic;
        bool comes = args.OldFocusedElement() || !IsHeld();
        if (m_keyboard && comes)
        {
            auto device = args.InputDevice();
            bool last = device == FocusInputDeviceKind::Keyboard || device == FocusInputDeviceKind::GameController;
            m_keyboard->Shows(programmatic ? last : keyed);
        }
        auto direction = args.Direction();
        bool back = direction == FocusNavigationDirection::Previous;
        if (keyed && !back && direction != FocusNavigationDirection::Next)
        {
            return;
        }
        auto host = Host().as<DependencyObject>();
        for (auto from = args.OldFocusedElement(); from; from = VisualTreeHelper::GetParent(from))
        {
            if (from == host)
            {
                if (passing)
                {
                    args.TryCancel();
                }
                return;
            }
        }
        if (!keyed)
        {
            m_arrives = comes && !m_taking && args.NewFocusedElement() == m_keys;
            return;
        }
        m_enters = back ? LOOM_FOCUS_LAST : LOOM_FOCUS_FIRST;
        auto element = args.NewFocusedElement();
        bool guest = Owns(element);
        bool passes = guest && !m_keys.IsTabStop();
        if (passes)
        {
            m_keys.IsTabStop(true);
        }
        if (element != m_keys && m_keys.IsTabStop() && !args.TrySetNewFocusedElement(m_keys) && guest)
        {
            m_strays = m_enters;
        }
        if (passes)
        {
            round += passing ? 0 : 1;
            m_passes = std::exchange(m_passed, round) == round ? LOOM_FOCUS_NONE : m_enters;
        }
    }

    void Presenter::Hold(bool has)
    {
        if (m_engine)
        {
            Do([has](Presenter& page) { page.Held(has); });
        }
    }

    bool Presenter::PassOn(LoomFocus to)
    {
        auto root = m_keys.XamlRoot();
        if (!IsHeld() || !root || !root.Content())
        {
            return false;
        }
        FindNextElementOptions options;
        options.SearchRoot(root.Content());
        Busy busy(passing);
        return FocusManager::TryMoveFocus(to == LOOM_FOCUS_LAST ? FocusNavigationDirection::Previous : FocusNavigationDirection::Next, options) && !IsHeld();
    }

    void Presenter::Held(bool has)
    {
        auto enters = std::exchange(m_enters, LOOM_FOCUS_NONE);
        if (auto to = std::exchange(m_passes, LOOM_FOCUS_NONE); to != LOOM_FOCUS_NONE && has && PassOn(to))
        {
            return;
        }
        if (has && !DrawFirst())
        {
            Plan();
            return;
        }
        if (has && IsHeld() && std::exchange(m_editing, 0) && enters == LOOM_FOCUS_NONE)
        {
            m_engine.Focus(Now(), LOOM_FOCUS_NONE);
        }
        bool entered = has && enters != LOOM_FOCUS_NONE && m_keyboard->Enter(enters, Now());
        m_touched |= entered;
        entered |= has && Arrive();
        if (!entered)
        {
            m_keyboard->Have(has, Now());
        }
        m_speech->Have(has);
        if (!has && (m_drawn || m_failed) && !m_takes && !IsHeld() && !IsUnderPopup())
        {
            m_keys.IsTabStop(false);
        }
        Plan();
    }

    bool Presenter::Arrive()
    {
        if (!m_arrives || !m_drawn || (m_list && !std::isnan(m_restore)))
        {
            return false;
        }
        m_arrives = false;
        if (m_focused || m_touched || !IsHeld())
        {
            return false;
        }
        auto* scroller = m_list ? m_renderer->ScrollerOf(m_list) : nullptr;
        double at = scroller ? scroller->At() - m_list_start : 0;
        if (at < 0.5)
        {
            m_touched = m_keyboard->Enter(LOOM_FOCUS_FIRST, Now());
        }
        else if (auto item = FirstInView())
        {
            m_touched = m_keyboard->Enter(LOOM_FOCUS_ITEM, Now(), item);
        }
        m_arrived = m_touched;
        if (m_touched)
        {
            Dirty();
        }
        return m_touched;
    }

    bool Presenter::Stays(LoomId list) const
    {
        std::vector<LoomId> lists;
        if (m_stays && m_update)
        {
            m_renderer->ListsOver(m_update->frame.focused, lists);
        }
        return std::find(lists.begin(), lists.end(), list) != lists.end();
    }

    LoomId Presenter::FirstInView() const
    {
        LoomId covered = 0;
        Items const items(m_update);
        for (uint32_t i = 0; i < items.Count(); ++i)
        {
            auto const& item = items[i];
            LoomPoint corners[4]{};
            if (!TabStopsAt(item) || !m_engine.Corners(Now(), item.id, corners))
            {
                continue;
            }
            auto [left, right] = std::minmax({ corners[0].x, corners[1].x, corners[2].x, corners[3].x });
            auto [top, bottom] = std::minmax({ corners[0].y, corners[1].y, corners[2].y, corners[3].y });
            if (left < -0.5 || top < -0.5 || right > m_width + 0.5 || bottom > m_height + 0.5)
            {
                continue;
            }
            auto over = m_engine.At(Now(), { (left + right) / 2, std::min(top + 1, bottom) });
            for (auto inside = i; inside < items.End(i); ++inside)
            {
                if (items[inside].id == over)
                {
                    return item.id;
                }
            }
            covered = covered ? covered : item.id;
        }
        return covered;
    }

    bool Presenter::DrawFirst()
    {
        if (m_drawn || Works() || m_failed || m_width == 0 || m_height == 0)
        {
            return true;
        }
        return !Update() || (Events() && IsHeld());
    }

    bool Presenter::IsHeld() const
    {
        return m_keys.FocusState() != FocusState::Unfocused;
    }

    bool Presenter::Owns(winrt::Windows::Foundation::IInspectable const& element) const
    {
        return element && ((m_fields && m_fields->Owns(element)) || (m_contents && m_contents->Owns(element)));
    }

    bool Presenter::HoldsGuest() const
    {
        auto root = m_keys.XamlRoot();
        return root && Owns(FocusManager::GetFocusedElement(root));
    }

    bool Presenter::IsUnderPopup() const
    {
        auto root = m_keys.XamlRoot();
        if (!root)
        {
            return false;
        }
        auto popups = VisualTreeHelper::GetOpenPopupsForXamlRoot(root);
        return std::any_of(begin(popups), end(popups), [](auto const& popup) { return !popup.Child().template try_as<ToolTip>(); });
    }

    void Presenter::Focus(LoomId item)
    {
        bool edits = std::exchange(m_editing, 0) != 0;
        bool backwards = std::exchange(m_backwards, false);
        auto enter = [&] { return (m_contents && m_contents->Focus(item, backwards)) || m_fields->Focus(item); };
        if (item && m_fields && (m_fields->Has(item) || (m_contents && m_contents->HasElement(item))))
        {
            if (!enter())
            {
                m_over.UpdateLayout();
                enter();
            }
        }
        else if (edits || (item && !m_keyboard->Has()))
        {
            TakeKeys();
        }
    }

    void Presenter::Choose(LoomId item)
    {
        auto const* control = m_renderer ? m_renderer->ControlOf(item) : nullptr;
        LoomPoint corners[4]{};
        if (!control || control->Kind() != LOOM_CONTROL_COMBO_BOX || !m_engine.Corners(Now(), item, corners))
        {
            return;
        }
        double left = INFINITY, top = INFINITY, right = -INFINITY, bottom = -INFINITY;
        for (auto const& corner : corners)
        {
            left = std::min(left, corner.x);
            top = std::min(top, corner.y);
            right = std::max(right, corner.x);
            bottom = std::max(bottom, corner.y);
        }
        auto const* window = Window().Themed();
        WholeSurroundings whole(m_themed || !window ? m_surroundings.now.environment : window->environment, window ? &window->environment : nullptr);
        auto& environment = whole.environment;
        auto& colors = whole.colors;
        auto named = [&](std::string_view name) {
            return std::any_of(colors.begin(), colors.end(), [&](auto const& color) { return std::string_view(color.name.data, color.name.size) == name; });
        };
        if (!named("text"))
        {
            colors.push_back((m_dark ? PlainDark : PlainLight)[0]);
        }
        colors.push_back({ { "accent", 6 }, m_accent, nullptr });
        environment.parts |= LOOM_ENVIRONMENT_DARK | LOOM_ENVIRONMENT_RIGHT_TO_LEFT;
        environment.dark = m_dark;
        environment.colors = colors.data();
        environment.color_count = colors.size();
        environment.right_to_left = control->RightToLeft();
        if (!m_choices)
        {
            m_choices = std::make_unique<Choices>(m_window.part, [this](LoomId chosen, int64_t index, bool focus) { Chosen(chosen, index, focus); });
        }
        m_choices->Open(Host(), environment, item, control->Titles(), std::lround(control->Value()), { left, top, right - left, bottom - top },
            m_keyboard->Showing());
    }

    void Presenter::Chosen(LoomId item, int64_t index, bool focus)
    {
        if (!m_engine)
        {
            return;
        }
        if (focus)
        {
            TakeKeys();
        }
        if (index >= 0)
        {
            Do([item, index](Presenter& page) {
                LoomValue value{};
                value.kind = LOOM_VALUE_INT;
                value.as.integer = index;
                page.m_engine.Changed(Now(), item, value, true);
                page.Wake();
            });
        }
    }

    LoomPresenter* Presenter::Choosing() const
    {
        return m_choices ? m_choices->Shown() : nullptr;
    }

    void Presenter::TakeKeys()
    {
        m_enters = LOOM_FOCUS_NONE;
        m_keys.IsTabStop(true);
        Busy taking(m_taking);
        m_keys.Focus(FocusState::Programmatic);
    }

    void Presenter::Guests()
    {
        if (m_fields)
        {
            return;
        }
        m_over = Canvas();
        m_over.BringIntoViewRequested([this](auto const&, BringIntoViewRequestedEventArgs const& args) {
            args.Handled(true);
            if (!m_engine || !m_editing)
            {
                return;
            }
            std::vector<LoomId> lists;
            m_renderer->ListsOver(m_editing, lists);
            bool swiped = std::any_of(lists.begin(), lists.end(), [&](LoomId list) {
                auto const* scroller = m_renderer->ScrollerOf(list);
                return scroller && scroller->Swiped();
            });
            if (!swiped)
            {
                m_engine.Focus(Now(), LOOM_FOCUS_ITEM, m_editing);
                Plan();
            }
        });
        Host().Children().InsertAt(1, m_over);
        m_overlay = std::make_unique<Overlay>(m_over, *m_renderer);
        Fields::Calls calls;
        calls.changed = [this](LoomId item, std::string const& text, bool done) { Type(item, text, done); };
        calls.focused = [this](LoomId item, bool has) { Edits(item, has); };
        calls.yields = [this] {
            m_editing = 0;
            TakeKeys();
        };
        calls.wakes = [this] { Wake(); };
        m_fields = std::make_unique<Fields>(m_over, *m_overlay, Context().Words(), std::move(calls));
        m_fields->Theme(m_dark, m_accent);
        if (m_owner.make)
        {
            Contents::Calls passed;
            passed.focused = [this](LoomId item, bool has) { Edits(item, has); };
            passed.yields = [this] {
                m_editing = 0;
                TakeKeys();
            };
            m_contents = std::make_unique<Contents>(m_over, *m_overlay, *m_renderer, m_owner, std::move(passed));
        }
    }

    void Presenter::Watch()
    {
        if (m_contents)
        {
            m_contents->Watch(m_width, m_height, m_loaded);
        }
        if (m_renderer)
        {
            Sparkle(m_renderer->Watch(m_width, m_height, m_loaded));
        }
    }

    void Presenter::Sparkle(bool shown)
    {
        if (!shown)
        {
            if (m_dust)
            {
                m_dust.Stop();
            }
            return;
        }
        if (!m_dust)
        {
            m_dust = DispatcherTimer();
            m_dust.Interval(std::chrono::duration_cast<winrt::Windows::Foundation::TimeSpan>(std::chrono::duration<double>(1.0 / 30)));
            m_dust.Tick([this](auto const&, auto const&) {
                if (!m_renderer || !m_renderer->Shake())
                {
                    m_dust.Stop();
                }
            });
        }
        if (!m_dust.IsEnabled())
        {
            m_dust.Start();
        }
    }

    void Presenter::Type(LoomId item, std::string const& text, bool done)
    {
        if (Context().Refuses(m_engine.Id()))
        {
            Do([item, text, done](Presenter& page) { page.Type(item, text, done); });
            return;
        }
        LoomValue value{};
        value.kind = LOOM_VALUE_STRING;
        value.as.string = { text.data(), text.size() };
        m_engine.Changed(Now(), item, value, done);
        Wake();
    }

    void Presenter::Edits(LoomId item, bool has)
    {
        Do([item, has](Presenter& page) { page.Edited(item, has); });
    }

    void Presenter::Edited(LoomId item, bool has)
    {
        if (auto enters = std::exchange(m_strays, LOOM_FOCUS_NONE); has && enters != LOOM_FOCUS_NONE && HoldsGuest())
        {
            TakeKeys();
            m_enters = enters;
            return;
        }
        if (has)
        {
            m_editing = item;
            m_engine.Focus(Now(), LOOM_FOCUS_ITEM, item);
            m_speech->Editing(item);
        }
        else if (m_editing == item)
        {
            if (HoldsGuest())
            {
                return;
            }
            m_editing = 0;
            m_engine.Focus(Now(), LOOM_FOCUS_NONE);
        }
        Plan();
    }

    void Presenter::Cursor(LoomCursor cursor)
    {
        if (cursor == m_cursor)
        {
            return;
        }
        m_cursor = cursor;
        using Shape = winrt::UIInput::InputSystemCursorShape;
        constexpr Shape shapes[] = { Shape::Arrow, Shape::Hand, Shape::IBeam, Shape::SizeWestEast, Shape::SizeNorthSouth };
        auto shape = shapes[cursor < std::size(shapes) ? cursor : 0];
        Host().as<IUIElementProtected>().ProtectedCursor(winrt::UIInput::InputSystemCursor::Create(shape));
    }

    void Presenter::Tip(PortUpdate const& update)
    {
        std::string_view text(update.changed.tooltip.data, update.changed.tooltip.size);
        if (update.changed.tooltip_item == m_tip_item && text == m_tip_text)
        {
            return;
        }
        HideTip();
        m_tip_item = update.changed.tooltip_item;
        m_tip_text = text;
        m_tip_due = m_tip_item && !m_tip_text.empty() ? Now() + GetDoubleClickTime() / 1000.0 : INFINITY;
    }

    void Presenter::HideTip()
    {
        m_tip_due = INFINITY;
        if (m_tip && m_tip.IsOpen())
        {
            m_tip.IsOpen(false);
        }
    }

    void Presenter::ShowTip(double now)
    {
        if (now < m_tip_due)
        {
            return;
        }
        m_tip_due = INFINITY;
        LoomPoint corners[4];
        if (!m_engine.Corners(now, m_tip_item, corners))
        {
            return;
        }
        if (!m_tip)
        {
            m_tip = ToolTip();
            m_tip.Placement(Primitives::PlacementMode::Top);
            ToolTipService::SetToolTip(m_page, m_tip);
        }
        auto [left, right] = std::minmax({ corners[0].x, corners[1].x, corners[2].x, corners[3].x });
        auto [top, bottom] = std::minmax({ corners[0].y, corners[1].y, corners[2].y, corners[3].y });
        m_tip.PlacementRect(winrt::Windows::Foundation::Rect{ float(left), float(top), float(right - left), float(bottom - top) });
        TextBlock words;
        words.Text(winrt::to_hstring(m_tip_text));
        words.TextWrapping(TextWrapping::Wrap);
        words.FlowDirection(m_renderer->RightToLeft(m_tip_item) ? FlowDirection::RightToLeft : FlowDirection::LeftToRight);
        m_tip.Content(words);
        m_tip.IsOpen(true);
    }
}
