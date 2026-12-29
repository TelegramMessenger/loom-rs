#pragma once

#include "XamlFlavor.h"

#include "Devices.h"
#include "Engine.h"
#include "Text.h"
#include "loom_presenter.h"

#include <winrt/Windows.System.Power.h>

#include <deque>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <unordered_map>
#include <vector>

namespace loom
{
    class Presenter;
    class WindowPart;

    class ContextPart : public std::enable_shared_from_this<ContextPart>
    {
    public:
        explicit ContextPart(LoomPresenterOwner const& owner);
        ~ContextPart();

        ContextPart(ContextPart const&) = delete;
        ContextPart& operator=(ContextPart const&) = delete;

        LoomStatus Surround(LoomPresenterSurroundings const& surroundings);
        LoomStatus Begin(LoomApp const& app, LoomPresenterAssets const& assets);
        void AskForGraphics(void* (*graphics)(void* context, void* compositor));

        std::shared_ptr<Devices::Given> const& Graphics() const
        {
            return m_graphics;
        }

        LoomContext* Handle() const
        {
            return m_context;
        }

        Texts& Words() const
        {
            return *m_texts;
        }

        winrt::Windows::UI::ViewManagement::UISettings const& Settings() const
        {
            return m_settings;
        }

        std::shared_ptr<Bitmap const> GlyphOf(std::string const& name);
        Images ImagesOf();

        bool Refuses(LoomPort port = 0) const;

        bool Draws() const
        {
            return m_applies > 0;
        }

        bool IsBusy() const
        {
            return m_phase != Phase::Idle || Draws();
        }

        bool Waits() const
        {
            return !m_kept.empty();
        }

        void Later(LoomPort port, std::function<void()> call);
        bool Ready(LoomPort port);
        void Settle();
        bool Events();

        void Add(WindowPart& window);
        void Remove(WindowPart& window);
        void Opening();
        void Add(Presenter& page, LoomPort port);
        void Remove(LoomPort port);
        Presenter* PageOf(LoomPort port) const;
        bool PlaceOf(LoomRoot root, LoomPort port, LoomPoint& at) const;

        class Applying
        {
        public:
            explicit Applying(ContextPart& part);
            ~Applying();

            Applying(Applying const&) = delete;
            Applying& operator=(Applying const&) = delete;

        private:
            ContextPart& m_part;
        };

    private:
        enum class Phase
        {
            Idle,
            Working,
            Measuring,
        };

        class Inside
        {
        public:
            Inside(ContextPart& part, Phase phase, LoomPort asks = 0);
            ~Inside();

            Inside(Inside const&) = delete;
            Inside& operator=(Inside const&) = delete;

        private:
            ContextPart& m_part;
            Phase m_before;
            LoomPort m_asks;
        };

        struct Kept
        {
            LoomPort port = 0;
            std::function<void()> call;
        };

        struct Told
        {
            uint64_t assets = 0;
            LoomPresenterChoice power_saving = LOOM_PRESENTER_FOLLOWS;

            bool operator==(Told const& other) const = default;
        };

        struct Known
        {
            uint64_t assets = 0;
            bool power_saving = false;
            bool high_contrast = false;

            bool operator==(Known const& other) const = default;
        };

        LoomApp Wrapped();
        void Watch();
        void Changed();
        Known KnownNow() const;
        bool Measure(LoomCaller const& caller, LoomMeasure const& what, LoomTextSize& size);
        void Enlarge();
        LoomStatus Surround();
        void Arrange();

        LoomPresenterOwner m_owner;
        std::shared_ptr<Devices::Given> m_graphics;
        LoomContext* m_context = nullptr;
        LoomApp m_app{};
        LoomPresenterAssets m_assets{};
        Fonts m_fonts;
        std::unique_ptr<Texts> m_texts;
        Told m_told;
        std::optional<Known> m_known;
        std::unordered_map<std::string, std::shared_ptr<Bitmap const>> m_glyphs;
        winrt::Windows::UI::ViewManagement::UISettings m_settings;
        winrt::Windows::UI::ViewManagement::UISettings::TextScaleFactorChanged_revoker m_text_changes;
        winrt::Windows::UI::ViewManagement::UISettings::ColorValuesChanged_revoker m_color_changes;
        winrt::Windows::System::Power::PowerManager::EnergySaverStatusChanged_revoker m_power_changes;
        winrt::UIDispatching::DispatcherQueue m_queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread();

        std::vector<WindowPart*> m_windows;
        std::unordered_map<LoomPort, Presenter*> m_pages;
        std::optional<LoomRect> m_freed;
        Phase m_phase = Phase::Idle;
        std::vector<LoomPort> m_asking;
        int m_applies = 0;
        std::deque<Kept> m_kept;
        bool m_settles = false;
        bool m_posted = false;
        std::deque<LoomEvent const*> m_events;
    };
}
