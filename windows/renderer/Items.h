#pragma once

#include "loom.h"

#include <cstddef>
#include <cstdint>

namespace loom
{
    class Items
    {
    public:
        explicit Items(LoomUpdate const& update) : m_items(update.items), m_count(update.item_count)
        {
        }

        explicit Items(LoomUpdate const* update) : m_items(update ? update->items : nullptr), m_count(update ? update->item_count : 0)
        {
        }

        size_t Count() const
        {
            return m_count;
        }

        LoomItem const& operator[](size_t index) const
        {
            return m_items[index];
        }

        uint32_t Parent(uint32_t index) const
        {
            return m_items[index].parent;
        }

        uint32_t End(uint32_t index) const
        {
            return m_items[index].end;
        }

        LoomItem const& About(LoomChange const& change) const
        {
            return m_items[change.index];
        }

    private:
        LoomItem const* m_items;
        size_t m_count;
    };
}
