#pragma once

#include "XamlFlavor.h"

#include "Choices.h"
#include "Devices.h"
#include "Engine.h"
#include "Fields.h"
#include "Items.h"
#include "Keyboard.h"
#include "Materials.h"
#include "Overlay.h"
#include "Pointer.h"
#include "Renderer.h"
#include "Speech.h"
#include "Text.h"
#include "loom_presenter.h"

#include <cmath>
#include <deque>
#include <memory>
#include <string>
#include <vector>

namespace loom
{
    struct Surroundings
    {
        LoomEnvironment environment{};
        LoomRootSettings settings{};

        bool Has(LoomEnvironmentParts part) const
        {
            return environment.parts & part;
        }
    };

    struct OwnedSurroundings
    {
        std::deque<std::string> strings;
        std::vector<LoomNamedColor> colors;
        std::deque<LoomEdgeGradient> gradients;
        std::deque<std::vector<LoomStop>> stops;
        std::vector<LoomNamedFont> fonts;
        Surroundings now;

        void Set(LoomEnvironment const& environment, LoomRootSettings const& settings);

    private:
        LoomString Own(LoomString text);
    };

    struct OwnedMaterial
    {
        std::string name;
        MaterialLook look;
    };

    class Presenter
    {
        friend class Speech;

    public:
        explicit Presenter(winrt::UIControls::Panel const& host);
        ~Presenter();

        Presenter(Presenter const&) = delete;
        Presenter& operator=(Presenter const&) = delete;

        void Begin();
        LoomStatus Open(LoomPage const* page, LoomApp const& app, LoomPresenterApp const& owner);
        LoomStatus Environment(LoomEnvironment const& environment, LoomRootSettings const& settings);
        LoomStatus Materials(LoomPresenterMaterial const* materials, size_t count);
        void Refresh();
        void Close();

        Engine const& Shown() const
        {
            return m_engine;
        }

        winrt::UIPeers::AutomationPeer Peer();
        size_t Spoken(LoomSpoken const*& spoken, LoomId& focused, uint32_t& focused_part) const;
        LoomPointerFlags Pretend(LoomPointerKind kind, LoomPointerAction action, LoomButton button, LoomModifiers modifiers, LoomPoint at, LoomPoint wheel, bool handled);
        LoomPresenter* Choosing() const;

        winrt::UIComposition::CompositionPropertySet const& Scroll() const;
        double Scrolled() const;
        void ScrollTo(double position);
        void Ring(bool shows);

        winrt::Windows::Foundation::Size Measure(winrt::Windows::Foundation::Size available);
        winrt::Windows::Foundation::Size Arrange(winrt::Windows::Foundation::Size size);

    private:
        winrt::UIControls::Panel Host() const;
        LoomApp Wrapped();
        Images ImagesOf();
        std::shared_ptr<Bitmap const> GlyphOf(std::string const& name);
        Surroundings SurroundingsNow(bool reader) const;
        void Dress(Surroundings const& around);
        LoomStatus Surround();
        MaterialTable MaterialsNow();
        void DrawMaterials();
        void WatchEffects();
        void EffectsChanged();
        double ScaleNow() const;
        void Resize(double width, double height, double scale);
        void Entered();
        void Left();
        void Release();
        void Rooted();

        void Wake();
        void Plan();
        void Stop();
        void Frame();
        bool Update();
        void Tell(LoomStatus status);
        void Ran(LoomStatus status);
        bool Events();
        bool Hear(double now);
        bool Restore();
        void Track(LoomItem const* list);
        void Reach(PortUpdate const& update);

        LoomPointer PointerOf(winrt::UIInput::PointerPoint const& point) const;
        void Pointed(winrt::UIXamlInput::PointerRoutedEventArgs const& args);
        void Act(LoomPointer& pointer, bool down, bool up);
        LoomPointerFlags Point(LoomPointer pointer, bool ours, Redirect const& redirect);
        void Away(winrt::UIXamlInput::PointerRoutedEventArgs const& args, LoomPointerAction action);
        void Leave(LoomPointer pointer, LoomPointerAction action);
        KeyPress PressOf(winrt::UIXamlInput::KeyRoutedEventArgs const& args, bool down) const;
        void Pressed(winrt::UIXamlInput::KeyRoutedEventArgs const& args, bool down);
        void Typing(winrt::UIXamlInput::KeyRoutedEventArgs const& args, bool down);
        void Arriving(winrt::UIXamlInput::GettingFocusEventArgs const& args);
        void Hold(bool has);
        bool Arrive();
        bool Stays(LoomId list) const;
        LoomId FirstInView() const;
        bool DrawFirst();
        bool IsHeld() const;
        bool IsUnderPopup() const;
        void Focus(LoomId item);
        void Take();
        void Guests();
        void Watch();
        void Sparkle(bool shown);
        void Choose(LoomId item);
        void Chosen(LoomId item, int64_t index, bool focus);
        void Edits(LoomId item, bool has);
        void Cursor(LoomCursor cursor);

        void Tip(PortUpdate const& update);
        void ShowTip(double now);
        void HideTip();

        void* m_host;
        winrt::UIControls::Border m_page{ nullptr };
        winrt::UIControls::Canvas m_over{ nullptr };
        winrt::UIControls::UserControl m_keys{ nullptr };
        winrt::UIXaml::UIElement::GotFocus_revoker m_got;
        winrt::UIXaml::UIElement::LostFocus_revoker m_lost;
        winrt::UIXaml::UIElement::BringIntoViewRequested_revoker m_shown;
        winrt::UIComposition::ContainerVisual m_root{ nullptr };
        winrt::UIXaml::DispatcherTimer m_timer{ nullptr };
        winrt::UIXaml::DispatcherTimer m_dust{ nullptr };
        winrt::Windows::UI::ViewManagement::UISettings m_settings;
        winrt::Windows::UI::ViewManagement::UISettings::TextScaleFactorChanged_revoker m_text_changes;
        winrt::UIXaml::XamlRoot m_rooted{ nullptr };
        winrt::event_token m_root_changes{};
        winrt::event_token m_frames{};
        bool m_renders = false;
        bool m_loaded = false;

        LoomApp m_app{};
        LoomPresenterApp m_owner{};
        std::unordered_map<std::string, std::shared_ptr<Bitmap const>> m_glyphs;
        OwnedSurroundings m_surroundings;
        bool m_themed = false;
        std::vector<OwnedMaterial> m_materials;
        EffectsPolicy m_policy;
        bool m_effects = false;
        bool m_materials_due = false;
        PortUpdate const* m_update = nullptr;
        uint64_t m_opened = 0;

        std::shared_ptr<Speech> m_speech;
        std::shared_ptr<Devices> m_devices;
        std::unique_ptr<Texts> m_texts;
        Engine m_engine;
        std::unique_ptr<WindowRenderer> m_window;
        std::unique_ptr<Renderer> m_renderer;
        std::unique_ptr<Pointers> m_pointers;
        std::unique_ptr<Keyboard> m_keyboard;
        std::unique_ptr<Overlay> m_overlay;
        std::unique_ptr<Contents> m_contents;
        std::unique_ptr<Fields> m_fields;
        std::unique_ptr<Choices> m_choices;
        std::vector<uint32_t> m_guests;
        LoomId m_editing = 0;
        bool m_backwards = false;
        bool m_dark = false;
        LoomColor m_accent = 0;

        winrt::UIComposition::CompositionPropertySet m_scroll{ nullptr };
        winrt::UIComposition::ContainerVisual m_tracked{ nullptr };
        LoomId m_list = 0;
        double m_list_start = 0;
        double m_restore = NAN;

        bool m_drawn = false;
        bool m_takes = false;
        bool m_focused = false;
        bool m_touched = false;
        bool m_rings = true;
        bool m_dirty = false;
        bool m_failed = false;
        std::string m_told;
        bool m_busy = false;
        bool m_updates = false;
        double m_next = INFINITY;
        double m_hold = INFINITY;
        double m_width = 0;
        double m_height = 0;
        double m_scale = 0;
        bool m_fits_across = false;
        bool m_fits_down = false;
        LoomPoint m_natural{};
        uint32_t m_held = 0;
        LoomFocus m_enters = LOOM_FOCUS_NONE;
        bool m_arrives = false;
        bool m_arrived = false;
        bool m_stays = false;
        bool m_taking = false;
        LoomId m_opens = 0;
        LoomCursor m_cursor = LOOM_CURSOR_ARROW;

        winrt::UIControls::ToolTip m_tip{ nullptr };
        LoomId m_tip_item = 0;
        std::string m_tip_text;
        double m_tip_due = INFINITY;
    };
}
