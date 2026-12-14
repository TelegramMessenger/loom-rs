#pragma once

#include <dwrite_3.h>
#include <winrt/base.h>

#include "loom.h"

#include <cstdint>
#include <map>
#include <tuple>
#include <string>
#include <unordered_map>
#include <vector>

namespace loom
{
    struct Fonts
    {
        std::wstring family;
        std::wstring monospaced;

        static Fonts System();
    };

    class Texts
    {
    public:
        explicit Texts(Fonts fonts);

        void Measure(LoomText const& text, LoomTextSize& size);
        uint32_t At(LoomText const& text, LoomPoint size, LoomPoint point);
        void Forget(uint64_t layout);
        void RightToLeft(bool value);
        size_t Kept() const;
        Fonts const& Families() const;

    private:
        struct Span
        {
            uint32_t start = 0;
            uint32_t length = 0;
        };

        struct Face
        {
            DWRITE_FONT_WEIGHT weight = DWRITE_FONT_WEIGHT_NORMAL;
            float rise = 0.8f;
        };

        struct Made
        {
            double width = 0;
            winrt::com_ptr<IDWriteTextLayout> layout;
            std::vector<Span> spans;
            LoomTextSize size{};
        };

        Made& Make(LoomText const& text);
        winrt::com_ptr<IDWriteTextLayout> Build(
            LoomText const& text, std::wstring const& string, std::vector<Span> const& spans, double width, bool wrap) const;
        bool Fits(IDWriteTextLayout* layout, LoomText const& text, double width) const;
        void Trim(IDWriteTextLayout* layout, LoomText const& text, double width) const;
        LoomTextSize SizeOf(IDWriteTextLayout* layout, LoomText const& text) const;
        Face FaceOf(std::wstring const& family, DWRITE_FONT_WEIGHT weight, DWRITE_FONT_STYLE style) const;

        winrt::com_ptr<IDWriteFactory3> m_factory;
        winrt::com_ptr<IDWriteFontCollection> m_collection;
        mutable std::map<std::tuple<std::wstring, int, int>, Face> m_faces;
        Fonts m_fonts;
        std::wstring m_locale;
        bool m_right_to_left = false;
        std::unordered_map<uint64_t, std::vector<Made>> m_kept;
    };
}
