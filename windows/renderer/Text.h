#pragma once

#include <d2d1_1.h>
#include <dwrite_3.h>
#include <winrt/base.h>

#include "Content.h"
#include "loom.h"

#include <array>
#include <cstdint>
#include <map>
#include <memory>
#include <tuple>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

namespace loom
{
    struct FontFile
    {
        std::wstring path;
        winrt::com_ptr<IDWriteFontCollection1> collection;
    };

    using FontFiles = std::vector<FontFile>;

    struct Fonts
    {
        std::wstring family;
        std::wstring monospaced;
        std::shared_ptr<FontFiles const> files;

        static Fonts System();
        static bool Use(std::wstring const& folder, std::vector<std::wstring> const& files);
    };

    double TextPoints(double points, double text_scale);

    struct Locales
    {
        std::wstring first;
        std::wstring eastern;

        static Locales Of(std::vector<std::wstring> const& languages);
        static Locales const& User();
    };

    struct TextInk
    {
        double left = 0;
        double top = 0;
        double right = 0;
        double bottom = 0;
    };

    struct TextRun
    {
        std::string text;
        std::string image;
        LoomPoint image_size{};
        std::string family;
        LoomFont font{};
        LoomColor color = 0;
        LoomRunFlags flags = 0;

        bool operator==(TextRun const& other) const;
    };

    struct TextBounds
    {
        double x = 0;
        double y = 0;
        double width = 0;
        double height = 0;

        bool operator==(TextBounds const& other) const = default;
    };

    struct TextLook
    {
        uint64_t layout = 0;
        double max_width = 0;
        LoomAlign align = LOOM_ALIGN_START;
        LoomTruncation truncation = LOOM_TRUNCATE_END;
        uint32_t max_lines = 0;
        double line_height = 0;
        bool right_to_left = false;
        TextBounds bounds;
        std::vector<TextRun> runs;

        bool operator==(TextLook const& other) const = default;
        LoomText View(std::vector<LoomRun>& runs) const;
        bool OneColor() const;
        LoomColor Color() const;
    };

    TextLook TextOf(LoomText const& text);

    class Texts
    {
    public:
        explicit Texts(Fonts fonts, Locales locales = Locales::User());

        void Measure(LoomText const& text, LoomTextSize& size);
        bool TitlesIn(LoomFont const& font);
        LoomText const& Title(std::string_view title, bool right_to_left, LoomTextSize& size);
        LoomText const& Glyph(std::string_view glyph, std::string_view family, double size, LoomColor color);
        uint32_t At(LoomText const& text, LoomPoint size, LoomPoint point);
        void Words(LoomText const& text, LoomPoint size, uint32_t run, std::vector<LoomRect>& lines);
        void Spoilers(LoomText const& text, LoomPoint size, std::vector<std::pair<LoomRect, LoomColor>>& lines);
        void Forget(uint64_t layout);
        bool Colored(LoomText const& text);
        TextInk InkOf(LoomText const& text, LoomPoint size);
        void Draw(ID2D1DeviceContext* context, LoomText const& text, LoomPoint size, D2D1_POINT_2F at, bool coverage, Images const& images);
        bool Enlarge(double text_scale);
        void Renew(Fonts fonts);
        double TextScale() const;
        size_t Kept() const;

        std::wstring XamlFamilyOf(LoomFont const& font) const;
        winrt::com_ptr<IDWriteTextLayout> Layout(LoomText const& text);

    private:
        struct Family
        {
            std::wstring name;
            std::wstring file;
            winrt::com_ptr<IDWriteFontCollection> collection;
        };

        struct Families
        {
            std::vector<Family> all;
            winrt::com_ptr<IDWriteFontFallback> fallback;

            Family const& First() const { return all.front(); }
        };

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
            int colored = -1;
            bool cut = false;
            bool inked = false;
            TextInk ink;
        };

        struct Named
        {
            LoomRun run{};
            LoomText text{};
        };

        Made& Make(LoomText const& text);
        std::wstring FamilyOf(LoomFont const& font) const;
        Families const& FamiliesOf(std::wstring const& names) const;
        bool Find(std::wstring const& name, Family& family) const;
        winrt::com_ptr<IDWriteFontFallback> FallbackTo(std::vector<Family> const& families) const;
        float PointsOf(LoomFont const& font) const;
        double Growth(LoomFont const& font) const;
        winrt::com_ptr<IDWriteTextLayout> Build(
            LoomText const& text, std::wstring const& string, std::vector<Span> const& spans, double width, bool wrap) const;
        bool Fits(IDWriteTextLayout* layout, LoomText const& text, double width) const;
        void Trim(IDWriteTextLayout* layout, LoomText const& text, double width) const;
        LoomTextSize SizeOf(IDWriteTextLayout* layout, LoomText const& text) const;
        static double OriginOf(IDWriteTextLayout* layout, LoomText const& text, double width);
        static D2D1_POINT_2F Origin(Made const& made, LoomText const& text, LoomPoint size);
        static winrt::com_ptr<IDWriteFont> Closest(Family const& family, DWRITE_FONT_WEIGHT weight, DWRITE_FONT_STYLE style);
        Face FaceOf(std::wstring const& names, DWRITE_FONT_WEIGHT weight, DWRITE_FONT_STYLE style) const;

        winrt::com_ptr<IDWriteFactory5> m_factory;
        winrt::com_ptr<IDWriteFontCollection> m_collection;
        mutable std::unordered_map<std::wstring, Families> m_families;
        mutable std::map<std::tuple<std::wstring, int, int>, Face> m_faces;
        mutable std::map<std::tuple<std::wstring, int, int, float, bool, bool, float, bool>, winrt::com_ptr<IDWriteTextFormat>> m_formats;
        Fonts m_fonts;
        Locales m_locales;
        double m_text_scale = 1;
        std::unordered_map<uint64_t, std::vector<Made>> m_kept;
        std::string m_title_family;
        LoomFont m_title_font{ {}, 14, 400, 0 };
        std::array<std::unordered_map<std::string, Named>, 2> m_titles;
        std::unordered_map<std::string, Named> m_glyphs;
    };
}
