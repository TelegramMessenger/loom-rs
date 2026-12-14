#include <windows.h>

#include "Text.h"

#include <algorithm>
#include <atomic>
#include <cmath>

namespace loom
{
    namespace
    {
        std::wstring Wide(LoomString text)
        {
            if (text.size == 0)
            {
                return {};
            }
            int length = MultiByteToWideChar(CP_UTF8, 0, text.data, int(text.size), nullptr, 0);
            std::wstring wide(size_t(length), L'\0');
            MultiByteToWideChar(CP_UTF8, 0, text.data, int(text.size), wide.data(), length);
            return wide;
        }

        class Inline final : public IDWriteInlineObject
        {
        public:
            Inline(float width, float height) : m_width(width), m_height(height) {}

            HRESULT __stdcall QueryInterface(REFIID id, void** object) noexcept override
            {
                if (id == __uuidof(IUnknown) || id == __uuidof(IDWriteInlineObject))
                {
                    AddRef();
                    *object = static_cast<IDWriteInlineObject*>(this);
                    return S_OK;
                }
                *object = nullptr;
                return E_NOINTERFACE;
            }

            ULONG __stdcall AddRef() noexcept override
            {
                return ++m_count;
            }

            ULONG __stdcall Release() noexcept override
            {
                auto count = --m_count;
                if (count == 0)
                {
                    delete this;
                }
                return count;
            }

            HRESULT __stdcall Draw(void*, IDWriteTextRenderer*, FLOAT, FLOAT, BOOL, BOOL, IUnknown*) noexcept override
            {
                return S_OK;
            }

            HRESULT __stdcall GetMetrics(DWRITE_INLINE_OBJECT_METRICS* metrics) noexcept override
            {
                *metrics = { m_width, m_height, m_height, FALSE };
                return S_OK;
            }

            HRESULT __stdcall GetOverhangMetrics(DWRITE_OVERHANG_METRICS* overhangs) noexcept override
            {
                *overhangs = {};
                return S_OK;
            }

            HRESULT __stdcall GetBreakConditions(DWRITE_BREAK_CONDITION* before, DWRITE_BREAK_CONDITION* after) noexcept override
            {
                *before = DWRITE_BREAK_CONDITION_NEUTRAL;
                *after = DWRITE_BREAK_CONDITION_NEUTRAL;
                return S_OK;
            }

        private:
            std::atomic<ULONG> m_count{ 1 };
            float m_width;
            float m_height;
        };

        winrt::com_ptr<IDWriteFactory3> Factory()
        {
            winrt::com_ptr<IDWriteFactory3> factory;
            winrt::check_hresult(
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory3), reinterpret_cast<IUnknown**>(factory.put())));
            return factory;
        }

        DWRITE_FONT_WEIGHT Weight(LoomFont const& font)
        {
            return DWRITE_FONT_WEIGHT(font.weight == 0 ? 400 : std::clamp(font.weight, 1u, 999u));
        }

        DWRITE_FONT_STYLE Style(LoomFont const& font)
        {
            return (font.flags & LOOM_FONT_ITALIC) ? DWRITE_FONT_STYLE_ITALIC : DWRITE_FONT_STYLE_NORMAL;
        }

        float PointsOf(LoomFont const& font)
        {
            return font.size > 0 ? float(font.size) : 15.0f;
        }

        constexpr float Unbounded = 1e6f;
        constexpr size_t KeptWidths = 4;
    }

    Fonts Fonts::System()
    {
        auto factory = Factory();
        winrt::com_ptr<IDWriteFontCollection> collection;
        winrt::check_hresult(factory->GetSystemFontCollection(collection.put()));
        auto has = [&](wchar_t const* name) {
            UINT32 index = 0;
            BOOL exists = FALSE;
            return SUCCEEDED(collection->FindFamilyName(name, &index, &exists)) && exists;
        };
        return { L"Segoe UI", has(L"Cascadia Mono") ? L"Cascadia Mono" : L"Consolas" };
    }

    Texts::Texts(Fonts fonts) : m_factory(Factory()), m_fonts(std::move(fonts))
    {
        winrt::check_hresult(m_factory->GetSystemFontCollection(m_collection.put()));
        wchar_t locale[LOCALE_NAME_MAX_LENGTH]{};
        if (GetUserDefaultLocaleName(locale, LOCALE_NAME_MAX_LENGTH) > 0)
        {
            m_locale = locale;
        }
        else
        {
            m_locale = L"en-us";
        }
    }

    void Texts::RightToLeft(bool value)
    {
        if (m_right_to_left != value)
        {
            m_right_to_left = value;
            m_kept.clear();
        }
    }

    size_t Texts::Kept() const
    {
        size_t count = 0;
        for (auto const& [layout, made] : m_kept)
        {
            count += made.size();
        }
        return count;
    }

    Fonts const& Texts::Families() const
    {
        return m_fonts;
    }

    void Texts::Measure(LoomText const& text, LoomTextSize& size)
    {
        size = Make(text).size;
    }

    uint32_t Texts::At(LoomText const& text, LoomPoint size, LoomPoint point)
    {
        auto& made = Make(text);
        DWRITE_TEXT_METRICS metrics{};
        winrt::check_hresult(made.layout->GetMetrics(&metrics));
        double block = metrics.width;
        double x = -metrics.left;
        bool start = text.align == LOOM_ALIGN_START;
        bool end = text.align == LOOM_ALIGN_END;
        if (text.align == LOOM_ALIGN_CENTER)
        {
            x += (size.x - block) / 2;
        }
        else if (start == m_right_to_left || (end && !m_right_to_left))
        {
            x += size.x - block;
        }
        BOOL trailing = FALSE;
        BOOL inside = FALSE;
        DWRITE_HIT_TEST_METRICS hit{};
        winrt::check_hresult(made.layout->HitTestPoint(float(point.x - x), float(point.y), &trailing, &inside, &hit));
        if (!inside)
        {
            return LOOM_NO_INDEX;
        }
        for (size_t i = 0; i < made.spans.size(); ++i)
        {
            auto const& span = made.spans[i];
            if (hit.textPosition >= span.start && hit.textPosition < span.start + span.length)
            {
                return uint32_t(i);
            }
        }
        return LOOM_NO_INDEX;
    }

    void Texts::Forget(uint64_t layout)
    {
        m_kept.erase(layout);
    }

    Texts::Made& Texts::Make(LoomText const& text)
    {
        auto& kept = m_kept[text.layout];
        for (auto& made : kept)
        {
            if (made.width == text.max_width)
            {
                return made;
            }
        }
        if (kept.size() >= KeptWidths)
        {
            kept.erase(kept.begin());
        }

        std::wstring string;
        std::vector<Span> spans;
        spans.reserve(text.run_count);
        for (size_t i = 0; i < text.run_count; ++i)
        {
            auto const& run = text.runs[i];
            Span span{ uint32_t(string.size()), 0 };
            if (run.image.size > 0)
            {
                string.push_back(L'￼');
            }
            else
            {
                string += Wide(run.text);
            }
            span.length = uint32_t(string.size()) - span.start;
            spans.push_back(span);
        }

        bool finite = std::isfinite(text.max_width);
        bool wrap = finite && text.max_lines != 1;
        auto layout = Build(text, string, spans, text.max_width, wrap);
        if (finite && text.max_lines > 0 && !Fits(layout.get(), text, text.max_width))
        {
            if (text.truncation == LOOM_TRUNCATE_END)
            {
                Trim(layout.get(), text, text.max_width);
            }
            else
            {
                UINT32 count = 0;
                layout->GetClusterMetrics(nullptr, 0, &count);
                std::vector<DWRITE_CLUSTER_METRICS> clusters(count);
                winrt::check_hresult(layout->GetClusterMetrics(clusters.data(), count, &count));
                std::vector<uint32_t> edges{ 0 };
                for (auto const& cluster : clusters)
                {
                    edges.push_back(edges.back() + cluster.length);
                }
                size_t total = clusters.size();
                auto cut = [&](size_t removed, std::wstring& cutString, std::vector<Span>& cutSpans) {
                    size_t head = text.truncation == LOOM_TRUNCATE_START ? 0 : (total - removed + 1) / 2;
                    uint32_t from = edges[head];
                    uint32_t to = edges[head + removed];
                    cutString = string.substr(0, from) + L'…' + string.substr(to);
                    auto startOf = [&](uint32_t p) { return p < from ? p : p >= to ? p - (to - from) + 1 : from; };
                    auto endOf = [&](uint32_t p) { return p <= from ? p : p >= to ? p - (to - from) + 1 : from + 1; };
                    cutSpans.clear();
                    for (auto const& span : spans)
                    {
                        uint32_t s = startOf(span.start);
                        uint32_t e = endOf(span.start + span.length);
                        cutSpans.push_back({ s, e > s ? e - s : 0 });
                    }
                };
                std::wstring cutString;
                std::vector<Span> cutSpans;
                size_t low = 1;
                size_t high = total;
                while (low < high)
                {
                    size_t middle = (low + high) / 2;
                    cut(middle, cutString, cutSpans);
                    auto candidate = Build(text, cutString, cutSpans, text.max_width, wrap);
                    if (Fits(candidate.get(), text, text.max_width))
                    {
                        high = middle;
                    }
                    else
                    {
                        low = middle + 1;
                    }
                }
                cut(low, cutString, cutSpans);
                layout = Build(text, cutString, cutSpans, text.max_width, wrap);
                spans = std::move(cutSpans);
            }
        }
        if (!finite)
        {
            DWRITE_TEXT_METRICS metrics{};
            winrt::check_hresult(layout->GetMetrics(&metrics));
            winrt::check_hresult(layout->SetMaxWidth(metrics.widthIncludingTrailingWhitespace));
        }
        DWRITE_TEXT_ALIGNMENT alignment = text.align == LOOM_ALIGN_CENTER ? DWRITE_TEXT_ALIGNMENT_CENTER
                                          : text.align == LOOM_ALIGN_END  ? DWRITE_TEXT_ALIGNMENT_TRAILING
                                                                          : DWRITE_TEXT_ALIGNMENT_LEADING;
        winrt::check_hresult(layout->SetTextAlignment(alignment));

        Made made;
        made.width = text.max_width;
        made.size = SizeOf(layout.get(), text);
        made.layout = std::move(layout);
        made.spans = std::move(spans);
        kept.push_back(std::move(made));
        return kept.back();
    }

    winrt::com_ptr<IDWriteTextLayout> Texts::Build(
        LoomText const& text, std::wstring const& string, std::vector<Span> const& spans, double width, bool wrap) const
    {
        auto family = [&](LoomFont const& font) {
            if (font.flags & LOOM_FONT_MONOSPACED)
            {
                return m_fonts.monospaced;
            }
            return font.family.size > 0 ? Wide(font.family) : m_fonts.family;
        };
        LoomFont first{};
        if (text.run_count > 0)
        {
            first = text.runs[0].font;
        }
        auto firstFamily = family(first);
        auto firstFace = FaceOf(firstFamily, Weight(first), Style(first));
        winrt::com_ptr<IDWriteTextFormat> format;
        winrt::check_hresult(m_factory->CreateTextFormat(firstFamily.c_str(), nullptr, firstFace.weight, Style(first),
            DWRITE_FONT_STRETCH_NORMAL, PointsOf(first), m_locale.c_str(), format.put()));
        winrt::check_hresult(format->SetWordWrapping(wrap ? DWRITE_WORD_WRAPPING_WRAP : DWRITE_WORD_WRAPPING_NO_WRAP));
        winrt::check_hresult(format->SetReadingDirection(
            m_right_to_left ? DWRITE_READING_DIRECTION_RIGHT_TO_LEFT : DWRITE_READING_DIRECTION_LEFT_TO_RIGHT));
        if (text.line_height > 0)
        {
            float height = float(text.line_height);
            winrt::check_hresult(format->SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, height, height * firstFace.rise));
        }

        float box = std::isfinite(width) ? float(width) : Unbounded;
        winrt::com_ptr<IDWriteTextLayout> layout;
        winrt::check_hresult(m_factory->CreateTextLayout(string.data(), UINT32(string.size()), format.get(), box, Unbounded, layout.put()));
        for (size_t i = 0; i < text.run_count && i < spans.size(); ++i)
        {
            auto const& run = text.runs[i];
            DWRITE_TEXT_RANGE range{ spans[i].start, spans[i].length };
            if (range.length == 0)
            {
                continue;
            }
            auto runFamily = family(run.font);
            winrt::check_hresult(layout->SetFontFamilyName(runFamily.c_str(), range));
            winrt::check_hresult(layout->SetFontSize(PointsOf(run.font), range));
            winrt::check_hresult(layout->SetFontWeight(FaceOf(runFamily, Weight(run.font), Style(run.font)).weight, range));
            winrt::check_hresult(layout->SetFontStyle(Style(run.font), range));
            if (run.flags & LOOM_RUN_UNDERLINE)
            {
                winrt::check_hresult(layout->SetUnderline(TRUE, range));
            }
            if (run.flags & LOOM_RUN_STRIKETHROUGH)
            {
                winrt::check_hresult(layout->SetStrikethrough(TRUE, range));
            }
            if (run.font.flags & LOOM_FONT_EVEN_DIGITS)
            {
                winrt::com_ptr<IDWriteTypography> typography;
                winrt::check_hresult(m_factory->CreateTypography(typography.put()));
                winrt::check_hresult(typography->AddFontFeature({ DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, 1 }));
                winrt::check_hresult(layout->SetTypography(typography.get(), range));
            }
            if (run.image.size > 0)
            {
                winrt::com_ptr<IDWriteInlineObject> image;
                image.attach(new Inline(float(run.image_size.x), float(run.image_size.y)));
                winrt::check_hresult(layout->SetInlineObject(image.get(), range));
            }
        }
        return layout;
    }

    bool Texts::Fits(IDWriteTextLayout* layout, LoomText const& text, double width) const
    {
        DWRITE_TEXT_METRICS metrics{};
        winrt::check_hresult(layout->GetMetrics(&metrics));
        if (text.max_lines > 0 && metrics.lineCount > text.max_lines)
        {
            return false;
        }
        return metrics.width <= width + 1e-3;
    }

    void Texts::Trim(IDWriteTextLayout* layout, LoomText const& text, double) const
    {
        winrt::com_ptr<IDWriteInlineObject> sign;
        winrt::check_hresult(m_factory->CreateEllipsisTrimmingSign(layout, sign.put()));
        DWRITE_TRIMMING trimming{ DWRITE_TRIMMING_GRANULARITY_CHARACTER, 0, 0 };
        winrt::check_hresult(layout->SetTrimming(&trimming, sign.get()));
        if (text.max_lines > 1)
        {
            UINT32 count = 0;
            layout->GetLineMetrics(nullptr, 0, &count);
            std::vector<DWRITE_LINE_METRICS> lines(count);
            winrt::check_hresult(layout->GetLineMetrics(lines.data(), count, &count));
            float height = 0;
            for (UINT32 i = 0; i < std::min<UINT32>(count, text.max_lines); ++i)
            {
                height += lines[i].height;
            }
            winrt::check_hresult(layout->SetMaxHeight(height));
        }
    }

    Texts::Face Texts::FaceOf(std::wstring const& family, DWRITE_FONT_WEIGHT weight, DWRITE_FONT_STYLE style) const
    {
        auto key = std::make_tuple(family, int(weight), int(style));
        auto found = m_faces.find(key);
        if (found != m_faces.end())
        {
            return found->second;
        }
        Face face{ weight, 0.8f };
        UINT32 index = 0;
        BOOL exists = FALSE;
        winrt::com_ptr<IDWriteFontFamily> fonts;
        if (SUCCEEDED(m_collection->FindFamilyName(family.c_str(), &index, &exists)) && exists &&
            SUCCEEDED(m_collection->GetFontFamily(index, fonts.put())))
        {
            winrt::com_ptr<IDWriteFont> below;
            winrt::com_ptr<IDWriteFont> above;
            for (int pass = 0; pass < 2 && !below && !above; ++pass)
            {
                for (UINT32 i = 0; i < fonts->GetFontCount(); ++i)
                {
                    winrt::com_ptr<IDWriteFont> font;
                    if (FAILED(fonts->GetFont(i, font.put())) || font->GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE ||
                        font->GetStretch() != DWRITE_FONT_STRETCH_NORMAL || (pass == 0 && font->GetStyle() != style))
                    {
                        continue;
                    }
                    auto has = font->GetWeight();
                    if (has <= weight && (!below || has > below->GetWeight()))
                    {
                        below = font;
                    }
                    if (has > weight && (!above || has < above->GetWeight()))
                    {
                        above = font;
                    }
                }
            }
            auto chosen = below ? below : above;
            if (chosen)
            {
                DWRITE_FONT_METRICS metrics{};
                chosen->GetMetrics(&metrics);
                face.weight = chosen->GetWeight();
                if (metrics.ascent + metrics.descent > 0)
                {
                    face.rise = float(metrics.ascent) / float(metrics.ascent + metrics.descent);
                }
            }
        }
        m_faces.emplace(std::move(key), face);
        return face;
    }

    LoomTextSize Texts::SizeOf(IDWriteTextLayout* layout, LoomText const& text) const
    {
        DWRITE_TEXT_METRICS metrics{};
        winrt::check_hresult(layout->GetMetrics(&metrics));
        UINT32 count = 0;
        layout->GetLineMetrics(nullptr, 0, &count);
        std::vector<DWRITE_LINE_METRICS> lines(count);
        winrt::check_hresult(layout->GetLineMetrics(lines.data(), count, &count));
        UINT32 shown = count;
        if (text.max_lines > 0 && shown > text.max_lines)
        {
            shown = text.max_lines;
        }
        LoomTextSize size{};
        size.width = metrics.width;
        size.lines = shown;
        double top = 0;
        for (UINT32 i = 0; i < shown; ++i)
        {
            if (i == 0)
            {
                size.baseline = lines[i].baseline;
            }
            if (i + 1 == shown)
            {
                size.last_baseline = top + lines[i].baseline;
            }
            top += lines[i].height;
        }
        size.height = top;
        return size;
    }
}
