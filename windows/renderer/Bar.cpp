#include <windows.h>
#include <unknwn.h>

#include "Bar.h"

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.UI.h>

#include <dwrite.h>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <string>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::TimeSpan;
    using winrt::Windows::Foundation::Numerics::float2;
    using winrt::Windows::Foundation::Numerics::float3;

    namespace
    {
        constexpr double Across = 12;
        constexpr double Apart = 1;
        constexpr double Button = 12;
        constexpr double Glyph = 8;
        constexpr double GlyphIn = 4;
        constexpr double Inset = 3;
        constexpr double TouchAt = 8;
        constexpr double TouchAcross = 2;
        constexpr double Shortest = 30;
        constexpr double TouchShortest = 32;
        constexpr double Stays[] = { 1.5, 0.5, 3, 2 };
        constexpr double Fade = 0.083;
        constexpr double Widening = 0.167;
        constexpr double WidensAfter = 0.4;
        constexpr double NarrowsAfter = 0.5;
        constexpr double Again = 0.1;
        constexpr float Pressed = 0.875f;

        double Now()
        {
            return std::chrono::duration<double>(std::chrono::steady_clock::now().time_since_epoch()).count();
        }

        TimeSpan Span(double seconds)
        {
            return std::chrono::duration_cast<TimeSpan>(std::chrono::duration<double>(seconds));
        }

        winrt::Windows::UI::Color ToColor(LoomColor c)
        {
            return { uint8_t(c >> 24), uint8_t(c >> 16), uint8_t(c >> 8), uint8_t(c) };
        }

        winrt::com_ptr<IDWriteFontFace> Symbols(float& ascent)
        {
            winrt::com_ptr<IDWriteFactory> factory;
            winrt::check_hresult(
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory), reinterpret_cast<IUnknown**>(factory.put())));
            winrt::com_ptr<IDWriteFontCollection> fonts;
            winrt::check_hresult(factory->GetSystemFontCollection(fonts.put()));
            for (auto name : { L"Segoe Fluent Icons", L"Segoe MDL2 Assets" })
            {
                UINT32 index = 0;
                BOOL exists = FALSE;
                winrt::check_hresult(fonts->FindFamilyName(name, &index, &exists));
                if (!exists)
                {
                    continue;
                }
                winrt::com_ptr<IDWriteFontFamily> family;
                winrt::com_ptr<IDWriteFont> font;
                winrt::com_ptr<IDWriteFontFace> face;
                winrt::check_hresult(fonts->GetFontFamily(index, family.put()));
                winrt::check_hresult(family->GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, font.put()));
                winrt::check_hresult(font->CreateFontFace(face.put()));
                DWRITE_FONT_METRICS metrics;
                face->GetMetrics(&metrics);
                ascent = float(metrics.ascent) / metrics.designUnitsPerEm;
                return face;
            }
            return nullptr;
        }

        winrt::com_ptr<ID2D1PathGeometry> Outline(ID2D1Factory1* factory, IDWriteFontFace* face, UINT32 symbol)
        {
            winrt::com_ptr<ID2D1PathGeometry> path;
            winrt::com_ptr<ID2D1GeometrySink> sink;
            winrt::check_hresult(factory->CreatePathGeometry(path.put()));
            winrt::check_hresult(path->Open(sink.put()));
            UINT16 glyph = 0;
            if (face && SUCCEEDED(face->GetGlyphIndices(&symbol, 1, &glyph)) && glyph != 0)
            {
                winrt::check_hresult(
                    face->GetGlyphRunOutline(float(Glyph), &glyph, nullptr, nullptr, 1, FALSE, FALSE, sink.get()));
            }
            winrt::check_hresult(sink->Close());
            return path;
        }
    }

    BarKit::BarKit(Compositor const& compositor, ID2D1Factory1* factory, Paths const& paths) : compositor(compositor)
    {
        track = compositor.CreateColorBrush();
        thumb = compositor.CreateColorBrush();
        hovered = compositor.CreateColorBrush();
        auto face = Symbols(ascent);
        for (uint32_t i = 0; i < 4; ++i)
        {
            arrows[i] = compositor.CreatePathGeometry(paths(Outline(factory, face.get(), 0xedd9 + i)));
        }
        ascent *= float(Glyph);
    }

    void BarKit::Set(BarLook const& next)
    {
        look = next;
        track.Color(ToColor(look.track));
        thumb.Color(ToColor(look.thumb));
        hovered.Color(ToColor(look.hovered));
        auto linear = compositor.CreateLinearEasingFunction();
        auto quick = compositor.CreateCubicBezierEasingFunction({ 0, 0 }, { 0, 1 });
        auto make = [&](float to, double delay, double duration, CompositionEasingFunction const& easing) {
            auto animation = compositor.CreateScalarKeyFrameAnimation();
            animation.InsertKeyFrame(1, to, easing);
            animation.DelayTime(Span(delay));
            animation.Duration(Span(look.animates ? duration : 0.001));
            return animation;
        };
        for (size_t i = 0; i < hides.size(); ++i)
        {
            hides[i] = make(0, Stays[i], Fade, linear);
        }
        fades = { make(0, NarrowsAfter, Fade, linear), make(1, WidensAfter, Fade, linear) };
        widens = { make(0, NarrowsAfter, Widening, quick), make(1, WidensAfter, Widening, quick) };
    }

    Bar::Bar(BarKit const& kit, ContainerVisual const& content) : m_kit(kit), m_content(content)
    {
        auto const& compositor = kit.compositor;
        m_root = compositor.CreateContainerVisual();
        m_wide = compositor.CreateShapeVisual();
        m_thumb = compositor.CreateShapeVisual();
        m_touch = compositor.CreateSpriteVisual();
        m_root.Children().InsertAtTop(m_wide);
        m_root.Children().InsertAtTop(m_thumb);
        m_root.Children().InsertAtTop(m_touch);
        m_track = compositor.CreateRoundedRectangleGeometry();
        m_track.CornerRadius({ float(Across / 2), float(Across / 2) });
        auto track = compositor.CreateSpriteShape(m_track);
        track.FillBrush(kit.track);
        m_wide.Shapes().Append(track);
        for (auto& arrow : m_arrows)
        {
            arrow = compositor.CreateSpriteShape();
            arrow.FillBrush(kit.thumb);
            arrow.CenterPoint({ float(Glyph / 2), float(Glyph / 2) - kit.ascent });
            m_wide.Shapes().Append(arrow);
        }
        m_line = compositor.CreateRoundedRectangleGeometry();
        auto line = compositor.CreateSpriteShape(m_line);
        line.FillBrush(kit.thumb);
        m_thumb.Shapes().Append(line);
        m_touch.Brush(kit.thumb);
        m_values = compositor.CreatePropertySet();
        m_values.InsertScalar(L"wide", 0);
        m_root.Opacity(0);
        m_wide.Opacity(0);
        Restyle();
    }

    double Bar::Round(double value) const
    {
        return std::floor(value * m_frame.scale + 0.5) / m_frame.scale;
    }

    void Bar::Set(BarFrame const& frame)
    {
        if (m_laid && frame == m_frame)
        {
            return;
        }
        bool turns = !m_laid || frame.across != m_frame.across || frame.left != m_frame.left;
        m_frame = frame;
        m_laid = true;
        bool across = frame.across;
        double viewport = across ? frame.width : frame.height;
        double range = std::max(0.0, frame.max - frame.min);
        double extent = std::max(1.0, viewport + range);
        double aside = Round((across ? frame.height : frame.width) - Across - Apart);
        if (frame.left)
        {
            aside = frame.width - Across - aside;
        }
        double along = Round(frame.start + Apart);
        m_x = across ? along : aside;
        m_y = across ? aside : along;
        m_length = std::max(0.0, Round(viewport - 2 * Apart - frame.start - frame.end));
        double room = m_length - 2 * Button;
        double thumb = std::max(Shortest, Round(room * viewport / extent));
        double touch = std::max(TouchShortest, Round(m_length * viewport / extent));
        m_fits = range > 0 && room > Shortest && thumb <= room;
        m_thumb_length = thumb;
        m_travel = std::max(0.0, room - thumb);

        auto point = [&](double a, double b) { return across ? float2{ float(b), float(a) } : float2{ float(a), float(b) }; };
        m_root.Offset({ float(m_x), float(m_y), 0 });
        m_wide.Size(point(Across, m_length));
        m_track.Size(point(Across, m_length));
        m_thumb.Size(point(Across, thumb));
        m_touch.Size(point(TouchAcross, touch));
        m_arrows[0].Offset(point(GlyphIn / 2, GlyphIn) + float2{ 0, m_kit.ascent });
        m_arrows[1].Offset(point(GlyphIn / 2, m_length - Button) + float2{ 0, m_kit.ascent });
        m_values.InsertScalar(L"thumb", float(thumb - 2 * Inset));
        m_values.InsertVector4(L"range", { float(frame.min), float(std::max(range, 0.001)), float(frame.scale), 0 });
        m_values.InsertVector4(L"rooms", { float(Button), float(room - thumb), 0, float(std::max(0.0, m_length - touch)) });
        if (turns)
        {
            Lay();
        }
        m_thumb.IsVisible(m_fits && m_mouse);
        m_touch.IsVisible(m_fits && !m_mouse);
    }

    void Bar::Lay()
    {
        bool across = m_frame.across;
        m_arrows[0].Geometry(m_kit.arrows[across ? 0 : 2]);
        m_arrows[1].Geometry(m_kit.arrows[across ? 1 : 3]);
        auto express = [&](CompositionObject const& target, wchar_t const* property, std::wstring const& text) {
            auto expression = m_kit.compositor.CreateExpressionAnimation(text);
            expression.SetReferenceParameter(L"v", m_values);
            expression.SetReferenceParameter(L"c", m_content);
            target.StartAnimation(property, expression);
        };
        std::wstring at = across ? L"Clamp((-c.Offset.X-v.range.X)/v.range.Y,0,1)" : L"Clamp((-c.Offset.Y-v.range.X)/v.range.Y,0,1)";
        wchar_t const* moves = across ? L"Offset.X" : L"Offset.Y";
        wchar_t const* still = across ? L"Offset.Y" : L"Offset.X";
        m_thumb.StopAnimation(still);
        m_touch.StopAnimation(still);
        m_thumb.Offset({});
        double touch = m_frame.left ? Across - TouchAt - TouchAcross : TouchAt;
        m_touch.Offset(across ? float3{ 0, float(touch), 0 } : float3{ float(touch), 0, 0 });
        express(m_thumb, moves, L"v.rooms.X+Floor(" + at + L"*v.rooms.Y*v.range.Z+0.5)/v.range.Z");
        express(m_touch, moves, L"v.rooms.Z+Floor(" + at + L"*v.rooms.W*v.range.Z+0.5)/v.range.Z");
        express(m_line, L"Size", across ? L"Vector2(v.thumb,2+4*v.wide)" : L"Vector2(2+4*v.wide,v.thumb)");
        express(m_line, L"Offset", across ? L"Vector2(3,7-4*v.wide)" : m_frame.left ? L"Vector2(3,3)" : L"Vector2(7-4*v.wide,3)");
        express(m_line, L"CornerRadius", across ? L"Vector2(3,1+2*v.wide)" : L"Vector2(1+2*v.wide,3)");
    }

    void Bar::Restyle()
    {
        m_stays = m_over = false;
        m_started = m_ends = 0;
        m_root.StopAnimation(L"Opacity");
        m_wide.StopAnimation(L"Opacity");
        m_values.StopAnimation(L"wide");
        bool always = m_kit.look.always;
        m_root.Opacity(always ? 1.0f : 0.0f);
        m_wide.Opacity(always ? 1.0f : 0.0f);
        m_wide.IsVisible(always);
        m_values.InsertScalar(L"wide", always ? 1.0f : 0.0f);
        m_mouse = always;
        m_thumb.IsVisible(m_fits && m_mouse);
        m_touch.IsVisible(m_fits && !m_mouse);
    }

    void Bar::Show(bool mouse, bool stays, bool ended)
    {
        if (m_kit.look.always)
        {
            return;
        }
        double now = Now();
        bool shown = m_stays || now < m_ends;
        mouse |= shown && m_mouse;
        stays |= m_over;
        if (mouse != m_mouse)
        {
            m_mouse = mouse;
            m_wide.IsVisible(mouse);
            m_thumb.IsVisible(m_fits && mouse);
            m_touch.IsVisible(m_fits && !mouse);
        }
        else if (stays ? m_stays : !ended && !m_stays && shown && now - m_started < Again)
        {
            return;
        }
        m_root.StopAnimation(L"Opacity");
        m_root.Opacity(1);
        m_stays = stays;
        if (!stays)
        {
            int which = (mouse ? 2 : 0) + (ended ? 1 : 0);
            m_root.StartAnimation(L"Opacity", m_kit.hides[which]);
            m_started = now;
            m_ends = now + Stays[which] + (m_kit.look.animates ? Fade : 0);
        }
    }

    void Bar::Widen(bool wide)
    {
        if (wide == m_over || m_kit.look.always)
        {
            return;
        }
        m_over = wide;
        m_wide.StartAnimation(L"Opacity", m_kit.fades[wide]);
        m_values.StartAnimation(L"wide", m_kit.widens[wide]);
    }

    void Bar::Aim(int arrow)
    {
        if (arrow == m_aimed)
        {
            return;
        }
        for (int i = 0; i < 2; ++i)
        {
            if (i == arrow || i == m_aimed)
            {
                m_arrows[i].FillBrush(i == arrow ? m_kit.hovered : m_kit.thumb);
            }
        }
        m_aimed = arrow;
    }

    void Bar::Hover(double x, double y)
    {
        double aside = m_frame.across ? y - m_y : x - m_x;
        double along = m_frame.across ? x - m_x : y - m_y;
        bool over = aside >= 0 && aside < Across && along >= 0 && along < m_length;
        over |= m_held != BarPart::None;
        Widen(over);
        Show(true, false);
        if (m_held == BarPart::None)
        {
            Aim(!over ? -1 : along < Button ? 0 : along >= m_length - Button ? 1 : -1);
        }
    }

    double Bar::Along(double x, double y) const
    {
        return m_frame.across ? x - m_x : y - m_y;
    }

    double Bar::Dragged(double by) const
    {
        return m_travel > 0 ? by / m_travel * (m_frame.max - m_frame.min) : 0;
    }

    BarPart Bar::At(double x, double y, double at) const
    {
        double aside = m_frame.across ? y - m_y : x - m_x;
        double along = Along(x, y);
        if (!m_mouse || aside < 0 || aside >= Across || along < 0 || along >= m_length)
        {
            return BarPart::None;
        }
        if (along < Button)
        {
            return BarPart::Back;
        }
        if (along >= m_length - Button)
        {
            return BarPart::Forward;
        }
        double thumb = Button + Round(std::clamp((at - m_frame.min) / std::max(0.001, m_frame.max - m_frame.min), 0.0, 1.0) * m_travel);
        return m_fits && along >= thumb && along < thumb + m_thumb_length ? BarPart::Thumb
            : along < (m_fits ? thumb : m_length / 2)                     ? BarPart::Before
                                                                          : BarPart::After;
    }

    void Bar::Hold(BarPart part)
    {
        m_held = part;
        m_arrows[0].Scale(part == BarPart::Back ? float2{ Pressed, Pressed } : float2{ 1, 1 });
        m_arrows[1].Scale(part == BarPart::Forward ? float2{ Pressed, Pressed } : float2{ 1, 1 });
        if (part != BarPart::None)
        {
            Aim(part == BarPart::Back ? 0 : part == BarPart::Forward ? 1 : -1);
        }
    }

    void Bar::Leave()
    {
        if (m_held != BarPart::None)
        {
            return;
        }
        Widen(false);
        Aim(-1);
        if (m_mouse && (m_stays || Now() < m_ends))
        {
            Show(true, false, true);
        }
    }
}
