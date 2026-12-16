#include <windows.h>

#include "Text.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <vector>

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

        constexpr GUID OwnInline{ 0x6c1f3a52, 0x9d4e, 0x4b8a, { 0x93, 0x2f, 0x51, 0x0e, 0x7a, 0xc4, 0x28, 0xd1 } };

        class Inline final : public IDWriteInlineObject
        {
        public:
            Inline(float width, float height) : m_width(width), m_height(height) {}

            HRESULT __stdcall QueryInterface(REFIID id, void** object) noexcept override
            {
                if (id == __uuidof(IUnknown) || id == __uuidof(IDWriteInlineObject) || id == OwnInline)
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

        class Probe final : public IDWriteTextRenderer
        {
        public:
            explicit Probe(IDWriteFactory2* factory) : m_factory(factory) {}

            struct Line
            {
                float left;
                float top;
                float width;
                float thickness;
                IUnknown* effect;
            };

            bool colored = false;
            bool lines = false;
            bool bounds = false;
            std::vector<Line> found;
            float left = INFINITY;
            float top = INFINITY;
            float right = -INFINITY;
            float bottom = -INFINITY;

            void Add(float l, float t, float r, float b)
            {
                left = std::min(left, l);
                top = std::min(top, t);
                right = std::max(right, r);
                bottom = std::max(bottom, b);
            }

            HRESULT __stdcall QueryInterface(REFIID id, void** object) noexcept override
            {
                if (id == __uuidof(IUnknown) || id == __uuidof(IDWritePixelSnapping) || id == __uuidof(IDWriteTextRenderer))
                {
                    *object = static_cast<IDWriteTextRenderer*>(this);
                    return S_OK;
                }
                *object = nullptr;
                return E_NOINTERFACE;
            }

            ULONG __stdcall AddRef() noexcept override
            {
                return 1;
            }

            ULONG __stdcall Release() noexcept override
            {
                return 1;
            }

            HRESULT __stdcall IsPixelSnappingDisabled(void*, BOOL* disabled) noexcept override
            {
                *disabled = TRUE;
                return S_OK;
            }

            HRESULT __stdcall GetCurrentTransform(void*, DWRITE_MATRIX* transform) noexcept override
            {
                *transform = { 1, 0, 0, 1, 0, 0 };
                return S_OK;
            }

            HRESULT __stdcall GetPixelsPerDip(void*, FLOAT* pixels) noexcept override
            {
                *pixels = 1;
                return S_OK;
            }

            HRESULT __stdcall DrawGlyphRun(void*, FLOAT x, FLOAT y, DWRITE_MEASURING_MODE mode, DWRITE_GLYPH_RUN const* run,
                DWRITE_GLYPH_RUN_DESCRIPTION const* description, IUnknown*) noexcept override
            {
                if (bounds)
                {
                    Measure(x, y, run);
                }
                if (colored)
                {
                    return S_OK;
                }
                winrt::com_ptr<IDWriteColorGlyphRunEnumerator> layers;
                if (m_factory->TranslateColorGlyphRun(x, y, run, description, mode, nullptr, 0, layers.put()) == S_OK)
                {
                    colored = true;
                }
                return S_OK;
            }

            HRESULT __stdcall DrawUnderline(void*, FLOAT x, FLOAT y, DWRITE_UNDERLINE const* line, IUnknown* effect) noexcept override
            {
                if (lines)
                {
                    found.push_back({ x, y + line->offset, line->width, line->thickness, effect });
                }
                if (bounds)
                {
                    Add(x, y + line->offset, x + line->width, y + line->offset + std::max(line->thickness, 1.0f));
                }
                return S_OK;
            }

            HRESULT __stdcall DrawStrikethrough(void*, FLOAT x, FLOAT y, DWRITE_STRIKETHROUGH const* line, IUnknown* effect) noexcept override
            {
                if (lines)
                {
                    found.push_back({ x, y + line->offset, line->width, line->thickness, effect });
                }
                if (bounds)
                {
                    Add(x, y + line->offset, x + line->width, y + line->offset + std::max(line->thickness, 1.0f));
                }
                return S_OK;
            }

            HRESULT __stdcall DrawInlineObject(void*, FLOAT x, FLOAT y, IDWriteInlineObject* object, BOOL, BOOL, IUnknown*) noexcept override
            {
                winrt::com_ptr<IUnknown> own;
                colored |= SUCCEEDED(object->QueryInterface(OwnInline, own.put_void()));
                if (bounds)
                {
                    DWRITE_INLINE_OBJECT_METRICS metrics{};
                    if (SUCCEEDED(object->GetMetrics(&metrics)))
                    {
                        Add(x, y, x + metrics.width, y + metrics.height);
                    }
                }
                return S_OK;
            }

            void Measure(float x, float y, DWRITE_GLYPH_RUN const* run)
            {
                if (!run->fontFace || run->glyphCount == 0)
                {
                    return;
                }
                DWRITE_FONT_METRICS font{};
                run->fontFace->GetMetrics(&font);
                std::vector<DWRITE_GLYPH_METRICS> glyphs(run->glyphCount);
                if (FAILED(run->fontFace->GetDesignGlyphMetrics(run->glyphIndices, run->glyphCount, glyphs.data(), run->isSideways)))
                {
                    return;
                }
                float k = run->fontEmSize / float(font.designUnitsPerEm);
                bool rtl = (run->bidiLevel & 1) != 0;
                float pen = x;
                for (UINT32 i = 0; i < run->glyphCount; ++i)
                {
                    auto const& g = glyphs[i];
                    float advance = run->glyphAdvances ? run->glyphAdvances[i] : float(g.advanceWidth) * k;
                    float shift = run->glyphOffsets ? run->glyphOffsets[i].advanceOffset : 0;
                    float rise = run->glyphOffsets ? run->glyphOffsets[i].ascenderOffset : 0;
                    float origin = rtl ? pen - advance - shift : pen + shift;
                    float l = origin + float(g.leftSideBearing) * k;
                    float r = origin + float(int32_t(g.advanceWidth) - g.rightSideBearing) * k;
                    float t = y - rise - float(g.verticalOriginY - g.topSideBearing) * k;
                    float b = y - rise + float(int32_t(g.advanceHeight) - g.bottomSideBearing - g.verticalOriginY) * k;
                    if (r > l && b > t)
                    {
                        Add(l, t, r, b);
                    }
                    pen += rtl ? -advance : advance;
                }
            }

        private:
            IDWriteFactory2* m_factory;
        };

        D2D1_COLOR_F ColorOf(LoomColor color)
        {
            return D2D1::ColorF(float((color >> 16) & 255) / 255.0f, float((color >> 8) & 255) / 255.0f, float(color & 255) / 255.0f,
                float(color >> 24) / 255.0f);
        }

        std::string Narrow(LoomString text)
        {
            return text.size > 0 ? std::string(text.data, text.size) : std::string();
        }

        LoomString Viewed(std::string const& text)
        {
            return { text.data(), text.size() };
        }

        bool StartsRightToLeft(std::wstring const& string, bool otherwise)
        {
            std::vector<WORD> types(string.size());
            if (string.empty() || !GetStringTypeW(CT_CTYPE2, string.data(), int(string.size()), types.data()))
            {
                return otherwise;
            }
            for (auto type : types)
            {
                if (type == C2_LEFTTORIGHT)
                {
                    return false;
                }
                if (type == C2_RIGHTTOLEFT)
                {
                    return true;
                }
            }
            return otherwise;
        }

        constexpr float Unbounded = 1e6f;
        constexpr size_t KeptWidths = 4;
    }

    bool TextRun::operator==(TextRun const& other) const
    {
        return text == other.text && image == other.image && image_size.x == other.image_size.x && image_size.y == other.image_size.y &&
            family == other.family && font.size == other.font.size && font.weight == other.font.weight && font.flags == other.font.flags &&
            color == other.color && flags == other.flags;
    }

    TextLook TextOf(LoomText const& text)
    {
        TextLook look;
        look.layout = text.layout;
        look.max_width = text.max_width;
        look.align = text.align;
        look.truncation = text.truncation;
        look.max_lines = text.max_lines;
        look.line_height = text.line_height;
        look.bounds = { text.bounds.x, text.bounds.y, text.bounds.width, text.bounds.height };
        look.runs.reserve(text.run_count);
        for (size_t i = 0; i < text.run_count; ++i)
        {
            auto const& run = text.runs[i];
            TextRun own;
            own.text = Narrow(run.text);
            own.image = Narrow(run.image);
            own.image_size = run.image_size;
            own.family = Narrow(run.font.family);
            own.font = run.font;
            own.font.family = {};
            own.color = run.color;
            own.flags = run.flags;
            look.runs.push_back(std::move(own));
        }
        return look;
    }

    LoomText TextLook::View(std::vector<LoomRun>& out) const
    {
        out.clear();
        for (auto const& run : runs)
        {
            LoomRun view{};
            view.text = Viewed(run.text);
            view.image = Viewed(run.image);
            view.image_size = run.image_size;
            view.font = run.font;
            view.font.family = Viewed(run.family);
            view.color = run.color;
            view.flags = run.flags;
            out.push_back(view);
        }
        LoomText text{};
        text.layout = layout;
        text.max_width = max_width;
        text.runs = out.data();
        text.run_count = out.size();
        text.align = align;
        text.truncation = truncation;
        text.max_lines = max_lines;
        text.line_height = line_height;
        text.bounds = { bounds.x, bounds.y, bounds.width, bounds.height };
        return text;
    }

    bool TextLook::OneColor() const
    {
        for (auto const& run : runs)
        {
            if (!run.image.empty() || run.color != Color())
            {
                return false;
            }
        }
        return true;
    }

    LoomColor TextLook::Color() const
    {
        return runs.empty() ? 0 : runs.front().color;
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

    LoomText const& Texts::Title(std::string_view title, LoomTextSize& size)
    {
        auto [found, fresh] = m_titles.try_emplace(std::string(title));
        auto& named = found->second;
        if (fresh)
        {
            named.run.text = { found->first.data(), found->first.size() };
            named.run.font = { {}, 14, 400, 0 };
            named.run.color = 0xff000000;
            named.text.layout = ~uint64_t(0) - m_titles.size();
            named.text.max_width = INFINITY;
            named.text.runs = &named.run;
            named.text.run_count = 1;
            named.text.max_lines = 1;
        }
        Measure(named.text, size);
        return named.text;
    }

    uint32_t Texts::At(LoomText const& text, LoomPoint size, LoomPoint point)
    {
        auto& made = Make(text);
        auto origin = Origin(made, text, size);
        BOOL trailing = FALSE;
        BOOL inside = FALSE;
        DWRITE_HIT_TEST_METRICS hit{};
        winrt::check_hresult(made.layout->HitTestPoint(float(point.x - origin.x), float(point.y - origin.y), &trailing, &inside, &hit));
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

    double Texts::OriginOf(IDWriteTextLayout* layout, LoomText const& text, double width) const
    {
        DWRITE_TEXT_METRICS metrics{};
        winrt::check_hresult(layout->GetMetrics(&metrics));
        double x = -metrics.left;
        bool start = text.align == LOOM_ALIGN_START;
        bool end = text.align == LOOM_ALIGN_END;
        if (text.align == LOOM_ALIGN_CENTER)
        {
            x += (width - metrics.width) / 2;
        }
        else if (start == m_right_to_left || (end && !m_right_to_left))
        {
            x += width - metrics.width;
        }
        return x;
    }

    D2D1_POINT_2F Texts::Origin(Made const& made, LoomText const& text, LoomPoint size) const
    {
        LoomRect bounds = text.bounds;
        if (bounds.width <= 0 && bounds.height <= 0)
        {
            bounds = { 0, 0, size.x, size.y };
        }
        double x = bounds.x + OriginOf(made.layout.get(), text, bounds.width);
        double y = bounds.y + std::max(0.0, std::round((bounds.height - made.size.height) / 2));
        return { float(x), float(y) };
    }

    bool Texts::Colored(LoomText const& text)
    {
        auto& made = Make(text);
        if (made.colored < 0)
        {
            Probe probe(m_factory.get());
            winrt::check_hresult(made.layout->Draw(nullptr, &probe, 0, 0));
            made.colored = probe.colored ? 1 : 0;
        }
        return made.colored == 1;
    }

    TextInk Texts::InkOf(LoomText const& text, LoomPoint size)
    {
        auto& made = Make(text);
        auto* layout = made.layout.get();
        if (!made.inked)
        {
            Probe probe(m_factory.get());
            probe.colored = true;
            probe.bounds = true;
            winrt::check_hresult(layout->Draw(nullptr, &probe, 0, 0));
            made.inked = true;
            made.ink = probe.right > probe.left ? TextInk{ probe.left, probe.top, probe.right, probe.bottom } : TextInk{};
        }
        auto origin = Origin(made, text, size);
        return { made.ink.left + origin.x, made.ink.top + origin.y, made.ink.right + origin.x, made.ink.bottom + origin.y };
    }

    void Texts::Draw(ID2D1DeviceContext* context, LoomText const& text, LoomPoint size, D2D1_POINT_2F at, bool coverage, Images const& images)
    {
        auto& made = Make(text);
        auto* layout = made.layout.get();
        auto origin = Origin(made, text, size);
        float x = origin.x;
        at.y += origin.y;
        DWRITE_TEXT_RANGE all{ 0, UINT32_MAX };
        winrt::com_ptr<ID2D1SolidColorBrush> first;
        LoomColor main = text.run_count == 0 ? 0xffffffffu : coverage ? text.runs[0].color | 0xff000000u : text.runs[0].color;
        winrt::check_hresult(context->CreateSolidColorBrush(ColorOf(main), first.put()));
        std::vector<std::pair<LoomColor, winrt::com_ptr<ID2D1SolidColorBrush>>> brushes;
        bool effects = false;
        if (!coverage)
        {
            for (size_t i = 0; i < text.run_count && i < made.spans.size(); ++i)
            {
                auto color = text.runs[i].color;
                if (color == main || made.spans[i].length == 0)
                {
                    continue;
                }
                auto found = std::find_if(brushes.begin(), brushes.end(), [&](auto const& b) { return b.first == color; });
                if (found == brushes.end())
                {
                    winrt::com_ptr<ID2D1SolidColorBrush> brush;
                    winrt::check_hresult(context->CreateSolidColorBrush(ColorOf(color), brush.put()));
                    brushes.emplace_back(color, std::move(brush));
                    found = brushes.end() - 1;
                }
                winrt::check_hresult(layout->SetDrawingEffect(found->second.get(), { made.spans[i].start, made.spans[i].length }));
                effects = true;
            }
        }
        bool decorated = false;
        for (size_t i = 0; i < text.run_count; ++i)
        {
            decorated |= (text.runs[i].flags & (LOOM_RUN_UNDERLINE | LOOM_RUN_STRIKETHROUGH)) != 0;
        }
        Probe probe(m_factory.get());
        if (decorated)
        {
            probe.colored = true;
            probe.lines = true;
            winrt::check_hresult(layout->Draw(nullptr, &probe, at.x + x, at.y));
            winrt::check_hresult(layout->SetUnderline(FALSE, all));
            winrt::check_hresult(layout->SetStrikethrough(FALSE, all));
        }
        auto mode = context->GetTextAntialiasMode();
        context->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        context->DrawTextLayout({ at.x + x, at.y }, layout, first.get(), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        context->SetTextAntialiasMode(mode);
        if (decorated)
        {
            for (size_t i = 0; i < text.run_count && i < made.spans.size(); ++i)
            {
                DWRITE_TEXT_RANGE range{ made.spans[i].start, made.spans[i].length };
                if (range.length == 0)
                {
                    continue;
                }
                if (text.runs[i].flags & LOOM_RUN_UNDERLINE)
                {
                    winrt::check_hresult(layout->SetUnderline(TRUE, range));
                }
                if (text.runs[i].flags & LOOM_RUN_STRIKETHROUGH)
                {
                    winrt::check_hresult(layout->SetStrikethrough(TRUE, range));
                }
            }
            D2D1_MATRIX_3X2_F transform;
            context->GetTransform(&transform);
            double sx = transform._11 != 0 ? transform._11 : 1;
            double sy = transform._22 != 0 ? transform._22 : 1;
            auto antialias = context->GetAntialiasMode();
            context->SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            for (auto const& line : probe.found)
            {
                double left = std::round(line.left * sx + transform._31);
                double right = std::round((line.left + line.width) * sx + transform._31);
                double top = std::round(line.top * sy + transform._32);
                double thick = std::max(1.0, std::round(line.thickness * sy));
                winrt::com_ptr<ID2D1Brush> brush = first;
                winrt::com_ptr<ID2D1Brush> own;
                if (line.effect && SUCCEEDED(line.effect->QueryInterface(__uuidof(ID2D1Brush), own.put_void())))
                {
                    brush = own;
                }
                context->FillRectangle(D2D1::RectF(float((left - transform._31) / sx), float((top - transform._32) / sy),
                                           float((right - transform._31) / sx), float((top + thick - transform._32) / sy)),
                    brush.get());
            }
            context->SetAntialiasMode(antialias);
        }
        if (effects)
        {
            winrt::check_hresult(layout->SetDrawingEffect(nullptr, all));
        }
        if (coverage || !images)
        {
            return;
        }
        for (size_t i = 0; i < text.run_count && i < made.spans.size(); ++i)
        {
            auto const& run = text.runs[i];
            if (run.image.size == 0 || made.spans[i].length == 0)
            {
                continue;
            }
            auto bitmap = images(Narrow(run.image));
            if (!bitmap || bitmap->width == 0 || bitmap->height == 0)
            {
                continue;
            }
            FLOAT px = 0;
            FLOAT py = 0;
            DWRITE_HIT_TEST_METRICS hit{};
            winrt::check_hresult(layout->HitTestTextPosition(made.spans[i].start, FALSE, &px, &py, &hit));
            winrt::com_ptr<ID2D1Bitmap> pixels;
            winrt::check_hresult(context->CreateBitmap(D2D1::SizeU(bitmap->width, bitmap->height), bitmap->pixels.data(), bitmap->width * 4,
                D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)), pixels.put()));
            auto place = Placed(LOOM_FIT_INSIDE, hit.width, hit.height, *bitmap);
            float left = at.x + x + hit.left;
            float top = at.y + hit.top;
            context->DrawBitmap(pixels.get(), D2D1::RectF(left + place.left, top + place.top, left + place.right, top + place.bottom), 1.0f,
                D2D1_INTERPOLATION_MODE_LINEAR);
        }
    }

    void Texts::Words(LoomText const& text, LoomPoint size, uint32_t run, std::vector<LoomRect>& lines)
    {
        auto& made = Make(text);
        if (run >= made.spans.size() || run >= text.run_count)
        {
            return;
        }
        size_t last = run + 1;
        while (last < text.run_count && (text.runs[last].flags & LOOM_RUN_LINK) && !(text.runs[last].flags & LOOM_RUN_STARTS_LINK))
        {
            ++last;
        }
        uint32_t start = made.spans[run].start;
        uint32_t length = made.spans[last - 1].start + made.spans[last - 1].length - start;
        auto origin = Origin(made, text, size);
        UINT32 count = 0;
        std::vector<DWRITE_HIT_TEST_METRICS> parts(8);
        auto result = made.layout->HitTestTextRange(start, length, origin.x, origin.y, parts.data(), UINT32(parts.size()), &count);
        if (result == E_NOT_SUFFICIENT_BUFFER)
        {
            parts.resize(count);
            result = made.layout->HitTestTextRange(start, length, origin.x, origin.y, parts.data(), UINT32(parts.size()), &count);
        }
        winrt::check_hresult(result);
        for (UINT32 i = 0; i < count; ++i)
        {
            auto const& part = parts[i];
            if (part.isTrimmed || part.width <= 0)
            {
                continue;
            }
            double left = part.left;
            double right = left + part.width;
            auto* line = lines.empty() ? nullptr : &lines.back();
            if (line && std::abs(line->y - part.top) < 0.5 && left <= line->x + line->width + 0.5 && right >= line->x - 0.5)
            {
                double end = std::max(right, line->x + line->width);
                line->x = std::min(line->x, left);
                line->width = end - line->x;
                continue;
            }
            lines.push_back({ left, part.top, part.width, part.height });
        }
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
        for (auto& made : kept)
        {
            if (!made.cut && made.width >= text.max_width && made.size.width <= text.max_width &&
                (text.max_lines == 0 || made.size.lines <= text.max_lines))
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
        bool shortened = false;
        if (finite && text.max_lines > 0 && !Fits(layout.get(), text, text.max_width))
        {
            shortened = true;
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
        auto size = SizeOf(layout.get(), text);
        if (!finite)
        {
            DWRITE_TEXT_METRICS metrics{};
            winrt::check_hresult(layout->GetMetrics(&metrics));
            winrt::check_hresult(layout->SetMaxWidth(metrics.widthIncludingTrailingWhitespace));
        }
        if (layout->GetMaxHeight() >= Unbounded)
        {
            winrt::check_hresult(layout->SetMaxHeight(float(size.height + 0.01)));
        }

        Made made;
        made.width = text.max_width;
        made.size = size;
        made.cut = shortened;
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
        bool backwards = StartsRightToLeft(string, m_right_to_left);
        auto key = std::make_tuple(firstFamily, int(firstFace.weight), int(Style(first)), PointsOf(first), wrap, backwards, float(text.line_height));
        auto& format = m_formats[key];
        if (!format)
        {
            winrt::check_hresult(m_factory->CreateTextFormat(firstFamily.c_str(), nullptr, firstFace.weight, Style(first),
                DWRITE_FONT_STRETCH_NORMAL, PointsOf(first), m_locale.c_str(), format.put()));
            winrt::check_hresult(format->SetWordWrapping(wrap ? DWRITE_WORD_WRAPPING_WRAP : DWRITE_WORD_WRAPPING_NO_WRAP));
            winrt::check_hresult(format->SetReadingDirection(
                backwards ? DWRITE_READING_DIRECTION_RIGHT_TO_LEFT : DWRITE_READING_DIRECTION_LEFT_TO_RIGHT));
            if (text.line_height > 0)
            {
                float height = float(text.line_height);
                winrt::check_hresult(format->SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, height, height * firstFace.rise));
            }
        }

        float box = std::isfinite(width) ? float(width) : Unbounded;
        winrt::com_ptr<IDWriteTextLayout> layout;
        winrt::check_hresult(m_factory->CreateTextLayout(string.data(), UINT32(string.size()), format.get(), box, Unbounded, layout.put()));
        DWRITE_TEXT_ALIGNMENT alignment = text.align == LOOM_ALIGN_CENTER ? DWRITE_TEXT_ALIGNMENT_CENTER
                                          : text.align == LOOM_ALIGN_END  ? DWRITE_TEXT_ALIGNMENT_TRAILING
                                                                          : DWRITE_TEXT_ALIGNMENT_LEADING;
        winrt::check_hresult(layout->SetTextAlignment(alignment));
        for (size_t i = 0; i < text.run_count && i < spans.size(); ++i)
        {
            auto const& run = text.runs[i];
            DWRITE_TEXT_RANGE range{ spans[i].start, spans[i].length };
            if (range.length == 0)
            {
                continue;
            }
            auto runFamily = family(run.font);
            auto runWeight = FaceOf(runFamily, Weight(run.font), Style(run.font)).weight;
            if (runFamily != firstFamily || PointsOf(run.font) != PointsOf(first) || runWeight != firstFace.weight ||
                Style(run.font) != Style(first))
            {
                winrt::check_hresult(layout->SetFontFamilyName(runFamily.c_str(), range));
                winrt::check_hresult(layout->SetFontSize(PointsOf(run.font), range));
                winrt::check_hresult(layout->SetFontWeight(runWeight, range));
                winrt::check_hresult(layout->SetFontStyle(Style(run.font), range));
            }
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
