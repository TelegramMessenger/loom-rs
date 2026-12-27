#include "Presenter.h"

#include <algorithm>
#include <chrono>
#include <cstring>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIControls;
    using namespace winrt::UIXamlInput;

    using winrt::UIHosting::ElementCompositionPreview;
    using winrt::UIMedia::VisualTreeHelper;

    namespace
    {
        constexpr double Soon = 1.0 / 30;
        constexpr double Longest = 86400;
        constexpr double Held = 0.35;

        LoomNamedColor const PlainLight[] = { { { "text", 4 }, 0xff1b1b1bu } };
        LoomNamedColor const PlainDark[] = { { { "text", 4 }, 0xffffffffu } };

        LoomColor AccentOf(LoomTheme const& theme, winrt::Windows::UI::ViewManagement::UISettings const& settings)
        {
            for (size_t i = 0; i < theme.color_count; ++i)
            {
                if (std::string_view(theme.colors[i].name.data, theme.colors[i].name.size) == "accent")
                {
                    return theme.colors[i].color;
                }
            }
            using winrt::Windows::UI::ViewManagement::UIColorType;
            auto color = settings.GetColorValue(theme.dark ? UIColorType::AccentLight2 : UIColorType::AccentDark1);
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

        bool Menus(KeyPress const& press)
        {
            return press.key == VK_APPS || (press.key == VK_F10 && press.modifiers == LOOM_SHIFT);
        }
    }

    LoomString OwnedTheme::Own(LoomString text)
    {
        auto const& kept = strings.emplace_back(text.data, text.size);
        return { kept.data(), kept.size() };
    }

    void OwnedTheme::Set(LoomTheme const& from)
    {
        strings.clear();
        gradients.clear();
        stops.clear();
        colors.assign(from.colors, from.colors + from.color_count);
        fonts.assign(from.fonts, from.fonts + from.font_count);
        for (auto& color : colors)
        {
            color.name = Own(color.name);
            color.material = color.material.size ? Own(color.material) : LoomString{};
            if (color.gradient)
            {
                auto& gradient = gradients.emplace_back(*color.gradient);
                gradient.stops = stops.emplace_back(gradient.stops, gradient.stops + gradient.stop_count).data();
                color.gradient = &gradient;
            }
        }
        for (auto& font : fonts)
        {
            font.name = Own(font.name);
            font.font.family = Own(font.font.family);
        }
        theme = from;
        theme.colors = colors.data();
        theme.fonts = fonts.data();
    }

    Presenter::Presenter(Panel const& host) : m_host(winrt::get_abi(host)), m_speech(std::make_shared<Speech>(*this))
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
        attempt([this] { m_speech->Detach(); });
        attempt([this] {
            Stop();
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

    LoomApp Presenter::Wrapped()
    {
        LoomApp app = m_app;
        app.context = this;
        if (m_app.call)
        {
            app.call = [](void* context, uint32_t function, LoomValue const* arguments, size_t count, LoomAnswer* answer) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                to.call(to.context, function, arguments, count, answer);
            };
        }
        if (m_app.subscribe)
        {
            app.subscribe = [](void* context, uint64_t subscription, uint32_t function, LoomValue const* arguments, size_t count,
                                LoomAnswer* answer) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                to.subscribe(to.context, subscription, function, arguments, count, answer);
            };
        }
        if (m_app.unsubscribe)
        {
            app.unsubscribe = [](void* context, uint64_t subscription) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                to.unsubscribe(to.context, subscription);
            };
        }
        if (m_app.read_rows)
        {
            app.read_rows = [](void* context, uint64_t list, uint64_t first, uint64_t count, LoomAnswer* answer) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                to.read_rows(to.context, list, first, count, answer);
            };
        }
        if (m_app.row_with_key)
        {
            app.row_with_key = [](void* context, uint64_t list, LoomValue const* key, uint64_t* row) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                return to.row_with_key(to.context, list, key, row);
            };
        }
        if (m_app.string)
        {
            app.string = [](void* context, LoomString key, LoomValue const* arguments, size_t count, LoomAnswer* answer) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                to.string(to.context, key, arguments, count, answer);
            };
        }
        if (m_app.format)
        {
            app.format = [](void* context, LoomFormat format, LoomValue const* arguments, size_t count, LoomAnswer* answer) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                to.format(to.context, format, arguments, count, answer);
            };
        }
        if (m_app.fault)
        {
            app.fault = [](void* context, LoomFault const* fault) {
                auto const& to = static_cast<Presenter*>(context)->m_app;
                to.fault(to.context, fault);
            };
        }
        app.measure_text = [](void* context, LoomText const* text, LoomTextSize* size) {
            try
            {
                static_cast<Presenter*>(context)->m_texts->Measure(*text, *size);
            }
            catch (...)
            {
                *size = {};
            }
        };
        app.text_at = [](void* context, LoomText const* text, LoomPoint size, LoomPoint point) -> uint32_t {
            try
            {
                return static_cast<Presenter*>(context)->m_texts->At(*text, size, point);
            }
            catch (...)
            {
                return LOOM_NO_INDEX;
            }
        };
        app.forget_text = [](void* context, uint64_t layout) { static_cast<Presenter*>(context)->m_texts->Forget(layout); };
        app.measure = [](void* context, LoomMeasure const* what, LoomPoint* size) {
            auto& here = *static_cast<Presenter*>(context);
            if (what->kind == LOOM_ITEM_IMAGE && what->as.image)
            {
                auto const& name = what->as.image->name;
                if (auto glyph = here.GlyphOf({ name.data, name.size }))
                {
                    *size = { glyph->size, glyph->size };
                    return true;
                }
                LoomPixels pixels{};
                if (!here.m_owner.image)
                {
                    return false;
                }
                if (!here.m_owner.image(here.m_owner.context, what->as.image->name, &pixels) || !pixels.pixels)
                {
                    return false;
                }
                *size = { double(pixels.width), double(pixels.height) };
                return true;
            }
            if (here.m_app.measure && here.m_app.measure(here.m_app.context, what, size))
            {
                return true;
            }
            try
            {
                if (what->kind == LOOM_ITEM_FIELD && what->as.field)
                {
                    here.Guests();
                    return here.m_fields->Measure(*what->as.field, what->max_width, *size);
                }
                if (what->kind != LOOM_ITEM_CONTROL || !what->as.control)
                {
                    return false;
                }
                *size = ControlSize(*what->as.control, *here.m_texts, what->max_width);
                return true;
            }
            catch (...)
            {
                return false;
            }
        };
        app.wake = [](void* context) { static_cast<Presenter*>(context)->Wake(); };
        return app;
    }

    Images Presenter::ImagesOf()
    {
        if (!m_owner.image && !m_owner.glyph)
        {
            return {};
        }
        return [this](std::string const& name) -> std::shared_ptr<Bitmap const> {
            if (auto glyph = GlyphOf(name))
            {
                return glyph;
            }
            LoomPixels pixels{};
            if (!m_owner.image || !m_owner.image(m_owner.context, { name.data(), name.size() }, &pixels) || !pixels.pixels)
            {
                return nullptr;
            }
            auto bitmap = std::make_shared<Bitmap>();
            bitmap->width = pixels.width;
            bitmap->height = pixels.height;
            bitmap->pixels.resize(size_t(pixels.width) * pixels.height);
            for (uint32_t row = 0; row < pixels.height; ++row)
            {
                std::memcpy(bitmap->pixels.data() + size_t(row) * pixels.width,
                    static_cast<uint8_t const*>(pixels.pixels) + size_t(row) * pixels.stride, size_t(pixels.width) * 4);
            }
            return bitmap;
        };
    }

    std::shared_ptr<Bitmap const> Presenter::GlyphOf(std::string const& name)
    {
        if (!m_owner.glyph)
        {
            return nullptr;
        }
        auto [found, fresh] = m_glyphs.try_emplace(name);
        if (fresh)
        {
            LoomGlyph glyph{};
            if (m_owner.glyph(m_owner.context, { name.data(), name.size() }, &glyph) && glyph.text.size > 0 && glyph.size > 0)
            {
                auto made = std::make_shared<Bitmap>();
                made->glyph.assign(glyph.text.data, glyph.text.size);
                made->family.assign(glyph.family.data, glyph.family.size);
                made->size = glyph.size;
                found->second = std::move(made);
            }
        }
        return found->second;
    }

    LoomStatus Presenter::Open(LoomPage* page, LoomApp const& app, LoomPresenterApp const& owner, LoomView** view)
    {
        Close();
        m_app = app;
        m_owner = owner;
        m_glyphs.clear();
        m_texts = std::make_unique<Texts>(Fonts::System());
        auto wrapped = Wrapped();
        auto status = loom_view_create(LOOM_INTERFACE, page, &wrapped, &m_view);
        if (status != LOOM_OK)
        {
            m_view = nullptr;
            m_texts.reset();
            return status;
        }
        ++m_opened;
        m_failed = false;
        m_told.clear();
        BOOL reader = FALSE;
        m_speech->Open(SystemParametersInfoW(SPI_GETSCREENREADER, 0, &reader, 0) && reader);

        auto compositor = ElementCompositionPreview::GetElementVisual(m_page).Compositor();
        m_devices = Devices::For(compositor);
        m_root = compositor.CreateContainerVisual();
        m_root.RelativeSizeAdjustment({ 1, 1 });
        ElementCompositionPreview::SetElementChildVisual(m_page, m_root);
        m_scale = ScaleNow();
        m_width = m_height = 0;
        m_materials_due = false;
        m_window = std::make_unique<WindowRenderer>(compositor, m_scale, m_devices->Shared(), ImagesOf());
        m_renderer = std::make_unique<Renderer>(*m_window, m_root, MaterialsNow());
        m_renderer->UseTexts(m_texts.get(), TextWay::Coverage);
        m_renderer->Listen([this] { Plan(); });
        m_renderer->Recovers([this] { Watch(); });
        m_window->Run(Now());
        m_pointers = std::make_unique<Pointers>(m_view, *m_renderer);
        m_pointers->Choosing([this](LoomId item) { m_opens = item; });
        m_keyboard = std::make_unique<Keyboard>(m_view, *m_renderer);
        status = ApplyTheme();
        if (status != LOOM_OK)
        {
            Close();
            return status;
        }
        *view = m_view;
        m_drawn = m_takes = m_focused = m_touched = m_arrived = m_stays = false;
        m_keys.IsTabStop(true);
        m_keyboard->Shows(m_rings);
        m_keyboard->Have(IsHeld(), Now());
        Host().InvalidateMeasure();
        m_speech->Opened();
        return LOOM_OK;
    }

    void Presenter::Close()
    {
        if (!m_view)
        {
            return;
        }
        ++m_opened;
        m_speech->Close();
        HideTip();
        Stop();
        Cursor(LOOM_CURSOR_ARROW);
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
        m_window.reset();
        m_update = nullptr;
        loom_view_free(std::exchange(m_view, nullptr));
        m_texts.reset();
        m_devices.reset();
        ElementCompositionPreview::SetElementChildVisual(m_page, nullptr);
        m_root = nullptr;
        m_next = INFINITY;
        m_tip_item = 0;
        m_tip_text.clear();
        m_natural = {};
        m_keys.IsTabStop(false);
        m_app = {};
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

    LoomStatus Presenter::Theme(LoomTheme const& theme)
    {
        m_theme.Set(theme);
        m_themed = true;
        return m_view ? ApplyTheme() : LoomStatus(LOOM_OK);
    }

    LoomStatus Presenter::Materials(LoomPresenterMaterial const* materials, size_t count)
    {
        if (count && !materials)
        {
            return LOOM_BAD_CALL;
        }
        if (!count && m_materials.empty())
        {
            return LOOM_OK;
        }
        std::vector<OwnedMaterial> owned;
        owned.reserve(count);
        for (size_t i = 0; i < count; ++i)
        {
            auto const& one = materials[i];
            auto look = LookOf(one);
            if (!one.name.size || !one.name.data || !look)
            {
                return LOOM_BAD_CALL;
            }
            owned.push_back({ std::string(one.name.data, one.name.size), *look });
        }
        m_materials = std::move(owned);
        if (m_loaded)
        {
            WatchEffects();
        }
        DrawMaterials();
        return LOOM_OK;
    }

    MaterialTable Presenter::MaterialsNow()
    {
        MaterialTable table;
        if (m_materials.empty())
        {
            return table;
        }
        m_effects = m_policy.On();
        if (!m_effects)
        {
            return table;
        }
        auto const& kit = m_devices->Materials();
        for (auto const& one : m_materials)
        {
            table.insert_or_assign(one.name, MaterialOf(kit, one.look));
        }
        return table;
    }

    void Presenter::DrawMaterials()
    {
        if (m_view)
        {
            m_materials_due = true;
            Wake();
        }
    }

    void Presenter::WatchEffects()
    {
        if (m_materials.empty())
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
        if (!m_materials.empty() && m_policy.On() != m_effects)
        {
            DrawMaterials();
        }
    }

    LoomStatus Presenter::ApplyTheme()
    {
        auto host = Host();
        LoomTheme theme = m_theme.theme;
        if (!m_themed)
        {
            theme.dark = host.ActualTheme() == ElementTheme::Dark;
            theme.colors = theme.dark ? PlainDark : PlainLight;
            theme.color_count = 1;
        }
        theme.screen_reader = theme.screen_reader || m_speech->On();
        auto const& settings = m_settings;
        if (m_texts->Enlarge(settings.TextScaleFactor()))
        {
            m_renderer->Repaint();
            if (m_fields)
            {
                m_fields->Enlarge();
            }
        }
        bool animates = settings.AnimationsEnabled();
        theme.less_motion = theme.less_motion || !animates;
        if (theme.drag_distance <= 0)
        {
            int across = GetSystemMetricsForDpi(SM_CXDRAG, USER_DEFAULT_SCREEN_DPI);
            int down = GetSystemMetricsForDpi(SM_CYDRAG, USER_DEFAULT_SCREEN_DPI);
            theme.drag_distance = std::max(across, down);
        }
        m_hold = theme.hold_time > 0 ? theme.hold_time : Held;
        auto around = VisualTreeHelper::GetParent(host).try_as<FrameworkElement>();
        theme.right_to_left = theme.right_to_left || (around && around.FlowDirection() == FlowDirection::RightToLeft);
        auto bars = theme.dark ? BarLook::Dark() : BarLook{};
        auto hiding = settings.try_as<winrt::Windows::UI::ViewManagement::IUISettings5>();
        bars.always = hiding && !hiding.AutoHideScrollBars();
        bars.animates = animates;
        m_renderer->Bars(bars);
        m_keyboard->Look(theme.dark ? RingLook::Dark() : RingLook{});
        auto accent = AccentOf(theme, settings);
        m_dark = theme.dark;
        m_accent = accent;
        if (m_fields)
        {
            m_fields->Theme(m_dark, m_accent);
        }
        auto controls = theme.dark ? ControlLook::Dark(accent) : ControlLook::Light(accent);
        controls.animates = animates;
        m_renderer->Controls(controls);
        LoomColor text = (theme.dark ? PlainDark : PlainLight)[0].color;
        for (size_t i = 0; i < theme.color_count; ++i)
        {
            if (std::string_view(theme.colors[i].name.data, theme.colors[i].name.size) == "text")
            {
                text = theme.colors[i].color;
            }
        }
        m_renderer->GlyphColor(text);
        m_renderer->Titles(theme);
        auto status = loom_view_theme(m_view, &theme);
        Wake();
        return status;
    }

    double Presenter::ScaleNow() const
    {
        auto root = Host().XamlRoot();
        return root && root.RasterizationScale() > 0 ? root.RasterizationScale() : 1;
    }

    void Presenter::Entered()
    {
        m_loaded = true;
        Rooted();
        m_text_changes = m_settings.TextScaleFactorChanged(winrt::auto_revoke,
            [this, host = winrt::make_weak(Host()), queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread()](auto const&, auto const&) {
                queue.TryEnqueue(winrt::UIDispatching::DispatcherQueuePriority::Low, [this, host] {
                    auto kept = host.get();
                    if (kept && m_view)
                    {
                        ApplyTheme();
                    }
                });
            });
        WatchEffects();
        if (m_view)
        {
            ApplyTheme();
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
        Watch();
        m_text_changes.revoke();
        m_policy.Stop();
        HideTip();
        Stop();
        Rooted();
        if (m_view && m_pointers->Cancel(Now()))
        {
            Events();
        }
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
        if (m_rooted)
        {
            m_root_changes = m_rooted.Changed([this](auto const&, auto const&) {
                if (m_view && ScaleNow() != m_scale)
                {
                    Host().InvalidateMeasure();
                }
            });
        }
    }

    void Presenter::Resize(double width, double height, double scale)
    {
        if (width == m_width && height == m_height && scale == m_scale)
        {
            return;
        }
        if (scale != m_scale)
        {
            m_window->Rescale(scale);
        }
        m_width = width;
        m_height = height;
        m_scale = scale;
        loom_view_resize(m_view, width, height, scale);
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
        if (m_view && (m_fits_across || m_fits_down))
        {
            Resize(available.Width, available.Height, ScaleNow());
            if (m_dirty && !m_failed && !m_updates)
            {
                Update();
            }
        }
        return { m_fits_across ? float(m_natural.x) : available.Width, m_fits_down ? float(m_natural.y) : available.Height };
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
        if (m_view)
        {
            Resize(m_fits_across ? INFINITY : size.Width, m_fits_down ? INFINITY : size.Height, ScaleNow());
            Plan();
        }
        return size;
    }

    void Presenter::Wake()
    {
        m_dirty = true;
        Plan();
    }

    void Presenter::Refresh()
    {
        if (m_view)
        {
            Wake();
        }
    }

    void Presenter::Plan()
    {
        if (!m_view || !m_loaded || m_failed || m_renders)
        {
            return;
        }
        m_renders = true;
        m_frames = winrt::UIMedia::CompositionTarget::Rendering([this](auto const&, auto const&) { Frame(); });
    }

    void Presenter::Stop()
    {
        if (std::exchange(m_renders, false))
        {
            winrt::UIMedia::CompositionTarget::Rendering(m_frames);
        }
        if (m_timer)
        {
            m_timer.Stop();
        }
        if (m_dust)
        {
            m_dust.Stop();
        }
    }

    void Presenter::Frame()
    {
        if (m_updates)
        {
            return;
        }
        if (!m_view || m_width == 0 || m_height == 0)
        {
            Stop();
            return;
        }
        double now = Now();
        if (m_pointers->Ripens(Clock::NextFrame() - m_hold))
        {
            return;
        }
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
        if (!Events())
        {
            return;
        }
        m_speech->Resume();
        if ((m_dirty || now >= m_next) && (!Update() || !Events()))
        {
            return;
        }
        if (Restore())
        {
            moved |= Hear(now);
            if (!Update() || !Events())
            {
                return;
            }
        }
        moved |= Arrive();
        double until = std::min({ m_next, m_pointers->Next(), m_tip_due });
        if (m_dirty || moved || until <= now + Soon)
        {
            return;
        }
        Stop();
        if (std::isinf(until))
        {
            return;
        }
        if (!m_timer)
        {
            m_timer = DispatcherTimer();
            m_timer.Tick([this](auto const&, auto const&) {
                m_timer.Stop();
                Plan();
            });
        }
        std::chrono::duration<double> wait(std::min(until - now - Soon / 2, Longest));
        m_timer.Interval(std::chrono::duration_cast<winrt::Windows::Foundation::TimeSpan>(wait));
        m_timer.Start();
    }

    bool Presenter::Hear(double now)
    {
        LoomId list = 0;
        double at = 0;
        double rest = 0;
        bool moved = false;
        while (m_renderer->NextScrolled(list, at, rest))
        {
            Ran(loom_view_scrolled(m_view, now, list, at, rest));
            moved = true;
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
        if (m_view)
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

    bool Presenter::Update()
    {
        Busy busy(m_busy);
        Busy updates(m_updates);
        m_dirty = false;
        if (std::exchange(m_materials_due, false))
        {
            m_renderer->Materials(MaterialsNow());
        }
        LoomUpdate const* update = nullptr;
        double now = Clock::NextFrame();
        m_speech->Forget();
        m_update = nullptr;
        if (auto status = loom_view_update(m_view, now, Clock::Utc(now), &update); status != LOOM_OK)
        {
            m_failed = status != LOOM_NOT_READY;
            m_next = INFINITY;
            if (m_failed && !m_drawn && !IsHeld() && !IsUnderPopup())
            {
                m_keys.IsTabStop(false);
            }
            Stop();
            Tell(status);
            return false;
        }
        m_told.clear();
        m_drawn = true;
        m_stays = std::exchange(m_arrived, false);
        m_update = update;
        m_focused = update->focused != 0;
        m_window->Keep(now);
        m_renderer->Apply(*update);
        bool kept = m_pointers->Kept();
        m_pointers->Keeps(*update, Now());
        bool keeps = !kept && m_pointers->Kept();
        m_next = update->next;
        Reach(*update);
        bool changed = update->change_count || update->removed_count;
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
        Cursor(update->cursor);
        Tip(*update);
        m_speech->Heard(*update);
        if (update->item_count)
        {
            auto const& frame = update->items[0].frame;
            bool grew = (m_fits_across && frame.width != m_natural.x) || (m_fits_down && frame.height != m_natural.y);
            m_natural = { frame.width, frame.height };
            if (grew)
            {
                Host().InvalidateMeasure();
            }
        }
        if (keeps)
        {
            Host().CancelDirectManipulations();
        }
        return true;
    }

    void Presenter::Tell(LoomStatus status)
    {
        auto error = loom_error();
        std::string text(error.data, error.size);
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
        m_dirty |= status == LOOM_PAGE_FAILED && !m_failed;
    }

    void Presenter::Reach(LoomUpdate const& update)
    {
        if (!update.change_count && !update.removed_count)
        {
            return;
        }
        bool takes = false;
        LoomItem const* list = nullptr;
        m_guests.clear();
        for (uint32_t i = 0; i < update.item_count; ++i)
        {
            auto const& item = update.items[i];
            takes |= (item.flags & LOOM_TAKES_FOCUS) && !(item.flags & (LOOM_IS_LEAVING | LOOM_IS_DISABLED));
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
        if (m_busy)
        {
            Plan();
            return true;
        }
        Busy busy(m_busy);
        auto opened = m_opened;
        while (auto const* event = loom_view_next_event(m_view))
        {
            if (event->kind == LOOM_EVENT_SCROLL)
            {
                auto* scroller = m_renderer->ScrollerOf(event->item);
                if (scroller && Stays(event->item))
                {
                    m_dirty = true;
                    Ran(loom_view_scrolled(m_view, Now(), event->item, scroller->At(), scroller->Rest()));
                }
                else if (scroller)
                {
                    scroller->Go(event->to, event->duration, event->curve);
                }
                continue;
            }
            if (event->kind == LOOM_EVENT_GLIDE)
            {
                if (auto* scroller = m_renderer->ScrollerOf(event->item))
                {
                    scroller->Glide(event->to, event->until);
                }
                continue;
            }
            if (event->kind == LOOM_EVENT_CHOOSE)
            {
                Choose(event->item);
                continue;
            }
            if (event->kind == LOOM_EVENT_FOCUS)
            {
                Focus(event->item);
            }
            if ((event->kind != LOOM_EVENT_FOCUS || event->item == 0) && m_owner.event)
            {
                m_owner.event(m_owner.context, event);
            }
            if (opened != m_opened)
            {
                Plan();
                return false;
            }
        }
        Ran(m_pointers->Status());
        Ran(m_keyboard->Status());
        return true;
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
        if (!m_view)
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
            if (!m_view)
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
        if (!m_view)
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
        if (m_view && IsHeld() && !(m_drawn && m_keyboard->Has()))
        {
            Hold(true);
        }
        if (!m_view || !m_keyboard->Has())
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
        if (!m_view || !m_editing || IsHeld())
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
        if (!m_view)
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

    void Presenter::Arriving(GettingFocusEventArgs const& args)
    {
        m_enters = LOOM_FOCUS_NONE;
        m_arrives = false;
        bool programmatic = args.FocusState() == FocusState::Programmatic;
        bool keyed = args.FocusState() == FocusState::Keyboard;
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
                return;
            }
        }
        if (!keyed)
        {
            m_arrives = comes && !m_taking && args.NewFocusedElement() == m_keys;
            return;
        }
        m_enters = back ? LOOM_FOCUS_LAST : LOOM_FOCUS_FIRST;
        if (args.NewFocusedElement() != m_keys && m_keys.IsTabStop())
        {
            args.TrySetNewFocusedElement(m_keys);
        }
    }

    void Presenter::Hold(bool has)
    {
        if (!m_view)
        {
            return;
        }
        auto enters = std::exchange(m_enters, LOOM_FOCUS_NONE);
        if (has && !DrawFirst())
        {
            Plan();
            return;
        }
        if (has && IsHeld() && std::exchange(m_editing, 0) && enters == LOOM_FOCUS_NONE)
        {
            loom_view_focus(m_view, Now(), LOOM_FOCUS_NONE, 0, LOOM_NO_INDEX, nullptr);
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
        m_dirty |= m_touched;
        return m_touched;
    }

    bool Presenter::Stays(LoomId list) const
    {
        std::vector<LoomId> lists;
        if (m_stays && m_update)
        {
            m_renderer->ListsOver(m_update->focused, lists);
        }
        return std::find(lists.begin(), lists.end(), list) != lists.end();
    }

    LoomId Presenter::FirstInView() const
    {
        LoomId covered = 0;
        for (size_t i = 0; m_update && i < m_update->item_count; ++i)
        {
            auto const& item = m_update->items[i];
            LoomPoint corners[4]{};
            if (!(item.flags & LOOM_TAKES_FOCUS) || (item.flags & (LOOM_IS_LEAVING | LOOM_IS_DISABLED)) ||
                !loom_view_corners(m_view, Now(), item.id, corners))
            {
                continue;
            }
            auto [left, right] = std::minmax({ corners[0].x, corners[1].x, corners[2].x, corners[3].x });
            auto [top, bottom] = std::minmax({ corners[0].y, corners[1].y, corners[2].y, corners[3].y });
            if (left < -0.5 || top < -0.5 || right > m_width + 0.5 || bottom > m_height + 0.5)
            {
                continue;
            }
            auto over = loom_view_at(m_view, Now(), { (left + right) / 2, std::min(top + 1, bottom) });
            if (std::any_of(m_update->items + i, m_update->items + item.end, [&](auto const& inside) { return inside.id == over; }))
            {
                return item.id;
            }
            covered = covered ? covered : item.id;
        }
        return covered;
    }

    bool Presenter::DrawFirst()
    {
        if (m_drawn || m_busy || m_failed || m_width == 0 || m_height == 0)
        {
            return true;
        }
        return !Update() || (Events() && IsHeld());
    }

    bool Presenter::IsHeld() const
    {
        return m_keys.FocusState() != FocusState::Unfocused;
    }

    bool Presenter::IsUnderPopup() const
    {
        auto root = m_keys.XamlRoot();
        return root && VisualTreeHelper::GetOpenPopupsForXamlRoot(root).Size() != 0;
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
            Take();
        }
    }

    void Presenter::Choose(LoomId item)
    {
        auto const* control = m_renderer ? m_renderer->ControlOf(item) : nullptr;
        LoomPoint corners[4]{};
        if (!control || control->Kind() != LOOM_CONTROL_COMBO_BOX || !loom_view_corners(m_view, Now(), item, corners))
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
        std::vector<LoomNamedColor> colors(m_theme.theme.colors, m_theme.theme.colors + m_theme.theme.color_count);
        auto named = [&](std::string_view name) {
            return std::any_of(colors.begin(), colors.end(), [&](auto const& color) { return std::string_view(color.name.data, color.name.size) == name; });
        };
        if (!named("text"))
        {
            colors.push_back((m_dark ? PlainDark : PlainLight)[0]);
        }
        colors.push_back({ { "accent", 6 }, m_accent, nullptr });
        LoomTheme theme = m_theme.theme;
        theme.dark = m_dark;
        theme.colors = colors.data();
        theme.color_count = colors.size();
        theme.right_to_left = control->RightToLeft();
        if (!m_choices)
        {
            m_choices = std::make_unique<Choices>([this](LoomId chosen, int64_t index, bool focus) { Chosen(chosen, index, focus); });
        }
        m_choices->Open(Host(), theme, item, control->Titles(), std::lround(control->Value()), { left, top, right - left, bottom - top },
            m_keyboard->Showing());
    }

    void Presenter::Chosen(LoomId item, int64_t index, bool focus)
    {
        if (!m_view)
        {
            return;
        }
        if (focus)
        {
            Take();
        }
        if (index >= 0)
        {
            LoomValue value{};
            value.kind = LOOM_VALUE_INT;
            value.as.integer = index;
            loom_view_changed(m_view, Now(), item, &value, true);
            Wake();
        }
    }

    LoomPresenter* Presenter::Choosing() const
    {
        return m_choices ? m_choices->Shown() : nullptr;
    }

    void Presenter::Take()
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
            if (!m_view || !m_editing)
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
                loom_view_focus(m_view, Now(), LOOM_FOCUS_ITEM, m_editing, LOOM_NO_INDEX, nullptr);
                Plan();
            }
        });
        Host().Children().InsertAt(1, m_over);
        m_overlay = std::make_unique<Overlay>(m_over, *m_renderer);
        Fields::Calls calls;
        calls.changed = [this](LoomId item, std::string const& text, bool done) {
            LoomValue value{};
            value.kind = LOOM_VALUE_STRING;
            value.as.string = { text.data(), text.size() };
            loom_view_changed(m_view, Now(), item, &value, done);
            Wake();
        };
        calls.focused = [this](LoomId item, bool has) { Edits(item, has); };
        calls.yields = [this] {
            m_editing = 0;
            Take();
        };
        calls.wakes = [this] { Wake(); };
        m_fields = std::make_unique<Fields>(m_over, *m_overlay, *m_texts, std::move(calls));
        m_fields->Theme(m_dark, m_accent);
        if (m_owner.make)
        {
            Contents::Calls passed;
            passed.focused = [this](LoomId item, bool has) { Edits(item, has); };
            passed.yields = [this] {
                m_editing = 0;
                Take();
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

    void Presenter::Edits(LoomId item, bool has)
    {
        if (has)
        {
            m_editing = item;
            loom_view_focus(m_view, Now(), LOOM_FOCUS_ITEM, item, LOOM_NO_INDEX, nullptr);
            m_speech->Editing(item);
        }
        else if (m_editing == item)
        {
            auto root = Host().XamlRoot();
            auto now = root ? FocusManager::GetFocusedElement(root) : nullptr;
            if (now && (m_fields->Owns(now) || (m_contents && m_contents->Owns(now))))
            {
                return;
            }
            m_editing = 0;
            loom_view_focus(m_view, Now(), LOOM_FOCUS_NONE, 0, LOOM_NO_INDEX, nullptr);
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

    void Presenter::Tip(LoomUpdate const& update)
    {
        std::string_view text(update.tooltip.data, update.tooltip.size);
        if (update.tooltip_item == m_tip_item && text == m_tip_text)
        {
            return;
        }
        HideTip();
        m_tip_item = update.tooltip_item;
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
        if (!loom_view_corners(m_view, now, m_tip_item, corners))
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
