#pragma once

#include "loom.h"

#include <cstddef>
#include <cstdint>
#include <limits>
#include <utility>

namespace loom
{
    struct PortUpdate
    {
        LoomPortFrame frame{};
        LoomPortUpdate changed{};
        double next = std::numeric_limits<double>::infinity();

        void Settle()
        {
            changed.changes = nullptr;
            changed.change_count = 0;
            changed.removed = nullptr;
            changed.removed_count = 0;
            changed.spoken_changes = nullptr;
            changed.spoken_change_count = 0;
            changed.spoken_removed = nullptr;
            changed.spoken_removed_count = 0;
        }
    };

    class EnginePort
    {
    public:
        EnginePort() = default;

        EnginePort(LoomContext* context, LoomPort port) : m_context(context), m_port(port)
        {
        }

        explicit operator bool() const
        {
            return m_port != 0;
        }

        LoomPort Id() const
        {
            return m_port;
        }

        LoomStatus Resize(double width, double height) const
        {
            return loom_port_resize(m_context, m_port, width, height);
        }

        LoomStatus Largest(LoomPoint size) const
        {
            return loom_port_largest(m_context, m_port, size.x, size.y);
        }

        LoomStatus Measure(double now, double utc, LoomPoint& size) const
        {
            return loom_port_measure(m_context, m_port, now, utc, &size);
        }

        LoomStatus Show(bool shown) const
        {
            return loom_port_show(m_context, m_port, shown);
        }

        LoomStatus Environment(LoomEnvironment const& environment) const
        {
            return loom_port_environment(m_context, m_port, &environment);
        }

        LoomStatus Set(double now, LoomString name, LoomValue const& value) const
        {
            return loom_port_set(m_context, m_port, now, name, &value);
        }

        LoomStatus Send(double now, LoomString event, LoomValue const* arguments, size_t count) const
        {
            return loom_port_send(m_context, m_port, now, event, arguments, count);
        }

        LoomStatus Pointer(LoomPointer const& pointer, LoomPointerResult& result) const
        {
            return loom_port_pointer(m_context, m_port, &pointer, &result);
        }

        LoomStatus Key(LoomKey const& key, LoomKeyResult& result) const
        {
            return loom_port_key(m_context, m_port, &key, &result);
        }

        LoomStatus Focus(double now, LoomFocus focus, LoomId item = 0, uint32_t part = LOOM_NO_INDEX, LoomId* focused = nullptr) const
        {
            return loom_port_focus(m_context, m_port, now, focus, item, part, focused);
        }

        LoomStatus Scrolled(double now, LoomId list, double at, double rest) const
        {
            return loom_port_scrolled(m_context, m_port, now, list, at, rest);
        }

        LoomStatus Changed(double now, LoomId item, LoomValue const& value, bool done) const
        {
            return loom_port_changed(m_context, m_port, now, item, &value, done);
        }

        LoomStatus Do(double now, LoomId item, uint32_t part, LoomSpokenAction action, uint32_t index) const
        {
            return loom_port_do(m_context, m_port, now, item, part, action, index);
        }

        LoomId At(double now, LoomPoint point) const
        {
            return loom_port_at(m_context, m_port, now, point);
        }

        bool Corners(double now, LoomId item, LoomPoint (&corners)[4]) const
        {
            return loom_port_corners(m_context, m_port, now, item, corners);
        }

    private:
        LoomContext* m_context = nullptr;
        LoomPort m_port = 0;
    };

    class Engine
    {
    public:
        Engine() = default;

        ~Engine()
        {
            Free();
        }

        Engine(Engine const&) = delete;
        Engine& operator=(Engine const&) = delete;

        explicit operator bool() const
        {
            return m_port != 0;
        }

        LoomContext* Context() const
        {
            return m_context;
        }

        LoomRoot Root() const
        {
            return m_root;
        }

        LoomPort PortId() const
        {
            return m_port;
        }

        EnginePort Port() const
        {
            return { m_context, m_port };
        }

        LoomStatus Create(LoomPage const* page, LoomApp const& app, LoomEnvironment const& environment, LoomRootSettings const& settings)
        {
            Free();
            m_settings = settings;
            auto status = loom_context_create(LOOM_INTERFACE, &app, &m_context);
            if (status == LOOM_OK)
            {
                status = Environment(environment);
            }
            if (status == LOOM_OK)
            {
                status = loom_root_create(m_context, &m_settings, &m_root);
            }
            return status == LOOM_OK ? loom_port_create(m_context, m_root, page, 0, &m_port) : status;
        }

        void Free()
        {
            LetGo();
            m_event = nullptr;
            m_update = {};
            m_root = 0;
            m_port = 0;
            if (m_context)
            {
                loom_context_free(std::exchange(m_context, nullptr));
            }
        }

        LoomStatus Environment(LoomEnvironment const& environment) const
        {
            return loom_context_environment(m_context, &environment);
        }

        LoomStatus Settings(LoomRootSettings const& settings)
        {
            auto scale = m_settings.scale;
            m_settings = settings;
            m_settings.scale = scale;
            return loom_root_settings(m_context, m_root, &m_settings);
        }

        LoomStatus Resize(double width, double height, double scale)
        {
            if (scale != m_settings.scale)
            {
                m_settings.scale = scale;
                if (auto status = loom_root_settings(m_context, m_root, &m_settings); status != LOOM_OK)
                {
                    return status;
                }
            }
            return loom_port_resize(m_context, m_port, width, height);
        }

        LoomStatus Update(double now, double utc, PortUpdate const*& update)
        {
            update = nullptr;
            LetGo();
            m_update.frame = {};
            LoomUpdate const* made = nullptr;
            if (auto status = loom_root_update(m_context, m_root, now, utc, &made); status != LOOM_OK)
            {
                return status;
            }
            m_frame = made->frame;
            m_update.frame = m_frame->ports[0];
            m_update.next = made->next;
            if (made->port_count)
            {
                m_update.changed = made->ports[0];
            }
            else
            {
                m_update.Settle();
            }
            if (m_update.frame.state != LOOM_PORT_READY)
            {
                return m_update.frame.state == LOOM_PORT_WAITS ? LOOM_NOT_READY : LOOM_FAILED;
            }
            update = &m_update;
            return LOOM_OK;
        }

        LoomString WhyNoUpdate() const
        {
            return m_update.frame.state == LOOM_PORT_READY ? loom_error() : m_update.frame.why;
        }

        LoomEvent const* NextEvent()
        {
            if (m_event)
            {
                loom_event_free(m_context, std::exchange(m_event, nullptr));
            }
            m_event = loom_context_next_event(m_context);
            return m_event;
        }

    private:
        void LetGo()
        {
            loom_frame_free(std::exchange(m_frame, nullptr));
        }

        LoomContext* m_context = nullptr;
        LoomRoot m_root = 0;
        LoomPort m_port = 0;
        LoomRootSettings m_settings{};
        LoomFrame const* m_frame = nullptr;
        LoomEvent const* m_event = nullptr;
        PortUpdate m_update;
    };
}
