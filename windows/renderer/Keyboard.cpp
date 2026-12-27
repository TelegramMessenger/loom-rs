#include <windows.h>
#include <unknwn.h>

#include "Keyboard.h"

#include <algorithm>
#include <iterator>
#include <string_view>
#include <utility>

namespace loom
{
    namespace
    {
        constexpr UINT KeepState = 4;

        char const* Named(uint32_t key)
        {
            switch (key)
            {
            case VK_RETURN:
                return "return";
            case VK_SPACE:
                return "space";
            case VK_TAB:
                return "tab";
            case VK_ESCAPE:
                return "escape";
            case VK_LEFT:
                return "left";
            case VK_RIGHT:
                return "right";
            case VK_UP:
                return "up";
            case VK_DOWN:
                return "down";
            case VK_PRIOR:
                return "pageUp";
            case VK_NEXT:
                return "pageDown";
            case VK_HOME:
                return "home";
            case VK_END:
                return "end";
            case VK_INSERT:
                return "insert";
            case VK_BACK:
                return "delete";
            case VK_DELETE:
                return "forwardDelete";
            case VK_APPS:
                return "menu";
            default:
                return nullptr;
            }
        }

        bool Untyped(uint32_t key)
        {
            return key < VK_SPACE || (key >= VK_F1 && key <= VK_F24) || (key >= VK_LSHIFT && key <= VK_RMENU) || key == VK_LWIN || key == VK_RWIN ||
                key == VK_SLEEP || key == VK_NUMLOCK || key == VK_SCROLL || (key >= VK_BROWSER_BACK && key <= VK_LAUNCH_APP2) ||
                key == VK_PROCESSKEY || key == VK_PACKET || (key > VK_SPACE && key < '0');
        }

        wchar_t Latin(uint32_t scan, bool shift)
        {
            struct Row
            {
                uint32_t first;
                std::wstring_view plain;
                std::wstring_view raised;
            };
            static constexpr Row rows[] = {
                { 0x02, L"1234567890-=", L"!@#$%^&*()_+" },
                { 0x10, L"qwertyuiop[]", L"qwertyuiop{}" },
                { 0x1e, L"asdfghjkl;'`", L"asdfghjkl:\"~" },
                { 0x2b, L"\\zxcvbnm,./", L"|zxcvbnm<>?" },
            };
            for (auto const& row : rows)
            {
                if (scan >= row.first && scan < row.first + row.plain.size())
                {
                    return (shift ? row.raised : row.plain)[scan - row.first];
                }
            }
            return L'\0';
        }

        bool IsLetter(wchar_t c)
        {
            WORD type = 0;
            return GetStringTypeW(CT_CTYPE1, &c, 1, &type) && (type & C1_ALPHA);
        }

        bool IsLatin(wchar_t c)
        {
            return c < 0x250 || (c >= 0x1e00 && c < 0x1f00);
        }

        wchar_t Lower(wchar_t c)
        {
            return wchar_t(reinterpret_cast<uintptr_t>(CharLowerW(reinterpret_cast<LPWSTR>(uintptr_t(c)))));
        }

        std::wstring Typed(KeyPress const& press, HKL layout, bool shift, bool graph)
        {
            BYTE state[256]{};
            state[VK_SHIFT] = shift ? 0x80 : 0;
            state[VK_CONTROL] = state[VK_MENU] = graph ? 0x80 : 0;
            wchar_t text[8]{};
            int length = ToUnicodeEx(press.key, press.scan, state, text, int(std::size(text)), KeepState, layout);
            if (length < 0)
            {
                length = text[0] ? 1 : 0;
            }
            if (length == 0 || text[0] < L' ' || text[0] == 0x7f)
            {
                return {};
            }
            return std::wstring(text, size_t(length));
        }

        std::string Narrow(std::wstring const& text)
        {
            char buffer[32]{};
            int length = WideCharToMultiByte(CP_UTF8, 0, text.data(), int(text.size()), buffer, int(std::size(buffer)), nullptr, nullptr);
            return std::string(buffer, size_t(std::max(0, length)));
        }
    }

    std::string NameOfKey(KeyPress const& press, HKL layout)
    {
        bool shift = press.modifiers & LOOM_SHIFT;
        if (press.key == VK_F10 && press.modifiers == LOOM_SHIFT)
        {
            return "menu";
        }
        if (auto const* name = Named(press.key))
        {
            return name;
        }
        if (press.key >= VK_F1 && press.key <= VK_F12)
        {
            return "f" + std::to_string(press.key - VK_F1 + 1);
        }
        if (Untyped(press.key))
        {
            return {};
        }
        if ((press.modifiers & LOOM_CONTROL) && (press.modifiers & LOOM_ALT) && !Typed(press, layout, shift, true).empty())
        {
            return {};
        }
        bool held = press.modifiers & (LOOM_CONTROL | LOOM_ALT | LOOM_COMMAND);
        bool digit = press.key >= '0' && press.key <= '9';
        if (held && digit)
        {
            return std::string(1, char(press.key));
        }
        auto typed = Typed(press, layout, shift, false);
        if (typed.empty())
        {
            return {};
        }
        wchar_t first = typed.front();
        if (IsLetter(first))
        {
            first = Lower(first);
            if (!IsLatin(first))
            {
                bool letter = press.key >= 'A' && press.key <= 'Z';
                first = letter ? wchar_t(press.key - 'A' + 'a') : Latin(press.scan, shift);
            }
            return first ? Narrow(std::wstring(1, first)) : std::string();
        }
        if (digit && first > 0x7f && !shift)
        {
            return std::string(1, char(press.key));
        }
        return Narrow(typed);
    }

    Keyboard::Keyboard(LoomView* view, Renderer& renderer, RingLook const& look) : m_view(view), m_renderer(renderer), m_look(look)
    {
    }

    void Keyboard::Look(RingLook const& look)
    {
        m_look = look;
        if (m_has && m_shows)
        {
            m_renderer.Focused(m_look);
        }
    }

    void Keyboard::Shows(bool shows)
    {
        if (shows == m_shows)
        {
            return;
        }
        m_shows = shows;
        if (m_has)
        {
            Ring();
        }
    }

    void Keyboard::Ring()
    {
        m_renderer.Focused(m_shows ? std::optional<RingLook>(m_look) : std::nullopt);
    }

    bool Keyboard::Enter(LoomFocus from, double now, LoomId item)
    {
        LoomId focused = 0;
        if (loom_view_focus(m_view, now, from, item, LOOM_NO_INDEX, &focused) != LOOM_OK || focused == 0)
        {
            return false;
        }
        Have(true, now);
        return true;
    }

    void Keyboard::Have(bool has, double now)
    {
        if (has == m_has)
        {
            return;
        }
        m_has = has;
        if (has)
        {
            Ring();
            return;
        }
        m_renderer.Focused({});
        KeyPress up;
        up.time = now;
        for (auto const& [id, name] : std::exchange(m_down, {}))
        {
            Send(name, up);
        }
    }

    LoomKeyResult Keyboard::Press(KeyPress const& press, HKL layout)
    {
        uint32_t id = press.scan ? press.scan | (press.extended ? 0x100 : 0) : press.key << 16;
        auto found = std::find_if(m_down.begin(), m_down.end(), [&](auto const& one) { return one.first == id; });
        std::string name;
        if (found != m_down.end())
        {
            name = std::move(found->second);
            m_down.erase(found);
        }
        if (press.down)
        {
            name = NameOfKey(press, layout);
            if (!name.empty())
            {
                m_down.emplace_back(id, name);
            }
        }
        return name.empty() ? LOOM_KEY_UNUSED : Send(name, press);
    }

    LoomKeyResult Keyboard::Send(std::string const& name, KeyPress const& press)
    {
        LoomKey key{};
        key.name = { name.data(), name.size() };
        key.modifiers = press.modifiers;
        key.field = press.field;
        key.down = press.down;
        key.repeats = press.repeats;
        key.sends = press.sends;
        key.time = press.time;
        LoomKeyResult result = LOOM_KEY_UNUSED;
        m_status = loom_view_key(m_view, &key, &result);
        return m_status == LOOM_OK ? result : LOOM_KEY_UNUSED;
    }
}
