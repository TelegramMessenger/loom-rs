#pragma once

#include "Contents.h"
#include "Overlay.h"
#include "Text.h"

#include <functional>
#include <map>
#include <memory>
#include <string>
#include <tuple>
#include <unordered_map>
#include <vector>

namespace loom
{
    class Fields
    {
    public:
        struct Calls
        {
            std::function<void(LoomId id, std::string const& text, bool done)> changed;
            std::function<void(LoomId id, bool has)> focused;
            std::function<void()> yields;
            std::function<void()> wakes;
        };

        Fields(winrt::UIControls::Canvas const& root, Overlay& overlay, Texts const& texts, Calls calls);
        ~Fields();

        Fields(Fields const&) = delete;
        Fields& operator=(Fields const&) = delete;

        void Theme(bool dark, LoomColor accent);
        void Enlarge();
        void Renew();
        void Apply(PortUpdate const& update, std::vector<uint32_t> const& items, Contents const* replaced);
        bool Measure(LoomFieldItem const& field, double max_width, LoomPoint& size);

        bool Has(LoomId id) const
        {
            return m_fields.contains(id);
        }

        winrt::UIControls::Control Box(LoomId id) const
        {
            auto found = m_fields.find(id);
            return found == m_fields.end() ? nullptr : found->second->box;
        }

        bool Any() const
        {
            return !m_fields.empty();
        }

        bool Focus(LoomId id);
        bool Owns(winrt::Windows::Foundation::IInspectable const& element) const;
        bool Press(LoomId id, uint32_t key, LoomModifiers modifiers, bool repeats);
        bool Sends(LoomId id, uint32_t key, LoomModifiers modifiers) const;

        bool Stale() const
        {
            return m_stale;
        }

    private:
        struct Form
        {
            bool search = false;
            bool secret = false;
            bool several = false;

            bool operator==(Form const&) const = default;
        };

        struct Field
        {
            Form form;
            LoomId id = 0;
            Guest guest;
            winrt::UIControls::Control box{ nullptr };
            winrt::UIControls::FontIcon icon{ nullptr };
            winrt::UIControls::ScrollViewer viewer{ nullptr };
            std::string text;
            std::string placeholder;
            std::string family;
            LoomFont font{};
            LoomColor color = 0;
            LoomRect inner{};
            uint32_t most = 0;
            bool made = false;
            bool enabled = true;
            bool composes = false;
            uint64_t stamp = 0;

            std::wstring Shown() const;
            void Show(std::wstring const& text);
        };

        std::shared_ptr<Field> Make(Form const& form, LoomId id);
        void Paint(Field const& field) const;
        void Sync(Field& field, LoomItem const& item);
        void Typed(Field& field);
        void Composes(Field& field);
        void Composed(Field& field);
        void Got(Field& field);
        void Lost(Field& field);
        void Loaded(Field& field);
        void Lend(Field& field);
        void Drop(Field& field);
        void Dress(winrt::UIControls::Control const& box, LoomFont const& font) const;

        winrt::UIControls::Canvas m_root;
        winrt::UIControls::Canvas m_samples;
        winrt::UIControls::TextBox m_sample{ nullptr };
        Overlay& m_overlay;
        Texts const& m_texts;
        Calls m_calls;
        std::unordered_map<LoomId, std::shared_ptr<Field>> m_fields;
        std::map<std::tuple<std::string, double, uint32_t, LoomFontFlags>, double> m_lines;
        uint64_t m_stamp = 0;
        bool m_stale = false;
        LoomColor m_accent = 0;
    };
}
