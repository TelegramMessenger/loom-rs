#pragma once

#include "loom.h"

#include <cstddef>
#include <cstdint>
#include <utility>

namespace loom
{
    class EngineView
    {
    public:
        EngineView() = default;

        explicit EngineView(LoomView* view) : m_view(view)
        {
        }

        explicit operator bool() const
        {
            return m_view != nullptr;
        }

        LoomView* Raw() const
        {
            return m_view;
        }

        LoomStatus Create(LoomPage* page, LoomApp const& app)
        {
            return Made(loom_view_create(LOOM_INTERFACE, page, &app, &m_view));
        }

        LoomStatus CreateSaved(LoomString json, LoomApp const& app)
        {
            return Made(loom_saved_open(LOOM_INTERFACE, json, &app, &m_view));
        }

        void Free()
        {
            loom_view_free(std::exchange(m_view, nullptr));
        }

        LoomStatus Theme(LoomTheme const& theme) const
        {
            return loom_view_theme(m_view, &theme);
        }

        LoomStatus Resize(double width, double height, double scale) const
        {
            return loom_view_resize(m_view, width, height, scale);
        }

        LoomStatus Update(double now, double utc, LoomUpdate const*& update) const
        {
            return loom_view_update(m_view, now, utc, &update);
        }

        bool NextSaved() const
        {
            return loom_saved_next(m_view);
        }

        LoomEvent const* NextEvent() const
        {
            return loom_view_next_event(m_view);
        }

        LoomStatus Set(double now, LoomString name, LoomValue const& value) const
        {
            return loom_view_set(m_view, now, name, &value);
        }

        LoomStatus Send(double now, LoomString event, LoomValue const* arguments, size_t count) const
        {
            return loom_view_send(m_view, now, event, arguments, count);
        }

        LoomStatus Pointer(LoomPointer const& pointer, LoomPointerResult& result) const
        {
            return loom_view_pointer(m_view, &pointer, &result);
        }

        LoomStatus Key(LoomKey const& key, LoomKeyResult& result) const
        {
            return loom_view_key(m_view, &key, &result);
        }

        LoomStatus Focus(double now, LoomFocus focus, LoomId item = 0, uint32_t part = LOOM_NO_INDEX, LoomId* focused = nullptr) const
        {
            return loom_view_focus(m_view, now, focus, item, part, focused);
        }

        LoomStatus Scrolled(double now, LoomId list, double at, double rest) const
        {
            return loom_view_scrolled(m_view, now, list, at, rest);
        }

        LoomStatus Changed(double now, LoomId item, LoomValue const& value, bool done) const
        {
            return loom_view_changed(m_view, now, item, &value, done);
        }

        LoomStatus Do(double now, LoomId item, uint32_t part, LoomSpokenAction action, uint32_t index) const
        {
            return loom_view_do(m_view, now, item, part, action, index);
        }

        LoomId At(double now, LoomPoint point) const
        {
            return loom_view_at(m_view, now, point);
        }

        bool Corners(double now, LoomId item, LoomPoint (&corners)[4]) const
        {
            return loom_view_corners(m_view, now, item, corners);
        }

    private:
        LoomStatus Made(LoomStatus status)
        {
            if (status != LOOM_OK)
            {
                m_view = nullptr;
            }
            return status;
        }

        LoomView* m_view = nullptr;
    };
}
