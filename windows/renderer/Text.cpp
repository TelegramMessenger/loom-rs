#include <windows.h>

#include "Text.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <mutex>
#include <vector>

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.System.UserProfile.h>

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

        winrt::com_ptr<IDWriteFactory5> Factory()
        {
            winrt::com_ptr<IDWriteFactory5> factory;
            winrt::check_hresult(
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory5), reinterpret_cast<IUnknown**>(factory.put())));
            return factory;
        }

        bool IsEastern(std::wstring const& language)
        {
            auto first = language.substr(0, language.find(L'-'));
            return first == L"zh" || first == L"ja" || first == L"ko";
        }

        bool HasEasternLetters(std::wstring_view words)
        {
            return std::any_of(words.begin(), words.end(), [](wchar_t c) {
                return c >= 0x1100 && (c <= 0x11ff || (c >= 0x3040 && c <= 0x9fff) || (c >= 0xa960 && c <= 0xa97f) || (c >= 0xac00 && c <= 0xd7ff) ||
                    (c >= 0xd840 && c <= 0xd8bf) || (c >= 0xf900 && c <= 0xfaff) || (c >= 0xff66 && c <= 0xffdc));
            });
        }

        std::mutex files_lock;
        std::shared_ptr<FontFiles const> files_in_use;

        bool Holds(IDWriteFontCollection* collection, std::wstring const& name)
        {
            UINT32 index = 0;
            BOOL exists = FALSE;
            return SUCCEEDED(collection->FindFamilyName(name.c_str(), &index, &exists)) && exists;
        }

        std::vector<std::wstring> Split(std::wstring const& names)
        {
            std::vector<std::wstring> each;
            for (size_t from = 0; from <= names.size();)
            {
                size_t to = std::min(names.find(L',', from), names.size());
                size_t first = names.find_first_not_of(L' ', from);
                if (first < to)
                {
                    each.push_back(names.substr(first, names.find_last_not_of(L' ', to - 1) - first + 1));
                }
                from = to + 1;
            }
            return each;
        }

        constexpr DWRITE_GLYPH_IMAGE_FORMATS Painted = DWRITE_GLYPH_IMAGE_FORMATS_COLR | DWRITE_GLYPH_IMAGE_FORMATS_SVG |
            DWRITE_GLYPH_IMAGE_FORMATS_PNG | DWRITE_GLYPH_IMAGE_FORMATS_JPEG | DWRITE_GLYPH_IMAGE_FORMATS_TIFF |
            DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8;

        constexpr DWRITE_GLYPH_IMAGE_FORMATS Pictures = DWRITE_GLYPH_IMAGE_FORMATS_PNG | DWRITE_GLYPH_IMAGE_FORMATS_JPEG |
            DWRITE_GLYPH_IMAGE_FORMATS_TIFF | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8;

        DWRITE_FONT_WEIGHT Weight(LoomFont const& font)
        {
            return DWRITE_FONT_WEIGHT(font.weight == 0 ? 400 : std::clamp(font.weight, 1u, 999u));
        }

        DWRITE_FONT_STYLE Style(LoomFont const& font)
        {
            return (font.flags & LOOM_FONT_ITALIC) ? DWRITE_FONT_STYLE_ITALIC : DWRITE_FONT_STYLE_NORMAL;
        }

        double SizeAsked(LoomFont const& font)
        {
            return font.size > 0 ? font.size : 15.0;
        }

        class Probe final : public IDWriteTextRenderer
        {
        public:
            explicit Probe(IDWriteFactory4* factory) : m_factory(factory) {}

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
                if (colored != bounds)
                {
                    return S_OK;
                }
                winrt::com_ptr<IDWriteColorGlyphRunEnumerator1> layers;
                if (m_factory->TranslateColorGlyphRun({ x, y }, run, description, Painted, mode, nullptr, 0, layers.put()) != S_OK)
                {
                    return S_OK;
                }
                colored = true;
                BOOL more = FALSE;
                while (bounds && SUCCEEDED(layers->MoveNext(&more)) && more)
                {
                    DWRITE_COLOR_GLYPH_RUN1 const* layer = nullptr;
                    if (FAILED(layers->GetCurrentRun(&layer)))
                    {
                        break;
                    }
                    if (layer->glyphImageFormat & Pictures)
                    {
                        MeasurePictures(layer->baselineOriginX, layer->baselineOriginY, &layer->glyphRun, layer->glyphImageFormat);
                    }
                    else
                    {
                        Measure(layer->baselineOriginX, layer->baselineOriginY, &layer->glyphRun);
                    }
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

            void MeasurePictures(float x, float y, DWRITE_GLYPH_RUN const* run, DWRITE_GLYPH_IMAGE_FORMATS format)
            {
                winrt::com_ptr<IDWriteFontFace4> face;
                if (!run->fontFace || FAILED(run->fontFace->QueryInterface(face.put())))
                {
                    return;
                }
                bool rtl = (run->bidiLevel & 1) != 0;
                float pen = x;
                for (UINT32 i = 0; i < run->glyphCount; ++i)
                {
                    float advance = run->glyphAdvances ? run->glyphAdvances[i] : 0;
                    float shift = run->glyphOffsets ? run->glyphOffsets[i].advanceOffset : 0;
                    float rise = run->glyphOffsets ? run->glyphOffsets[i].ascenderOffset : 0;
                    float origin = rtl ? pen - advance - shift : pen + shift;
                    pen += rtl ? -advance : advance;
                    DWRITE_GLYPH_IMAGE_DATA image{};
                    void* held = nullptr;
                    if (FAILED(face->GetGlyphImageData(run->glyphIndices[i], UINT32(std::lround(run->fontEmSize)), format, &image, &held)))
                    {
                        continue;
                    }
                    if (image.pixelsPerEm > 0)
                    {
                        float k = run->fontEmSize / float(image.pixelsPerEm);
                        float l = origin - float(image.horizontalLeftOrigin.x) * k;
                        float t = y - rise - float(image.horizontalLeftOrigin.y) * k;
                        Add(l, t, l + float(image.pixelSize.width) * k, t + float(image.pixelSize.height) * k);
                    }
                    if (held)
                    {
                        face->ReleaseGlyphImageData(held);
                    }
                }
            }

        private:
            IDWriteFactory4* m_factory;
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

        WORD DirectionOfPair(wchar_t high, wchar_t low)
        {
            uint32_t point = 0x10000 + ((uint32_t(high) - 0xd800) << 10) + (uint32_t(low) - 0xdc00);
            auto within = [point](uint32_t from, uint32_t to) { return point >= from && point < to; };
            bool backwards = within(0x10800, 0x11000) || within(0x1e800, 0x1f000);
            bool symbol = within(0x1f000, 0x1f100) || within(0x1f300, 0x1fc00);
            return backwards ? C2_RIGHTTOLEFT : symbol ? C2_OTHERNEUTRAL : C2_LEFTTORIGHT;
        }

        bool StartsRightToLeft(std::wstring const& string, bool otherwise)
        {
            std::vector<WORD> types(string.size());
            if (string.empty() || !GetStringTypeW(CT_CTYPE2, string.data(), int(string.size()), types.data()))
            {
                return otherwise;
            }
            for (size_t i = 0; i < types.size(); ++i)
            {
                WORD type = types[i];
                if (i + 1 < types.size() && IS_SURROGATE_PAIR(string[i], string[i + 1]))
                {
                    type = DirectionOfPair(string[i], string[i + 1]);
                    ++i;
                }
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

        bool OnTheRight(LoomText const& text, bool backwards)
        {
            return text.align == LOOM_ALIGN_NATURAL ? backwards : (text.align == LOOM_ALIGN_END) != text.right_to_left;
        }

        std::vector<DWRITE_HIT_TEST_METRICS> PartsOf(IDWriteTextLayout* layout, UINT32 start, UINT32 length, D2D1_POINT_2F origin)
        {
            UINT32 count = 0;
            std::vector<DWRITE_HIT_TEST_METRICS> parts(8);
            auto result = layout->HitTestTextRange(start, length, origin.x, origin.y, parts.data(), UINT32(parts.size()), &count);
            if (result == E_NOT_SUFFICIENT_BUFFER)
            {
                parts.resize(count);
                result = layout->HitTestTextRange(start, length, origin.x, origin.y, parts.data(), UINT32(parts.size()), &count);
            }
            winrt::check_hresult(result);
            parts.resize(count);
            return parts;
        }

        double LineEndOf(
            IDWriteTextLayout* layout, LoomText const& text, double width, std::vector<DWRITE_LINE_METRICS> const& lines, size_t last)
        {
            bool backwards = layout->GetReadingDirection() == DWRITE_READING_DIRECTION_RIGHT_TO_LEFT;
            if (text.align == LOOM_ALIGN_CENTER || OnTheRight(text, backwards) != text.right_to_left)
            {
                return INFINITY;
            }
            if (lines.size() == 1)
            {
                return width;
            }
            UINT32 start = 0;
            for (size_t i = 0; i < last; ++i)
            {
                start += lines[i].length;
            }
            auto const& line = lines[last];
            UINT32 length = line.isTrimmed ? line.length : line.length - line.trailingWhitespaceLength;
            if (length == 0)
            {
                return 0;
            }
            double left = INFINITY;
            double right = -INFINITY;
            for (auto const& part : PartsOf(layout, start, length, {}))
            {
                left = std::min(left, double(part.left));
                right = std::max(right, double(part.left) + part.width);
            }
            return right - left;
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
        look.right_to_left = text.right_to_left;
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
        text.right_to_left = right_to_left;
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
        std::lock_guard lock(files_lock);
        return { L"Segoe UI", Holds(collection.get(), L"Cascadia Mono") ? L"Cascadia Mono" : L"Consolas", files_in_use };
    }

    bool Fonts::Use(std::wstring const& folder, std::vector<std::wstring> const& files)
    {
        auto factory = Factory();
        auto made = std::make_shared<FontFiles>();
        for (auto const& path : files)
        {
            winrt::com_ptr<IDWriteFontFile> file;
            winrt::com_ptr<IDWriteFontSetBuilder1> builder;
            winrt::com_ptr<IDWriteFontSet> set;
            FontFile font{ path };
            auto full = folder + (folder.empty() || folder.back() == L'\\' || folder.back() == L'/' ? L"" : L"\\") + path;
            winrt::check_hresult(factory->CreateFontSetBuilder(builder.put()));
            if (FAILED(factory->CreateFontFileReference(full.c_str(), nullptr, file.put())) || FAILED(builder->AddFontFile(file.get())))
            {
                return false;
            }
            winrt::check_hresult(builder->CreateFontSet(set.put()));
            winrt::check_hresult(factory->CreateFontCollectionFromFontSet(set.get(), font.collection.put()));
            made->push_back(std::move(font));
        }
        std::lock_guard lock(files_lock);
        files_in_use = std::move(made);
        return true;
    }

    double TextPoints(double points, double text_scale)
    {
        if (text_scale == 1 || points <= 0)
        {
            return points;
        }
        double from = std::max(points, 1.0);
        return from + std::max(18 - std::exp(1.0) * std::log(from), 0.0) * (text_scale - 1);
    }

    Locales Locales::Of(std::vector<std::wstring> const& languages)
    {
        Locales locales;
        wchar_t regional[LOCALE_NAME_MAX_LENGTH]{};
        if (!languages.empty())
        {
            locales.first = languages.front();
        }
        else if (GetUserDefaultLocaleName(regional, LOCALE_NAME_MAX_LENGTH) > 0)
        {
            locales.first = regional;
        }
        else
        {
            locales.first = L"en-us";
        }
        auto eastern = std::find_if(languages.begin(), languages.end(), IsEastern);
        if (eastern != languages.end() && eastern != languages.begin())
        {
            locales.eastern = *eastern;
        }
        return locales;
    }

    Locales const& Locales::User()
    {
        static Locales const locales = [] {
            std::vector<std::wstring> languages;
            try
            {
                for (auto const& language : winrt::Windows::System::UserProfile::GlobalizationPreferences::Languages())
                {
                    languages.emplace_back(language);
                }
            }
            catch (winrt::hresult_error const&)
            {
            }
            return Of(languages);
        }();
        return locales;
    }

    Texts::Texts(Fonts fonts, Locales locales) : m_factory(Factory()), m_fonts(std::move(fonts)), m_locales(std::move(locales))
    {
        winrt::check_hresult(m_factory->GetSystemFontCollection(m_collection.put()));
    }

    winrt::com_ptr<IDWriteTextLayout> Texts::Layout(LoomText const& text)
    {
        return Make(text).layout;
    }

    void Texts::Renew(Fonts fonts)
    {
        m_fonts = std::move(fonts);
        m_families.clear();
        m_faces.clear();
        m_formats.clear();
        m_kept.clear();
    }

    bool Texts::Enlarge(double text_scale)
    {
        if (m_text_scale == text_scale)
        {
            return false;
        }
        m_text_scale = text_scale;
        m_kept.clear();
        return true;
    }

    double Texts::TextScale() const
    {
        return m_text_scale;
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

    void Texts::Measure(LoomText const& text, LoomTextSize& size)
    {
        size = Make(text).size;
    }

    bool Texts::TitlesIn(LoomFont const& font)
    {
        std::string_view family(font.family.data, font.family.size);
        if (family == m_title_family && font.size == m_title_font.size && font.weight == m_title_font.weight && font.flags == m_title_font.flags)
        {
            return false;
        }
        m_title_family = family;
        m_title_font = font;
        m_title_font.family = { m_title_family.data(), m_title_family.size() };
        bool any = false;
        for (auto& titles : m_titles)
        {
            for (auto const& [title, named] : titles)
            {
                Forget(named.text.layout);
                any = true;
            }
            titles.clear();
        }
        return any;
    }

    LoomText const& Texts::Title(std::string_view title, bool right_to_left, LoomTextSize& size)
    {
        auto [found, fresh] = m_titles[right_to_left].try_emplace(std::string(title));
        auto& named = found->second;
        if (fresh)
        {
            named.run.text = { found->first.data(), found->first.size() };
            named.run.font = m_title_font;
            named.run.color = 0xff000000;
            named.text.layout = ~uint64_t(0) - m_titles[0].size() - m_titles[1].size();
            named.text.right_to_left = right_to_left;
            named.text.max_width = INFINITY;
            named.text.runs = &named.run;
            named.text.run_count = 1;
            named.text.max_lines = 1;
        }
        Measure(named.text, size);
        return named.text;
    }

    LoomText const& Texts::Glyph(std::string_view glyph, std::string_view family, double size, LoomColor color)
    {
        std::string key;
        key.reserve(glyph.size() + family.size() + 24);
        key.append(glyph).append(1, '\0').append(family).append(1, '\0').append(std::to_string(size));
        auto [found, fresh] = m_glyphs.try_emplace(std::move(key));
        auto& named = found->second;
        if (fresh)
        {
            auto const* kept = found->first.data();
            named.run.text = { kept, glyph.size() };
            named.run.font = { { kept + glyph.size() + 1, family.size() }, size, 400, 0 };
            named.text.layout = ~uint64_t(0) - (uint64_t(1) << 32) - m_glyphs.size();
            named.text.max_width = INFINITY;
            named.text.runs = &named.run;
            named.text.run_count = 1;
            named.text.max_lines = 1;
            named.text.align = LOOM_ALIGN_CENTER;
        }
        double box = size * Growth(named.run.font);
        named.text.bounds = { 0, 0, box, box };
        named.run.color = color | 0xff000000u;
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

    double Texts::OriginOf(IDWriteTextLayout* layout, LoomText const& text, double width)
    {
        double room = width - layout->GetMaxWidth();
        if (text.align == LOOM_ALIGN_CENTER)
        {
            return room / 2;
        }
        return OnTheRight(text, layout->GetReadingDirection() == DWRITE_READING_DIRECTION_RIGHT_TO_LEFT) ? room : 0;
    }

    D2D1_POINT_2F Texts::Origin(Made const& made, LoomText const& text, LoomPoint size)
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
        bool colored = Colored(text);
        auto& made = Make(text);
        auto* layout = made.layout.get();
        if (!made.inked)
        {
            Probe probe(m_factory.get());
            probe.colored = colored;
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
        winrt::com_ptr<ID2D1SolidColorBrush> hidden;
        for (size_t i = 0; i < text.run_count && i < made.spans.size(); ++i)
        {
            if (!(text.runs[i].flags & LOOM_RUN_SPOILER) || made.spans[i].length == 0)
            {
                continue;
            }
            if (!hidden)
            {
                winrt::check_hresult(context->CreateSolidColorBrush(D2D1::ColorF(0, 0.0f), hidden.put()));
            }
            winrt::check_hresult(layout->SetDrawingEffect(hidden.get(), { made.spans[i].start, made.spans[i].length }));
            effects = true;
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
            bool glyph = bitmap && !bitmap->glyph.empty() && bitmap->size > 0;
            if (!bitmap || (!glyph && (bitmap->width == 0 || bitmap->height == 0)))
            {
                continue;
            }
            FLOAT px = 0;
            FLOAT py = 0;
            DWRITE_HIT_TEST_METRICS hit{};
            winrt::check_hresult(layout->HitTestTextPosition(made.spans[i].start, FALSE, &px, &py, &hit));
            if (hit.isTrimmed)
            {
                continue;
            }
            if (glyph)
            {
                auto mark = Glyph(bitmap->glyph, bitmap->family, bitmap->size, run.color);
                LoomRun inked = *mark.runs;
                inked.color = run.color;
                mark.runs = &inked;
                double box = mark.bounds.width;
                double side = std::min(hit.width, hit.height);
                if (!(box > 0) || !(side > 0))
                {
                    continue;
                }
                D2D1_MATRIX_3X2_F saved;
                context->GetTransform(&saved);
                float left = at.x + x + hit.left + float((hit.width - side) / 2);
                float top = at.y + hit.top + float((hit.height - side) / 2);
                context->SetTransform(D2D1::Matrix3x2F::Scale(float(side / box), float(side / box)) * D2D1::Matrix3x2F::Translation(left, top) * saved);
                Draw(context, mark, { box, box }, { 0, 0 }, false, {});
                context->SetTransform(saved);
                continue;
            }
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

    void Texts::Spoilers(LoomText const& text, LoomPoint size, std::vector<std::pair<LoomRect, LoomColor>>& lines)
    {
        auto& made = Make(text);
        auto origin = Origin(made, text, size);
        for (size_t i = 0; i < text.run_count && i < made.spans.size(); ++i)
        {
            if (!(text.runs[i].flags & LOOM_RUN_SPOILER) || made.spans[i].length == 0)
            {
                continue;
            }
            for (auto const& part : PartsOf(made.layout.get(), made.spans[i].start, made.spans[i].length, origin))
            {
                if (part.isTrimmed || part.width <= 0)
                {
                    continue;
                }
                double left = part.left;
                double right = left + part.width;
                auto* line = lines.empty() ? nullptr : &lines.back();
                if (line && line->second == text.runs[i].color && std::abs(line->first.y - part.top) < 0.5 &&
                    left <= line->first.x + line->first.width + 0.5 && right >= line->first.x - 0.5)
                {
                    double end = std::max(right, line->first.x + line->first.width);
                    line->first.x = std::min(line->first.x, left);
                    line->first.width = end - line->first.x;
                    line->first.height = std::max(line->first.height, double(part.height));
                    continue;
                }
                lines.push_back({ { left, part.top, part.width, part.height }, text.runs[i].color });
            }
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
        uint32_t until = start;
        for (size_t i = run; i < last; ++i)
        {
            until = std::max(until, made.spans[i].start + made.spans[i].length);
        }
        auto origin = Origin(made, text, size);
        for (auto const& part : PartsOf(made.layout.get(), start, until - start, origin))
        {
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
        if (text.max_lines > 0 && !Fits(layout.get(), text, text.max_width))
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
                        if (span.start >= from && span.start + span.length <= to)
                        {
                            cutSpans.push_back({ from, 0 });
                            continue;
                        }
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
            float room_to_round = shortened ? 1.0f : 0.0f;
            winrt::check_hresult(layout->SetMaxWidth(metrics.widthIncludingTrailingWhitespace + room_to_round));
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

    std::wstring Texts::FamilyOf(LoomFont const& font) const
    {
        if (font.flags & LOOM_FONT_MONOSPACED)
        {
            return m_fonts.monospaced;
        }
        return font.family.size > 0 ? Wide(font.family) : m_fonts.family;
    }

    std::wstring Texts::XamlFamilyOf(LoomFont const& font) const
    {
        std::wstring names;
        for (auto const& family : FamiliesOf(FamilyOf(font)).all)
        {
            names += names.empty() ? L"" : L", ";
            names += family.file.empty() ? family.name : L"ms-appx:///" + family.file + L"#" + family.name;
        }
        return names;
    }

    bool Texts::Find(std::wstring const& name, Family& family) const
    {
        family.name = name;
        if (m_fonts.files)
        {
            for (auto const& file : *m_fonts.files)
            {
                if (Holds(file.collection.get(), name))
                {
                    family.file = file.path;
                    std::replace(family.file.begin(), family.file.end(), L'\\', L'/');
                    family.collection = file.collection;
                    return true;
                }
            }
        }
        family.collection = m_collection;
        return Holds(m_collection.get(), name);
    }

    winrt::com_ptr<IDWriteFontFallback> Texts::FallbackTo(std::vector<Family> const& families) const
    {
        winrt::com_ptr<IDWriteFontFallbackBuilder> builder;
        winrt::com_ptr<IDWriteFontFallback> otherwise;
        winrt::com_ptr<IDWriteFontFallback> made;
        winrt::check_hresult(m_factory->CreateFontFallbackBuilder(builder.put()));
        DWRITE_UNICODE_RANGE const all{ 0, 0x10ffff };
        for (size_t i = 1; i < families.size(); ++i)
        {
            wchar_t const* name = families[i].name.c_str();
            winrt::check_hresult(builder->AddMapping(&all, 1, &name, 1, families[i].collection.get()));
        }
        winrt::check_hresult(m_factory->GetSystemFontFallback(otherwise.put()));
        winrt::check_hresult(builder->AddMappings(otherwise.get()));
        winrt::check_hresult(builder->CreateFontFallback(made.put()));
        return made;
    }

    Texts::Families const& Texts::FamiliesOf(std::wstring const& names) const
    {
        auto [found, fresh] = m_families.try_emplace(names);
        auto& families = found->second;
        if (fresh)
        {
            auto each = Split(names);
            for (auto const& name : each)
            {
                Family family;
                if (Find(name, family))
                {
                    families.all.push_back(std::move(family));
                }
            }
            if (families.all.empty())
            {
                families.all.push_back({ each.empty() ? m_fonts.family : each.front(), {}, m_collection });
            }
            if (families.all.size() > 1)
            {
                families.fallback = FallbackTo(families.all);
            }
        }
        return families;
    }

    float Texts::PointsOf(LoomFont const& font) const
    {
        return float(TextPoints(SizeAsked(font), m_text_scale));
    }

    double Texts::Growth(LoomFont const& font) const
    {
        return TextPoints(SizeAsked(font), m_text_scale) / SizeAsked(font);
    }

    winrt::com_ptr<IDWriteTextLayout> Texts::Build(
        LoomText const& text, std::wstring const& string, std::vector<Span> const& spans, double width, bool wrap) const
    {
        LoomFont first{};
        if (text.run_count > 0)
        {
            first = text.runs[0].font;
        }
        auto firstFamily = FamilyOf(first);
        auto fallback = FamiliesOf(firstFamily).fallback;
        double line_height = text.line_height * Growth(first);
        auto firstFace = FaceOf(firstFamily, Weight(first), Style(first));
        bool backwards = StartsRightToLeft(string, text.right_to_left);
        bool eastern = !m_locales.eastern.empty() && HasEasternLetters(string);
        auto key = std::make_tuple(
            firstFamily, int(firstFace.weight), int(Style(first)), PointsOf(first), wrap, backwards, float(line_height), eastern);
        auto& format = m_formats[key];
        if (!format)
        {
            auto const& family = FamiliesOf(firstFamily).First();
            winrt::check_hresult(m_factory->CreateTextFormat(family.name.c_str(), family.collection.get(), firstFace.weight, Style(first),
                DWRITE_FONT_STRETCH_NORMAL, PointsOf(first), (eastern ? m_locales.eastern : m_locales.first).c_str(), format.put()));
            winrt::check_hresult(format->SetWordWrapping(wrap ? DWRITE_WORD_WRAPPING_WRAP : DWRITE_WORD_WRAPPING_NO_WRAP));
            winrt::check_hresult(format->SetReadingDirection(
                backwards ? DWRITE_READING_DIRECTION_RIGHT_TO_LEFT : DWRITE_READING_DIRECTION_LEFT_TO_RIGHT));
            if (line_height > 0)
            {
                float height = float(line_height);
                winrt::check_hresult(format->SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, height, height * firstFace.rise));
            }
        }

        float box = std::isfinite(width) ? float(width) : Unbounded;
        winrt::com_ptr<IDWriteTextLayout> layout;
        winrt::check_hresult(m_factory->CreateTextLayout(string.data(), UINT32(string.size()), format.get(), box, Unbounded, layout.put()));
        DWRITE_TEXT_ALIGNMENT alignment = text.align == LOOM_ALIGN_CENTER             ? DWRITE_TEXT_ALIGNMENT_CENTER
                                          : OnTheRight(text, backwards) == backwards ? DWRITE_TEXT_ALIGNMENT_LEADING
                                                                                     : DWRITE_TEXT_ALIGNMENT_TRAILING;
        winrt::check_hresult(layout->SetTextAlignment(alignment));
        for (size_t i = 0; i < text.run_count && i < spans.size(); ++i)
        {
            auto const& run = text.runs[i];
            DWRITE_TEXT_RANGE range{ spans[i].start, spans[i].length };
            if (range.length == 0)
            {
                continue;
            }
            auto runFamily = FamilyOf(run.font);
            auto runWeight = FaceOf(runFamily, Weight(run.font), Style(run.font)).weight;
            if (runFamily != firstFamily || PointsOf(run.font) != PointsOf(first) || runWeight != firstFace.weight ||
                Style(run.font) != Style(first))
            {
                auto const& families = FamiliesOf(runFamily);
                winrt::check_hresult(layout->SetFontCollection(families.First().collection.get(), range));
                winrt::check_hresult(layout->SetFontFamilyName(families.First().name.c_str(), range));
                if (!fallback)
                {
                    fallback = families.fallback;
                }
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
                double growth = Growth(run.font);
                image.attach(new Inline(float(run.image_size.x * growth), float(run.image_size.y * growth)));
                winrt::check_hresult(layout->SetInlineObject(image.get(), range));
            }
        }
        if (fallback)
        {
            winrt::check_hresult(layout.as<IDWriteTextLayout2>()->SetFontFallback(fallback.get()));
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

    winrt::com_ptr<IDWriteFont> Texts::Closest(Family const& family, DWRITE_FONT_WEIGHT weight, DWRITE_FONT_STYLE style)
    {
        UINT32 index = 0;
        BOOL exists = FALSE;
        winrt::com_ptr<IDWriteFontFamily> fonts;
        if (FAILED(family.collection->FindFamilyName(family.name.c_str(), &index, &exists)) || !exists ||
            FAILED(family.collection->GetFontFamily(index, fonts.put())))
        {
            return nullptr;
        }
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
        return below ? below : above;
    }

    Texts::Face Texts::FaceOf(std::wstring const& names, DWRITE_FONT_WEIGHT weight, DWRITE_FONT_STYLE style) const
    {
        auto key = std::make_tuple(names, int(weight), int(style));
        auto found = m_faces.find(key);
        if (found != m_faces.end())
        {
            return found->second;
        }
        Face face{ weight, 0.8f };
        auto const& families = FamiliesOf(names);
        if (auto chosen = Closest(families.First(), weight, style))
        {
            DWRITE_FONT_METRICS metrics{};
            chosen->GetMetrics(&metrics);
            face.weight = chosen->GetWeight();
            if (metrics.ascent + metrics.descent > 0)
            {
                face.rise = float(metrics.ascent) / float(metrics.ascent + metrics.descent);
            }
        }
        for (auto const& family : families.all)
        {
            auto font = Closest(family, weight, style);
            BOOL letters = FALSE;
            if (font && SUCCEEDED(font->HasCharacter(L'x', &letters)) && letters)
            {
                face.weight = font->GetWeight();
                break;
            }
        }
        m_faces.emplace(std::move(key), face);
        return face;
    }

    LoomTextSize Texts::SizeOf(IDWriteTextLayout* layout, LoomText const& text) const
    {
        DWRITE_TEXT_METRICS metrics{};
        winrt::check_hresult(layout->GetMetrics(&metrics));
        UINT32 count = metrics.lineCount;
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
        size.line_end = shown > 0 ? LineEndOf(layout, text, metrics.width, lines, shown - 1) : 0;
        return size;
    }
}
