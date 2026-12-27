#pragma once

#include "Engine.h"
#include "loom.h"

#include <cstddef>
#include <cstdint>

namespace loom
{
    class Items
    {
    public:
        explicit Items(PortUpdate const& update) : m_places(update.frame.places), m_count(update.frame.place_count)
        {
        }

        explicit Items(PortUpdate const* update) : m_places(update ? update->frame.places : nullptr), m_count(update ? update->frame.place_count : 0)
        {
        }

        size_t Count() const
        {
            return m_count;
        }

        LoomItem const& operator[](size_t index) const
        {
            return *m_places[index].item;
        }

        uint32_t Parent(uint32_t index) const
        {
            return m_places[index].parent;
        }

        uint32_t End(uint32_t index) const
        {
            return m_places[index].end;
        }

        LoomItem const& About(LoomChange const& change) const
        {
            return *m_places[change.index].item;
        }

    private:
        LoomPlace const* m_places;
        size_t m_count;
    };
}
