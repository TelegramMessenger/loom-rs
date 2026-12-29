#pragma once

#include "ContextPart.h"
#include "Devices.h"
#include "Materials.h"
#include "Places.h"
#include "Surroundings.h"
#include "WindowRenderer.h"

#include <cmath>
#include <memory>
#include <optional>
#include <vector>

namespace loom
{
    class WindowPart : public std::enable_shared_from_this<WindowPart>
    {
    public:
        WindowPart(std::shared_ptr<ContextPart> context, LoomRootSettings const& settings);
        ~WindowPart();

        WindowPart(WindowPart const&) = delete;
        WindowPart& operator=(WindowPart const&) = delete;

        static void LetGo(std::shared_ptr<WindowPart> window);

        LoomStatus Root();
        LoomStatus Begin(winrt::UIComposition::Compositor const& compositor, double scale);
        void End();
        LoomStatus Theme(LoomEnvironment const& environment, std::vector<OwnedMaterial> materials);
        LoomStatus Values(LoomField const* fields, size_t count);
        LoomStatus Surround();
        LoomStatus Surround(LoomEnvironment const& environment);
        bool Has(LoomEnvironment const& environment) const;
        bool IsOnlyFor(Presenter const* page) const;
        void Add(Presenter& page);
        void Remove(Presenter& page);

        Surroundings const* Themed() const
        {
            return m_theme ? &m_theme->now : nullptr;
        }

        Surroundings Around() const;

        std::vector<OwnedMaterial> const& Materials() const
        {
            return m_materials;
        }

        LoomRoot Id() const
        {
            return m_root;
        }

        ContextPart& Context() const
        {
            return *m_context;
        }

        WindowRenderer& Renderer() const
        {
            return *m_renderer;
        }

        Devices& Device() const
        {
            return *m_devices;
        }

        double Scale() const
        {
            return m_scale;
        }

        double Hold() const;

        bool Speaks() const
        {
            return m_settings.screen_reader;
        }

        bool Speak(Presenter const& asks);
        bool Rescale(double scale);
        void Limit(LoomPoint room);
        void Enlarged();
        void Renewed();

        void Dirty()
        {
            m_dirty = true;
        }

        bool IsDirty() const
        {
            return m_dirty;
        }

        void Wake();
        void Laid();
        void Present(bool isPresent);
        void Follow(winrt::UIXaml::XamlRoot const& root);
        void Leaves(LoomRect const& place);
        bool Crosses(Presenter& page);
        void Plan();
        void Rest();
        bool Update();

    private:
        template <typename Body> void Walk(Body const& body);
        void Settle();
        void Renew();
        void Retheme();
        LoomStatus Revalue();
        LoomStatus Give(LoomEnvironment const& environment);
        void Unfollow();
        void Activated();
        bool Plays() const;
        void Raise();
        void Miss();
        void Stop();
        void Frame();
        void Fail(LoomStatus status);

        std::shared_ptr<ContextPart> m_context;
        LoomRoot m_root = 0;
        LoomRootSettings m_settings;
        std::unique_ptr<OwnedSurroundings> m_theme;
        std::vector<OwnedMaterial> m_materials;
        std::unique_ptr<OwnedSurroundings> m_surroundings;
        OwnedValues m_values;
        std::optional<OwnedValues> m_next_values;
        bool m_speaks;
        static constexpr int MostLaid = 8;

        LoomPoint m_given;
        LoomPoint m_largest;
        double m_scale = 1;
        int m_laid = 0;
        bool m_due = false;
        LoomFrame const* m_frame = nullptr;
        std::shared_ptr<Devices> m_devices;
        std::unique_ptr<WindowRenderer> m_renderer;
        std::vector<Presenter*> m_pages;
        int m_walks = 0;

        struct Crossing
        {
            Presenter* page;
            Clipper clipper;
        };

        std::vector<LoomRect> m_left;
        std::vector<Crossing> m_crossings;
        bool m_leaves = false;

        int m_present = 0;
        winrt::Microsoft::UI::WindowId m_followed{};
        winrt::UIInput::InputActivationListener m_activation{ nullptr };
        winrt::event_token m_activations{};

        winrt::UIXaml::DispatcherTimer m_timer{ nullptr };
        winrt::event_token m_frames{};
        bool m_renders = false;
        bool m_updates = false;
        bool m_dirty = false;
        bool m_repaints = false;
        double m_next = INFINITY;
    };
}
