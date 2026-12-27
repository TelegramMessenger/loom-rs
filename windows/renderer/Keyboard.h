#pragma once

#include "EngineView.h"
#include "Renderer.h"
#include "loom.h"

#include <windows.h>

#include <cstdint>
#include <string>
#include <utility>
#include <vector>

namespace loom
{
    struct KeyPress
    {
        uint32_t key = 0;
        uint32_t scan = 0;
        bool extended = false;
        bool down = false;
        bool repeats = false;
        LoomModifiers modifiers = 0;
        double time = 0;
        LoomId field = 0;
        bool sends = false;
    };

    std::string NameOfKey(KeyPress const& press, HKL layout);

    class Keyboard
    {
    public:
        Keyboard(EngineView view, Renderer& renderer, RingLook const& look = {});

        void Look(RingLook const& look);
        bool Enter(LoomFocus from, double now, LoomId item = 0);
        void Have(bool has, double now);
        void Shows(bool shows);
        LoomKeyResult Press(KeyPress const& press, HKL layout);

        bool Has() const
        {
            return m_has;
        }

        bool Showing() const
        {
            return m_shows;
        }

        LoomStatus Status() const
        {
            return m_status;
        }

    private:
        LoomKeyResult Send(std::string const& name, KeyPress const& press);
        void Ring();

        EngineView m_view;
        Renderer& m_renderer;
        RingLook m_look;
        bool m_has = false;
        bool m_shows = true;
        LoomStatus m_status = LOOM_OK;
        std::vector<std::pair<uint32_t, std::string>> m_down;
    };
}
