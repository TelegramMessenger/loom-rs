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
#include "Places.h"
#include "Pointer.h"
#include "Renderer.h"
#include "Speech.h"
#include "Text.h"
#include "WindowPart.h"
#include "loom_presenter.h"

#include <cmath>
#include <deque>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <vector>

namespace loom
{
    class Presenter
    {
        friend class ContextPart;
        friend class Speech;
        friend class WindowPart;

    public:
        Presenter(winrt::UIControls::Panel const& host, std::shared_ptr<WindowPart> window);
        ~Presenter();

        Presenter(Presenter const&) = delete;
        Presenter& operator=(Presenter const&) = delete;

        void Begin();
        LoomStatus Open(LoomPage const* page, uint64_t tag, LoomPresenterApp const& owner);
        LoomStatus Environment(LoomEnvironment const& environment);
        LoomStatus Materials(LoomPresenterMaterial const* materials, size_t count);
        void Refresh();
        void Close();

        EnginePort Shown() const
        {
            return m_engine;
        }

        WindowPart& Window() const
        {
            return *m_window.part;
        }

        winrt::UIPeers::AutomationPeer Peer();
        size_t Spoken(LoomSpoken const*& spoken, LoomId& focused, uint32_t& focused_part) const;
        LoomPointerFlags Pretend(LoomPointerKind kind, LoomPointerAction action, LoomButton button, LoomModifiers modifiers, LoomPoint at, LoomPoint wheel, bool handled);
        LoomPresenter* Choosing() const;

        winrt::UIComposition::CompositionPropertySet const& Scroll() const;
        double Scrolled() const;
        void ScrollTo(double position);
        LoomStatus Limit(LoomPoint largest);
        void Ring(bool shows);

        winrt::Windows::Foundation::Size Measure(winrt::Windows::Foundation::Size available);
        winrt::Windows::Foundation::Size Arrange(winrt::Windows::Foundation::Size size);

    private:
        winrt::UIControls::Panel Host() const;
        ContextPart& Context() const
        {
            return m_window.part->Context();
        }

        void Do(std::function<void(Presenter&)> call);

        bool Plays() const
        {
            return m_loaded && !m_failed;
        }

        bool Runs() const
        {
            return Plays() && m_width != 0 && m_height != 0;
        }

        bool Hears() const
        {
            return m_busy;
        }

        bool Makes() const
        {
            return m_owner.make != nullptr;
        }

        bool Works() const
        {
            return m_busy || Context().IsBusy();
        }

        bool MeasureField(LoomFieldItem const& field, double max_width, LoomTextSize& size);
        Surroundings SurroundingsNow() const;
        void Dress(Surroundings const& around);
        LoomStatus Surround();
        void Retheme();
        bool HasMaterials() const;
        void Enlarged();
        void Renewed();
        MaterialTable MaterialsNow();
        void DrawMaterials();
        void WatchEffects();
        void EffectsChanged();
        double ScaleNow() const;
        winrt::Windows::Foundation::Size RoomNow() const;
        void Limits();
        void Resize(double width, double height);
        LoomPoint Fit(double width, double height);
        void Follow();
        void Reveal();

        bool Follows() const
        {
            return bool(m_laid);
        }

        bool IsGone() const;
        bool Enters() const;
        std::optional<LoomRect> Place();
        void TrackPlace();
        void Flies(winrt::UIXaml::FrameworkElement const& over);
        void Lower();
        void Show();
        void Entered();
        void Left();
        void Release();
        void Rooted();

        void Dirty();
        void Wake();
        void Plan();
        bool Update();
        bool Before(double now);
        bool After();
        double Due() const;
        void Starts();
        void Takes(LoomPortFrame const* frame, double next);
        void Takes(LoomPortUpdate const& changed);
        void Applies();
        void Fails(LoomStatus status, LoomString why);
        void Tell(LoomStatus status, LoomString why);
        void Ran(LoomStatus status);
        bool Events();
        void Take(LoomEvent const& event);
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
        void Held(bool has);
        bool Arrive();
        bool Stays(LoomId list) const;
        LoomId FirstInView() const;
        bool PassOn(LoomFocus to);
        bool DrawFirst();
        bool IsHeld() const;
        bool Owns(winrt::Windows::Foundation::IInspectable const& element) const;
        bool HoldsGuest() const;
        bool IsUnderPopup() const;
        void Focus(LoomId item);
        void TakeKeys();
        void Guests();
        void Watch();
        void Sparkle(bool shown);
        void Choose(LoomId item);
        void Chosen(LoomId item, int64_t index, bool focus);
        void Edits(LoomId item, bool has);
        void Edited(LoomId item, bool has);
        void Type(LoomId item, std::string const& text, bool done);
        void Cursor(LoomCursor cursor);

        void Tip(PortUpdate const& update);
        void ShowTip(double now);
        void HideTip();

        struct WindowHold
        {
            std::shared_ptr<WindowPart> part;

            ~WindowHold()
            {
                WindowPart::LetGo(std::move(part));
            }
        };

        WindowHold m_window;
        void* m_host;
        winrt::UIControls::Border m_page{ nullptr };
        winrt::UIControls::Canvas m_over{ nullptr };
        winrt::UIControls::UserControl m_keys{ nullptr };
        winrt::UIXaml::UIElement::GotFocus_revoker m_got;
        winrt::UIXaml::UIElement::LostFocus_revoker m_lost;
        winrt::UIXaml::UIElement::BringIntoViewRequested_revoker m_shown;
        winrt::UIComposition::ContainerVisual m_root{ nullptr };
        winrt::UIXaml::DispatcherTimer m_dust{ nullptr };
        winrt::UIXaml::XamlRoot m_rooted{ nullptr };
        winrt::event_token m_root_changes{};
        bool m_loaded = false;
        bool m_present = false;
        std::optional<LoomRect> m_place;
        winrt::event_token m_moves{};
        Raised m_raised;
        double m_raised_until = -INFINITY;
        bool m_shows = true;

        LoomPresenterApp m_owner{};
        OwnedSurroundings m_surroundings;
        LoomEnvironment m_given{};
        bool m_themed = false;
        bool m_rethemed = false;
        bool m_differs = false;
        std::vector<OwnedMaterial> m_materials;
        EffectsPolicy m_policy;
        bool m_effects = false;
        bool m_materials_due = false;
        PortUpdate m_port;
        PortUpdate const* m_update = nullptr;
        uint64_t m_opened = 0;

        std::shared_ptr<Speech> m_speech;
        EnginePort m_engine;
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
        bool m_due = false;
        bool m_failed = false;
        std::string m_told;
        bool m_busy = false;
        double m_width = 0;
        double m_height = 0;
        bool m_fits_across = false;
        bool m_fits_down = false;
        struct Fitted
        {
            double width = NAN;
            double height = NAN;
            winrt::Windows::Foundation::Size room{};
            LoomPoint size{};
        };

        LoomPoint m_natural{};
        Fitted m_fit;
        LoomPoint m_largest{};
        winrt::event_token m_laid{};
        uint32_t m_held = 0;
        LoomFocus m_enters = LOOM_FOCUS_NONE;
        bool m_arrives = false;
        LoomFocus m_passes = LOOM_FOCUS_NONE;
        uint64_t m_passed = 0;
        LoomFocus m_strays = LOOM_FOCUS_NONE;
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
