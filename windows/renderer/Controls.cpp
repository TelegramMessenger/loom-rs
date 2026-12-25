#include <windows.h>
#include <unknwn.h>

#include "Controls.h"

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.UI.h>

#include <algorithm>
#include <chrono>
#include <cmath>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::TimeSpan;
    using winrt::Windows::Foundation::Numerics::float2;
    using winrt::Windows::Foundation::Numerics::float3;

    namespace
    {
        constexpr double SwitchWide = 40;
        constexpr double SwitchHigh = 20;
        constexpr double KnobCell = 20;
        constexpr double KnobCorner = 7;
        constexpr double KnobOut = 1;
        constexpr float KnobAside = 1;
        constexpr float KnobPressedAside = 3;
        constexpr double SliderLong = 160;
        constexpr double SliderHigh = 32;
        constexpr double TrackHigh = 4;
        constexpr double Thumb = 18;
        constexpr double ThumbOuter = 22;
        constexpr double ThumbLine = 1;
        constexpr double ThumbRoom = 24;
        constexpr double TickMarkHigh = 4;
        constexpr double TickMarkAway = 4;
        constexpr double TickMarkGap = 20;
        constexpr double MostTickMarks = 1e9;
        constexpr double Slight = 1e-6;
        constexpr double Dot = 12;
        constexpr float DotRests = 0.86f;
        constexpr float DotHovered = 1.167f;
        constexpr float DotPressed = 0.71f;
        constexpr double BarHigh = 3;
        constexpr double BarTrack = 1;
        constexpr double Ring = 80;
        constexpr double RingRadius = 35;
        constexpr double RingLine = 7.5;
        constexpr double Turn = 2;
        constexpr double SegmentHigh = 32;
        constexpr double SegmentPad = 12;
        constexpr double SegmentCorner = 4;
        constexpr double MarkWide = 16;
        constexpr double MarkHigh = 3;
        constexpr double MarkUp = 1;
        constexpr double Boxed = 20;
        constexpr double BoxCorner = 4;
        constexpr float TickLine = 1.225f;
        constexpr double TickDown = 1;
        constexpr double Chosen = 12;
        constexpr float ChosenHovered = 14.0f / 12;
        constexpr float ChosenPressed = 10.0f / 12;
        constexpr double Choosing = 10;
        constexpr float ChoosingStarts = 0.4f;
        constexpr double FieldHigh = 32;
        constexpr double FieldLeast = 64;
        constexpr double FieldLead = 12;
        constexpr double FieldTop = 5;
        constexpr double FieldBottom = 7;
        constexpr double FieldEnd = 38;
        constexpr double FieldCorner = 4;
        constexpr double Glyph = 12;
        constexpr double GlyphEnd = 14;
        constexpr float GlyphSinks = 1.875f;
        constexpr float GlyphSprings = -0.75f;
        constexpr double Sinks = 0.15;
        constexpr double Springs = 0.3167;
        constexpr float SpringsAt = 0.2632f;
        constexpr double Ticks = 0.3167;
        constexpr double Unticks = 0.0667;
        constexpr double Faster = 0.083;
        constexpr double Fast = 0.167;
        constexpr double Normal = 0.25;
        constexpr double Slides = 0.367;

        enum
        {
            Rests,
            Hovered,
            Pressed,
            Disabled,
        };

        TimeSpan Span(double seconds)
        {
            return std::chrono::duration_cast<TimeSpan>(std::chrono::duration<double>(seconds));
        }

        winrt::Windows::UI::Color ToColor(LoomColor c)
        {
            return { uint8_t(c >> 24), uint8_t(c >> 16), uint8_t(c >> 8), uint8_t(c) };
        }

        LoomColor Faded(LoomColor color, double by)
        {
            return (color & 0xffffffu) | uint32_t(std::lround(double(color >> 24) * by)) << 24;
        }

        bool Mirrors(LoomControlKind kind)
        {
            return kind == LOOM_CONTROL_SWITCH || kind == LOOM_CONTROL_SLIDER || kind == LOOM_CONTROL_PROGRESS;
        }
    }

    ControlLook ControlLook::Light(LoomColor accent)
    {
        ControlLook look;
        look.accent = { accent, Faded(accent, 0.9), Faded(accent, 0.8), 0x37000000 };
        look.hollow = { 0x06000000, 0x0f000000, 0x18000000, 0x00ffffff };
        look.hollow_line = { 0x72000000, 0x37000000 };
        look.knob_off = { 0x9e000000, 0x5c000000 };
        look.knob_on = { 0xffffffff, 0xffffffff };
        look.track = { 0x72000000, 0x51000000 };
        look.text = { 0xe4000000, 0x5c000000 };
        look.edge = { 0x29000000, 0x0f000000 };
        look.dot_edge = { 0x66000000, 0x14ffffff };
        look.field = { 0xb3ffffff, 0x80f9f9f9, 0x4df9f9f9, 0x4df9f9f9 };
        look.secondary = 0x9e000000;
        look.mark_pressed = 0xb3ffffff;
        look.thumb = 0xffffffff;
        look.line = 0x72000000;
        look.frame = 0x06000000;
        look.frame_line = 0x0f000000;
        look.tile = 0xb3ffffff;
        look.hovered = 0x09000000;
        look.pressed = 0x06000000;
        look.edge_below = true;
        return look;
    }

    ControlLook ControlLook::Dark(LoomColor accent)
    {
        ControlLook look;
        look.accent = { accent, Faded(accent, 0.9), Faded(accent, 0.8), 0x28ffffff };
        look.hollow = { 0x19000000, 0x0bffffff, 0x12ffffff, 0x00ffffff };
        look.hollow_line = { 0x8bffffff, 0x28ffffff };
        look.knob_off = { 0xc5ffffff, 0x5dffffff };
        look.knob_on = { 0xff000000, 0x87ffffff };
        look.track = { 0x8bffffff, 0x3fffffff };
        look.text = { 0xffffffff, 0x5dffffff };
        look.edge = { 0x18ffffff, 0x12ffffff };
        look.dot_edge = { 0x23000000, 0x14ffffff };
        look.field = { 0x0fffffff, 0x15ffffff, 0x08ffffff, 0x0bffffff };
        look.secondary = 0xc5ffffff;
        look.mark_pressed = 0x80000000;
        look.thumb = 0xff454545;
        look.line = 0x8bffffff;
        look.frame = 0x19000000;
        look.frame_line = 0x12ffffff;
        look.tile = 0x0fffffff;
        look.hovered = 0x0fffffff;
        look.pressed = 0x0affffff;
        return look;
    }

    std::array<LoomColor, 4> ControlLook::Tinted(LoomColor tint) const
    {
        if (!tint)
        {
            return accent;
        }
        return { tint, Faded(tint, 0.9), Faded(tint, 0.8), accent[Disabled] };
    }

    LoomPoint ControlSize(LoomControl const& control, Texts& texts, double max_width)
    {
        double wide = std::isfinite(max_width) ? max_width : SliderLong;
        switch (control.kind)
        {
        case LOOM_CONTROL_SWITCH:
            return { SwitchWide, SwitchHigh };
        case LOOM_CONTROL_CHECK_BOX:
        case LOOM_CONTROL_RADIO_BUTTON:
            return { Boxed, Boxed };
        case LOOM_CONTROL_SLIDER:
            return { wide, SliderHigh };
        case LOOM_CONTROL_PROGRESS:
            return { wide, BarHigh };
        case LOOM_CONTROL_SEGMENTS:
        {
            double widest = 0;
            for (size_t i = 0; i < control.title_count; ++i)
            {
                LoomTextSize size{};
                texts.Title({ control.titles[i].data, control.titles[i].size }, false, size);
                widest = std::max(widest, std::ceil(size.width));
            }
            return { (widest + 2 * SegmentPad) * double(std::max<size_t>(control.title_count, 1)), SegmentHigh };
        }
        case LOOM_CONTROL_COMBO_BOX:
        {
            double shown = 0;
            auto chosen = std::lround(control.value);
            if (chosen >= 0 && size_t(chosen) < control.title_count)
            {
                LoomTextSize size{};
                texts.Title({ control.titles[chosen].data, control.titles[chosen].size }, false, size);
                shown = std::ceil(size.width);
            }
            return { std::max(FieldLeast, FieldLead + shown + FieldEnd), FieldHigh };
        }
        default:
            return { KnobCell, KnobCell };
        }
    }

    ControlKit::ControlKit(Compositor const& made, ID2D1Factory1* factory, Paths const& paths, Titles titles)
        : compositor(made), m_paths(paths), m_draw(std::move(titles))
    {
        m_factory.copy_from(factory);
        auto rounded = [&](double at, double width, double height, double radius) {
            auto geometry = compositor.CreateRoundedRectangleGeometry();
            geometry.Offset({ float(at), float(at) });
            geometry.Size({ float(width), float(height) });
            geometry.CornerRadius({ float(radius), float(radius) });
            return geometry;
        };
        outline = rounded(0.5, SwitchWide - 1, SwitchHigh - 1, SwitchHigh / 2 - 0.5);
        body = rounded(0, SwitchWide, SwitchHigh, SwitchHigh / 2);
        mark = rounded(0, MarkWide, MarkHigh, MarkHigh / 2);
        auto ellipse = [&](double room, double radius) {
            auto geometry = compositor.CreateEllipseGeometry();
            geometry.Center({ float(room / 2), float(room / 2) });
            geometry.Radius({ float(radius), float(radius) });
            return geometry;
        };
        thumb = ellipse(ThumbRoom, 0);
        dot = ellipse(ThumbRoom, Dot / 2);
        box = rounded(0.5, Boxed - 1, Boxed - 1, BoxCorner);
        circle = ellipse(Boxed, Boxed / 2 - 0.5);
        chosen = ellipse(Boxed, Chosen / 2 - 0.5);
        choosing = ellipse(Boxed, Choosing / 2);
        winrt::com_ptr<ID2D1PathGeometry> path;
        winrt::com_ptr<ID2D1GeometrySink> sink;
        winrt::check_hresult(factory->CreatePathGeometry(path.put()));
        winrt::check_hresult(path->Open(sink.put()));
        sink->BeginFigure({ 5.354f, 9.567f }, D2D1_FIGURE_BEGIN_HOLLOW);
        sink->AddLine({ 8.469f, 12.683f });
        sink->AddLine({ 14.697f, 6.397f });
        sink->EndFigure(D2D1_FIGURE_END_OPEN);
        winrt::check_hresult(sink->Close());
        tick = paths(path);
        path = nullptr;
        sink = nullptr;
        winrt::check_hresult(factory->CreatePathGeometry(path.put()));
        winrt::check_hresult(path->Open(sink.put()));
        sink->BeginFigure({ 6.402f, 9.962f }, D2D1_FIGURE_BEGIN_HOLLOW);
        sink->AddLine({ 13.637f, 9.962f });
        sink->EndFigure(D2D1_FIGURE_END_OPEN);
        winrt::check_hresult(sink->Close());
        dash = paths(path);
        path = nullptr;
        sink = nullptr;
        winrt::check_hresult(factory->CreatePathGeometry(path.put()));
        winrt::check_hresult(path->Open(sink.put()));
        sink->BeginFigure({ -3.854f, -2.104f }, D2D1_FIGURE_BEGIN_FILLED);
        sink->AddBezier({ { -3.659f, -2.299f }, { -3.341f, -2.299f }, { -3.146f, -2.104f } });
        sink->AddLine({ 0.0f, 1.043f });
        sink->AddLine({ 3.146f, -2.104f });
        sink->AddBezier({ { 3.341f, -2.299f }, { 3.659f, -2.299f }, { 3.854f, -2.104f } });
        sink->AddBezier({ { 4.049f, -1.909f }, { 4.049f, -1.591f }, { 3.854f, -1.396f } });
        sink->AddLine({ 0.354f, 2.104f });
        sink->AddBezier({ { 0.159f, 2.299f }, { -0.159f, 2.299f }, { -0.354f, 2.104f } });
        sink->AddLine({ -3.854f, -1.396f });
        sink->AddBezier({ { -4.049f, -1.591f }, { -4.049f, -1.909f }, { -3.854f, -2.104f } });
        sink->EndFigure(D2D1_FIGURE_END_CLOSED);
        winrt::check_hresult(sink->Close());
        chevron = paths(path);
        linear = compositor.CreateLinearEasingFunction();
        settles = compositor.CreateCubicBezierEasingFunction({ 0, 0 }, { 0, 1 });
        slides = compositor.CreateCubicBezierEasingFunction({ 0.1f, 0.9f }, { 0.2f, 1 });
        draws = compositor.CreateCubicBezierEasingFunction({ 0.55f, 0 }, { 0, 1 });
        sinks = compositor.CreateCubicBezierEasingFunction({ 0.167f, 0.167f }, { 0.65f, 1 });
        springs = compositor.CreateCubicBezierEasingFunction({ 0.55f, 0 }, { 0.75f, 1 });
        lands = compositor.CreateCubicBezierEasingFunction({ 0.35f, 0 }, { 0, 1 });
    }

    CompositionLinearGradientBrush ControlKit::Edge(double top, double bottom, std::array<LoomColor, 2> const& colors, bool below)
    {
        auto brush = compositor.CreateLinearGradientBrush();
        brush.MappingMode(CompositionMappingMode::Absolute);
        double from = below ? bottom : top;
        brush.StartPoint({ 0, float(from) });
        brush.EndPoint({ 0, float(from + (below ? -3 : 3)) });
        brush.ColorStops().Append(compositor.CreateColorGradientStop(0.33f, ToColor(colors[0])));
        brush.ColorStops().Append(compositor.CreateColorGradientStop(1, ToColor(colors[1])));
        return brush;
    }

    void ControlKit::Set(ControlLook const& next)
    {
        look = next;
        m_brushes.clear();
        EdgeThumb();
        tile_edge = Edge(0, SegmentHigh, look.edge, look.edge_below);
        double dot_top = (Boxed - Chosen) / 2;
        dot_edge = { Edge(dot_top, Boxed - dot_top, look.dot_edge, true), Edge(dot_top, Boxed - dot_top, look.edge, look.edge_below) };
    }

    void ControlKit::Rescale(double next)
    {
        scale = next;
        float radius = float((Whole(ThumbOuter) - Whole(ThumbLine)) / 2);
        thumb.Radius({ radius, radius });
        EdgeThumb();
    }

    void ControlKit::EdgeThumb()
    {
        double wide = Whole(ThumbOuter);
        thumb_edge = Edge((ThumbRoom - wide) / 2, (ThumbRoom + wide) / 2, look.edge, look.edge_below);
    }

    CompositionColorBrush ControlKit::Brush(LoomColor color)
    {
        auto& brush = m_brushes.try_emplace(color, nullptr).first->second;
        if (!brush)
        {
            brush = compositor.CreateColorBrush(ToColor(color));
        }
        return brush;
    }

    std::shared_ptr<Title const> ControlKit::TitleOf(std::string const& title, bool right_to_left)
    {
        auto& kept = m_titles[right_to_left][title];
        auto made = kept.lock();
        if (!made && m_draw)
        {
            made = m_draw(title, right_to_left);
            kept = made;
        }
        return made;
    }

    CompositionPath ControlKit::TickMarks(double first, double gap, size_t count, double below) const
    {
        winrt::com_ptr<ID2D1PathGeometry> path;
        winrt::com_ptr<ID2D1GeometrySink> sink;
        winrt::check_hresult(m_factory->CreatePathGeometry(path.put()));
        winrt::check_hresult(path->Open(sink.put()));
        float wide = float(1 / scale);
        float high = float(Snapped(TickMarkHigh));
        for (size_t i = 0; i < count; ++i)
        {
            float x = float(Snapped(first + gap * double(i)));
            for (float y : { 0.0f, float(below) })
            {
                sink->BeginFigure({ x, y }, D2D1_FIGURE_BEGIN_FILLED);
                sink->AddLine({ x + wide, y });
                sink->AddLine({ x + wide, y + high });
                sink->AddLine({ x, y + high });
                sink->EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        }
        winrt::check_hresult(sink->Close());
        return m_paths(path);
    }

    double ControlKit::Snapped(double value) const
    {
        return std::round(value * scale) / scale;
    }

    KnobShape ControlKit::Knob(int state, bool on) const
    {
        auto rounded = [&](float value) { return float(std::floor(value * scale + 0.5) / scale); };
        float cell = float(KnobCell);
        float wide = rounded(state == Pressed ? 17.0f : state == Hovered ? 14.0f : float(Dot));
        float high = rounded(state == Pressed || state == Hovered ? 14.0f : float(Dot));
        float left = on ? 0 : -KnobAside;
        float x = (cell - rounded(on ? KnobAside : left) - wide) / 2 + left;
        if (state == Pressed)
        {
            x = on ? cell - rounded(KnobPressedAside) - wide : KnobPressedAside;
        }
        float corner = std::min(float(KnobCorner), std::min(wide, high) / 2);
        return { { wide, high }, { rounded(x) + float(KnobOut), rounded((cell - high) / 2) }, { corner, corner } };
    }

    double ControlKit::Whole(double value) const
    {
        return std::max(1.0, std::round(value * scale)) / scale;
    }

    void ControlKit::ForgetTitles()
    {
        m_titles = {};
    }

    ControlPicture::ControlPicture(ControlKit& kit) : m_kit(kit), m_root(kit.compositor.CreateContainerVisual())
    {
    }

    void ControlPicture::Take(LoomItem const& item)
    {
        auto const& control = *item.as.control;
        bool disabled = item.flags & LOOM_IS_DISABLED;
        bool hovered = item.flags & LOOM_IS_HOVERED;
        bool right_to_left = item.flags & LOOM_IS_RIGHT_TO_LEFT;
        m_edges = EdgesOf(control.bounds, item.frame);
        if (control.kind != m_kind)
        {
            m_built = false;
            m_kind = control.kind;
        }
        if (right_to_left != m_right_to_left)
        {
            m_right_to_left = right_to_left;
            m_over = m_over < 0 ? -1 : int(m_titles.size()) - 1 - m_over;
            m_scale = 0;
            m_retitles = true;
        }
        m_restyles |= disabled != m_disabled || hovered != m_hovered || control.tint != m_tint;
        m_disabled = disabled;
        m_hovered = hovered;
        m_tint = control.tint;
        m_retitles |= control.kind == LOOM_CONTROL_COMBO_BOX && control.value != m_value;
        m_value = control.value;
        bool mixed = control.kind == LOOM_CONTROL_CHECK_BOX && control.mixed;
        m_remarks |= mixed != m_mixed;
        m_mixed = mixed;
        m_reticks |= control.ticks != m_ticks || (control.ticks > 0 && (control.min != m_min || control.max != m_max));
        m_ticks = control.ticks;
        m_min = control.min;
        m_max = control.max;
        m_step = control.step;
        bool same = control.title_count == m_titles.size();
        for (size_t i = 0; same && i < m_titles.size(); ++i)
        {
            same = m_titles[i] == std::string_view(control.titles[i].data, control.titles[i].size);
        }
        if (!same)
        {
            m_titles.clear();
            for (size_t i = 0; i < control.title_count; ++i)
            {
                m_titles.emplace_back(control.titles[i].data, control.titles[i].size);
            }
            m_retitles = true;
        }
    }

    void ControlPicture::Map(double& by, double& from) const
    {
        double low = m_min;
        double high = m_max;
        if (Flips())
        {
            low = 0;
            high = 1;
        }
        else if (m_kind == LOOM_CONTROL_SEGMENTS)
        {
            low = 0;
            high = double(m_titles.size()) - 1;
        }
        bool fixed = high == low || m_kind == LOOM_CONTROL_SPINNER;
        by = fixed ? 0 : 1 / (high - low);
        from = fixed ? 0 : -low / (high - low);
    }

    double ControlPicture::Held(double value) const
    {
        return std::clamp(value, std::min(m_min, m_max), std::max(m_min, m_max));
    }

    double ControlPicture::PartOf(double value) const
    {
        double by = 0;
        double from = 0;
        Map(by, from);
        return std::clamp(value * by + from, 0.0, 1.0);
    }

    double ControlPicture::ValueOf(double part) const
    {
        double value = m_min + std::clamp(part, 0.0, 1.0) * (m_max - m_min);
        if (m_step > 0)
        {
            value = m_min + std::round((value - m_min) / m_step) * m_step;
        }
        return std::clamp(value, std::min(m_min, m_max), std::max(m_min, m_max));
    }

    double ControlPicture::Part() const
    {
        return PartOf(m_value);
    }

    double ControlPicture::Along(double x) const
    {
        if (m_right_to_left)
        {
            x = m_width - x;
        }
        return m_kind == LOOM_CONTROL_SWITCH ? (x - (m_width - SwitchWide) / 2) / KnobCell : (x - Thumb / 2) / std::max(1.0, m_width - Thumb);
    }

    int ControlPicture::Titled(double x) const
    {
        if (m_titles.empty() || x < 0 || x >= m_width)
        {
            return -1;
        }
        int count = int(m_titles.size());
        int at = std::min(count - 1, int(x / m_width * count));
        return m_right_to_left ? count - 1 - at : at;
    }

    int ControlPicture::State() const
    {
        bool pressed = m_pressed >= 0 || (m_row & LOOM_IS_PRESSED);
        bool hovered = m_hovered || (m_row & LOOM_IS_HOVERED);
        return m_disabled || (m_row & LOOM_IS_DISABLED) ? Disabled : pressed ? Pressed : hovered ? Hovered : Rests;
    }

    double ControlPicture::Snapped(double value) const
    {
        return m_kit.Snapped(value);
    }

    CompositionRoundedRectangleGeometry ControlPicture::Rounded(double width, double height, double radius) const
    {
        auto geometry = m_kit.compositor.CreateRoundedRectangleGeometry();
        geometry.Size({ float(width), float(height) });
        geometry.CornerRadius({ float(radius), float(radius) });
        return geometry;
    }

    ControlPicture::Shown ControlPicture::Add(
        double width, double height, std::initializer_list<CompositionGeometry> geometries, ContainerVisual const& parent)
    {
        Shown shown;
        shown.visual = m_kit.compositor.CreateShapeVisual();
        shown.visual.Size({ float(width), float(height) });
        for (auto const& geometry : geometries)
        {
            shown.shapes.push_back(m_kit.compositor.CreateSpriteShape(geometry));
            shown.visual.Shapes().Append(shown.shapes.back());
        }
        parent.Children().InsertAtTop(shown.visual);
        m_shown.push_back(shown);
        return shown;
    }

    void ControlPicture::Build()
    {
        m_root.Children().RemoveAll();
        m_shown.clear();
        m_glides.clear();
        m_labels.clear();
        m_moves = nullptr;
        m_first = nullptr;
        m_second = nullptr;
        m_tick = nullptr;
        m_gripped = -1;
        m_ticked = -1;
        m_slides = false;
        auto const& compositor = m_kit.compositor;
        switch (m_kind)
        {
        case LOOM_CONTROL_SWITCH:
        {
            auto off = Add(SwitchWide, SwitchHigh, { m_kit.outline }, m_root);
            off.shapes[0].StrokeThickness(1);
            auto on = Add(SwitchWide, SwitchHigh, { m_kit.body }, m_root);
            m_first = Rounded(Dot, Dot, KnobCorner);
            m_moves = compositor.CreateContainerVisual();
            m_root.Children().InsertAtTop(m_moves);
            auto knob_off = Add(KnobCell + 2 * KnobOut, KnobCell, { m_first }, m_moves);
            auto knob_on = Add(KnobCell + 2 * KnobOut, KnobCell, { m_first }, m_moves);
            knob_off.visual.Offset({ float(-KnobOut), 0, 0 });
            knob_on.visual.Offset({ float(-KnobOut), 0, 0 });
            m_glides = {
                { m_moves, L"Offset.X", KnobCell, 0 },
                { off.visual, L"Opacity", -1, 1, true },
                { on.visual, L"Opacity", 1, 0, true },
                { knob_off.visual, L"Opacity", -1, 1, true },
                { knob_on.visual, L"Opacity", 1, 0, true },
            };
            break;
        }
        case LOOM_CONTROL_CHECK_BOX:
        {
            Add(Boxed, Boxed, { m_kit.box }, m_root).shapes[0].StrokeThickness(1);
            m_tick = compositor.CreatePathGeometry(m_kit.tick);
            auto shape = Add(Boxed, Boxed, { m_tick }, m_root).shapes[0];
            shape.StrokeThickness(TickLine);
            shape.StrokeStartCap(CompositionStrokeCap::Round);
            shape.StrokeEndCap(CompositionStrokeCap::Round);
            shape.StrokeLineJoin(CompositionStrokeLineJoin::Round);
            auto dash = Add(Boxed, Boxed, { compositor.CreatePathGeometry(m_kit.dash) }, m_root).shapes[0];
            dash.StrokeThickness(TickLine);
            dash.StrokeStartCap(CompositionStrokeCap::Round);
            dash.StrokeEndCap(CompositionStrokeCap::Round);
            m_shown[2].visual.Opacity(0);
            break;
        }
        case LOOM_CONTROL_RADIO_BUTTON:
        {
            Add(Boxed, Boxed, { m_kit.circle }, m_root).shapes[0].StrokeThickness(1);
            for (auto const& geometry : { m_kit.chosen, m_kit.choosing })
            {
                auto shape = Add(Boxed, Boxed, { geometry }, m_root).shapes[0];
                shape.CenterPoint({ float(Boxed / 2), float(Boxed / 2) });
            }
            m_shown[1].shapes[0].StrokeThickness(1);
            break;
        }
        case LOOM_CONTROL_SLIDER:
        {
            m_first = Rounded(0, TrackHigh, TrackHigh / 2);
            m_second = Rounded(0, TrackHigh, TrackHigh / 2);
            Add(0, TrackHigh, { m_first, m_second }, m_root);
            m_moves = compositor.CreateContainerVisual();
            m_root.Children().InsertAtTop(m_moves);
            auto thumb = Add(ThumbRoom, ThumbRoom, { m_kit.thumb, m_kit.dot }, m_moves);
            thumb.shapes[1].CenterPoint({ float(ThumbRoom / 2), float(ThumbRoom / 2) });
            thumb.shapes[1].Scale({ DotRests, DotRests });
            break;
        }
        case LOOM_CONTROL_PROGRESS:
            m_first = Rounded(0, BarTrack, BarTrack / 2);
            m_second = Rounded(0, BarHigh, BarHigh / 2);
            Add(0, BarHigh, { m_first, m_second }, m_root);
            break;
        case LOOM_CONTROL_SEGMENTS:
            m_first = Rounded(0, SegmentHigh, SegmentCorner);
            m_second = Rounded(0, SegmentHigh, SegmentCorner);
            Add(0, SegmentHigh, { m_first, m_second }, m_root).shapes[0].StrokeThickness(1);
            m_moves = compositor.CreateContainerVisual();
            m_root.Children().InsertAtTop(m_moves);
            Add(0, SegmentHigh, { Rounded(0, 0, SegmentCorner), m_kit.mark }, m_moves).shapes[0].StrokeThickness(1);
            break;
        case LOOM_CONTROL_COMBO_BOX:
        {
            m_first = Rounded(0, 0, FieldCorner);
            m_first.Offset({ 0.5f, 0.5f });
            Add(0, 0, { m_first }, m_root).shapes[0].StrokeThickness(1);
            auto glyph = Add(Glyph, Glyph, { compositor.CreatePathGeometry(m_kit.chevron) }, m_root);
            glyph.shapes[0].Offset({ float(Glyph / 2), float(Glyph / 2) });
            break;
        }
        default:
        {
            auto geometry = compositor.CreateEllipseGeometry();
            geometry.Radius({ float(RingRadius), float(RingRadius) });
            auto ring = Add(Ring, Ring, { geometry }, m_root);
            auto& shape = ring.shapes[0];
            shape.Offset({ float(Ring / 2), float(Ring / 2) });
            shape.StrokeThickness(float(RingLine));
            shape.StrokeStartCap(CompositionStrokeCap::Round);
            shape.StrokeEndCap(CompositionStrokeCap::Round);
            auto runs = [&](CompositionObject const& target, wchar_t const* property, float start, float middle, float end) {
                auto animation = compositor.CreateScalarKeyFrameAnimation();
                animation.InsertKeyFrame(0, start);
                animation.InsertKeyFrame(0.5f, middle, m_kit.linear);
                animation.InsertKeyFrame(1, end, m_kit.linear);
                animation.Duration(Span(Turn));
                animation.IterationBehavior(AnimationIterationBehavior::Forever);
                target.StartAnimation(property, animation);
            };
            runs(geometry, L"TrimStart", 0, 0, 0.5f);
            runs(geometry, L"TrimEnd", 0.0001f, 0.5f, 0.5f);
            runs(shape, L"RotationAngleInDegrees", 0, 450, 900);
            break;
        }
        }
        m_built = true;
        m_restyles = true;
        m_retitles = true;
    }

    void ControlPicture::Arrange()
    {
        double w = m_width;
        double h = m_height;
        bool mirrored = m_right_to_left && Mirrors(m_kind);
        m_root.Size({ float(w), float(h) });
        m_root.CenterPoint({ float(w / 2), 0, 0 });
        m_root.Scale({ mirrored ? -1.0f : 1.0f, 1, 1 });
        switch (m_kind)
        {
        case LOOM_CONTROL_SWITCH:
        {
            float3 at{ float(Snapped((w - SwitchWide) / 2)), float(Snapped((h - SwitchHigh) / 2)), 0 };
            m_shown[0].visual.Offset(at);
            m_shown[1].visual.Offset(at);
            m_moves.Offset(at);
            m_glides[0].from = at.x;
            break;
        }
        case LOOM_CONTROL_CHECK_BOX:
        case LOOM_CONTROL_RADIO_BUTTON:
        {
            float3 at{ float(Snapped((w - Boxed) / 2)), float(Snapped((h - Boxed) / 2)), 0 };
            for (auto const& shown : m_shown)
            {
                shown.visual.Offset(at);
            }
            if (m_kind == LOOM_CONTROL_CHECK_BOX)
            {
                m_shown[1].visual.Offset({ at.x, at.y + float(m_kit.Whole(TickDown)), 0 });
            }
            break;
        }
        case LOOM_CONTROL_SLIDER:
        {
            double travel = std::max(0.0, w - Thumb);
            m_shown[0].visual.Size({ float(w), float(TrackHigh) });
            m_shown[0].visual.Offset({ 0, float(Snapped((h - TrackHigh) / 2)), 0 });
            m_first.Size({ float(w), float(TrackHigh) });
            double wide = m_kit.Whole(ThumbOuter);
            m_moves.Offset({ 0, float(Snapped((Snapped(h) - wide) / 2 + Slight) - (ThumbRoom - wide) / 2), 0 });
            m_shown[1].shapes[0].StrokeThickness(float(m_kit.Whole(ThumbLine)));
            m_glides = {
                { m_second, L"Size.X", travel, Thumb / 2 },
                { m_moves, L"Offset.X", travel, (Thumb - ThumbRoom) / 2 },
            };
            m_reticks |= m_ticks > 0;
            break;
        }
        case LOOM_CONTROL_PROGRESS:
            m_shown[0].visual.Size({ float(w), float(BarHigh) });
            m_shown[0].visual.Offset({ 0, float(Snapped((h - BarHigh) / 2)), 0 });
            m_first.Offset({ 0, float((BarHigh - BarTrack) / 2) });
            m_first.Size({ float(w), float(BarTrack) });
            m_glides = { { m_second, L"Size.X", w, 0 } };
            break;
        case LOOM_CONTROL_SEGMENTS:
        {
            size_t count = std::max<size_t>(m_titles.size(), 1);
            double cell = w / double(count);
            auto size = [&](CompositionRoundedRectangleGeometry const& geometry, double width) {
                geometry.Offset({ 0.5f, 0.5f });
                geometry.Size({ float(std::max(0.0, width - 1)), float(std::max(0.0, h - 1)) });
            };
            size(m_first, w);
            size(m_second, cell);
            m_shown[0].visual.Size({ float(w), float(h) });
            auto& tile = m_shown[1];
            size(tile.shapes[0].Geometry().as<CompositionRoundedRectangleGeometry>(), cell);
            tile.visual.Size({ float(cell), float(h) });
            tile.shapes[1].Offset({ float((cell - MarkWide) / 2), float(h - MarkHigh - MarkUp) });
            double travel = w - cell;
            m_glides = { { m_moves, L"Offset.X", m_right_to_left ? -travel : travel, m_right_to_left ? travel : 0 } };
            m_retitles = true;
            break;
        }
        case LOOM_CONTROL_COMBO_BOX:
        {
            m_shown[0].visual.Size({ float(w), float(h) });
            m_first.Size({ float(std::max(0.0, w - 1)), float(std::max(0.0, h - 1)) });
            double x = m_right_to_left ? GlyphEnd : w - GlyphEnd - Glyph;
            m_shown[1].visual.Offset({ float(Snapped(x)), float(Snapped((h - Glyph) / 2)), 0 });
            m_retitles = true;
            break;
        }
        default:
        {
            float k = float(std::min(w, h) / Ring);
            m_shown[0].visual.Scale({ k, k, 1 });
            m_shown[0].visual.Offset({ float((w - Ring * k) / 2), float((h - Ring * k) / 2), 0 });
            break;
        }
        }
    }

    void ControlPicture::Retitle()
    {
        m_retitles = false;
        if (m_kind != LOOM_CONTROL_SEGMENTS && m_kind != LOOM_CONTROL_COMBO_BOX)
        {
            return;
        }
        for (auto const& label : m_labels)
        {
            if (label.visual)
            {
                m_root.Children().Remove(label.visual);
            }
        }
        m_labels.clear();
        double cell = m_width / double(std::max<size_t>(m_titles.size(), 1));
        bool field = m_kind == LOOM_CONTROL_COMBO_BOX;
        auto chosen = std::lround(m_value);
        for (size_t i = 0; i < m_titles.size(); ++i)
        {
            if (field && long(i) != chosen)
            {
                continue;
            }
            Label label;
            label.title = m_kit.TitleOf(m_titles[i], m_right_to_left);
            if (label.title && label.title->brush)
            {
                auto const& title = *label.title;
                size_t place = m_right_to_left ? m_titles.size() - 1 - i : i;
                label.visual = m_kit.compositor.CreateSpriteVisual();
                label.visual.Brush(title.brush);
                if (!title.colored)
                {
                    label.brush = m_kit.compositor.CreateMaskBrush();
                    label.brush.Mask(title.brush);
                    label.brush.Source(m_kit.Brush(m_kit.look.text[m_disabled]));
                    label.visual.Brush(label.brush);
                }
                label.visual.Size(title.size);
                double x = cell * double(place) + (cell - title.width) / 2;
                double y = (m_height - title.height) / 2;
                if (field)
                {
                    x = m_right_to_left ? m_width - FieldLead - title.width : FieldLead;
                    y = FieldTop + (m_height - FieldTop - FieldBottom - title.height) / 2;
                }
                label.visual.Offset({ float(Snapped(x)) + title.at.x, float(Snapped(y)) + title.at.y, 0 });
                m_root.Children().InsertAtTop(label.visual);
            }
            m_labels.push_back(std::move(label));
        }
    }

    void ControlPicture::Retick()
    {
        m_reticks = false;
        if (m_kind != LOOM_CONTROL_SLIDER)
        {
            return;
        }
        bool drawn = m_shown.size() > 2;
        if (m_ticks <= 0)
        {
            if (drawn)
            {
                m_root.Children().Remove(m_shown[2].visual);
                m_shown.pop_back();
            }
            return;
        }
        if (!drawn)
        {
            auto made = Add(0, 0, { m_kit.compositor.CreatePathGeometry() }, m_root).visual;
            m_root.Children().Remove(made);
            m_root.Children().InsertAbove(made, m_shown[0].visual);
            m_restyles = true;
        }
        double gaps = std::min(MostTickMarks, std::max(1.0, std::abs(m_max - m_min) / m_ticks));
        double gap = std::max(0.0, m_width - Thumb) / gaps;
        double thinned = std::max(1.0, std::ceil(TickMarkGap / gap - Slight));
        size_t count = size_t(gaps / thinned + Slight) + 1;
        double track = m_shown[0].visual.Offset().y;
        double top = Snapped(track - TickMarkAway - TickMarkHigh);
        double below = Snapped(track + TrackHigh + TickMarkAway) - top;
        auto const& marks = m_shown[2];
        marks.visual.Size({ float(m_width), float(below + Snapped(TickMarkHigh)) });
        marks.visual.Offset({ 0, float(top), 0 });
        marks.shapes[0].Geometry().as<CompositionPathGeometry>().Path(
            m_kit.TickMarks((Thumb - 1 / m_kit.scale) / 2, count > 1 ? gap * thinned : 0, count, below));
    }

    void ControlPicture::Restyle()
    {
        m_restyles = false;
        if (!m_built)
        {
            return;
        }
        auto const& look = m_kit.look;
        int state = State();
        auto accent = m_kit.Brush(look.Tinted(m_tint)[size_t(state)]);
        auto fill = [&](size_t visual, size_t shape, CompositionBrush const& brush) { m_shown[visual].shapes[shape].FillBrush(brush); };
        auto line = [&](size_t visual, size_t shape, CompositionBrush const& brush) { m_shown[visual].shapes[shape].StrokeBrush(brush); };
        switch (m_kind)
        {
        case LOOM_CONTROL_SWITCH:
            fill(0, 0, m_kit.Brush(look.hollow[size_t(state)]));
            line(0, 0, m_kit.Brush(look.hollow_line[m_disabled]));
            fill(1, 0, accent);
            fill(2, 0, m_kit.Brush(look.knob_off[m_disabled]));
            fill(3, 0, m_kit.Brush(look.knob_on[m_disabled]));
            break;
        case LOOM_CONTROL_CHECK_BOX:
        case LOOM_CONTROL_RADIO_BUTTON:
        {
            bool on = m_part >= 0.5 || m_mixed;
            bool faint = state == Pressed || state == Disabled;
            fill(0, 0, on ? accent : m_kit.Brush(look.hollow[size_t(state)]));
            line(0, 0, on ? accent : m_kit.Brush(look.hollow_line[faint]));
            if (m_kind == LOOM_CONTROL_CHECK_BOX)
            {
                auto mark = m_kit.Brush(state == Pressed ? look.mark_pressed : look.knob_on[state == Disabled]);
                line(1, 0, mark);
                line(2, 0, mark);
            }
            else
            {
                auto mark = m_kit.Brush(look.knob_on[0]);
                fill(1, 0, mark);
                line(1, 0, m_kit.dot_edge[state == Disabled]);
                fill(2, 0, mark);
                m_shown[1].visual.Opacity(on ? 1.0f : 0.0f);
                m_shown[2].visual.Opacity(!on && state == Pressed ? 1.0f : 0.0f);
            }
            break;
        }
        case LOOM_CONTROL_SLIDER:
            fill(0, 0, m_kit.Brush(look.track[m_disabled]));
            fill(0, 1, accent);
            fill(1, 0, m_kit.Brush(look.thumb));
            line(1, 0, m_kit.thumb_edge);
            fill(1, 1, accent);
            if (m_shown.size() > 2)
            {
                fill(2, 0, m_kit.Brush(look.track[m_disabled]));
            }
            break;
        case LOOM_CONTROL_PROGRESS:
            fill(0, 0, m_kit.Brush(look.line));
            fill(0, 1, m_kit.Brush(look.Tinted(m_tint)[Rests]));
            break;
        case LOOM_CONTROL_SEGMENTS:
        {
            fill(0, 0, m_kit.Brush(look.frame));
            line(0, 0, m_kit.Brush(look.frame_line));
            int lit = m_disabled ? -1 : m_pressed >= 0 ? m_pressed : m_hovered ? m_over : -1;
            if (lit >= 0 && !m_titles.empty())
            {
                int count = int(m_titles.size());
                int place = m_right_to_left ? count - 1 - lit : lit;
                m_shown[0].shapes[1].Offset({ float(m_width / count * place), 0 });
            }
            fill(0, 1, lit >= 0 ? m_kit.Brush(m_pressed >= 0 ? look.pressed : look.hovered) : nullptr);
            fill(1, 0, m_kit.Brush(look.tile));
            line(1, 0, m_kit.tile_edge);
            fill(1, 1, m_kit.Brush(look.Tinted(m_tint)[m_disabled ? Disabled : Rests]));
            for (auto const& label : m_labels)
            {
                if (label.brush)
                {
                    label.brush.Source(m_kit.Brush(look.text[m_disabled]));
                }
            }
            break;
        }
        case LOOM_CONTROL_COMBO_BOX:
        {
            fill(0, 0, m_kit.Brush(look.field[size_t(state)]));
            line(0, 0, state == Rests || state == Hovered ? CompositionBrush(m_kit.tile_edge) : m_kit.Brush(look.frame_line));
            fill(1, 0, m_kit.Brush(state == Disabled ? look.text[1] : look.secondary));
            auto text = m_kit.Brush(state == Disabled ? look.text[1] : state == Pressed ? look.secondary : look.text[0]);
            for (auto const& label : m_labels)
            {
                if (label.brush)
                {
                    label.brush.Source(text);
                }
            }
            break;
        }
        default:
            line(0, 0, accent);
            break;
        }
        Grip();
    }

    void ControlPicture::Grip()
    {
        int state = State();
        bool on = m_kind == LOOM_CONTROL_SWITCH && m_part >= 0.5;
        int grip = state * 2 + on;
        if (grip == m_gripped)
        {
            return;
        }
        int before = m_gripped;
        bool first = before < 0;
        bool was_pressed = !first && before / 2 == Pressed;
        m_gripped = grip;
        auto run = [&](CompositionObject const& target, wchar_t const* property, float2 to, double seconds) {
            auto animation = m_kit.compositor.CreateVector2KeyFrameAnimation();
            animation.InsertKeyFrame(1, to, m_kit.settles);
            animation.Duration(Span(seconds));
            target.StartAnimation(property, animation);
        };
        bool moves = !first && m_kit.look.animates;
        if (m_kind == LOOM_CONTROL_SWITCH)
        {
            auto knob = m_kit.Knob(state, on);
            auto was = first ? knob : m_kit.Knob(before / 2, before % 2);
            auto sets = [&](wchar_t const* property, float2 from, float2 to) {
                bool changes = first || from != to;
                if (changes && moves)
                {
                    run(m_first, property, to, state == Disabled ? Normal : Faster);
                }
                else if (changes)
                {
                    m_first.StopAnimation(property);
                }
                return changes && !moves;
            };
            if (sets(L"Size", was.size, knob.size))
            {
                m_first.Size(knob.size);
            }
            if (sets(L"Offset", was.at, knob.at))
            {
                m_first.Offset(knob.at);
            }
            if (sets(L"CornerRadius", was.corner, knob.corner))
            {
                m_first.CornerRadius(knob.corner);
            }
        }
        else if (m_kind == LOOM_CONTROL_SLIDER)
        {
            float to = state == Pressed ? DotPressed : state == Rests ? DotRests : DotHovered;
            auto const& shape = m_shown[1].shapes[1];
            if (moves)
            {
                run(shape, L"Scale", { to, to }, state == Rests || state == Disabled ? Fast : Normal);
            }
            else
            {
                shape.StopAnimation(L"Scale");
                shape.Scale({ to, to });
            }
        }
        else if (m_kind == LOOM_CONTROL_COMBO_BOX)
        {
            bool pressed = state == Pressed;
            if (pressed != was_pressed && moves)
            {
                Sink(pressed);
            }
            else if (pressed != was_pressed)
            {
                auto const& shape = m_shown[1].shapes[0];
                shape.StopAnimation(L"Offset.Y");
                shape.Offset({ float(Glyph / 2), float(Glyph / 2) + (pressed ? GlyphSinks : 0) });
            }
        }
        else if (m_kind == LOOM_CONTROL_RADIO_BUTTON)
        {
            auto put = [&](CompositionSpriteShape const& shape, float to, double seconds) {
                if (moves && seconds > 0)
                {
                    run(shape, L"Scale", { to, to }, seconds);
                    return;
                }
                shape.StopAnimation(L"Scale");
                shape.Scale({ to, to });
            };
            put(m_shown[1].shapes[0], state == Pressed ? ChosenPressed : state == Rests ? 1 : ChosenHovered, state == Disabled ? Fast : Normal);
            put(m_shown[2].shapes[0], state == Pressed ? 1 : ChoosingStarts, state == Pressed ? Fast : 0);
        }
    }

    int ControlPicture::Mark() const
    {
        return m_mixed ? 2 : int(m_part >= 0.5);
    }

    void ControlPicture::Tick(bool animates)
    {
        if (m_kind == LOOM_CONTROL_SWITCH)
        {
            Grip();
            return;
        }
        int on = Mark();
        if (!Follows() || on == m_ticked)
        {
            return;
        }
        animates = animates && m_ticked >= 0 && m_ticked != 2 && on != 2 && m_kit.look.animates;
        m_ticked = on;
        Restyle();
        if (m_kind != LOOM_CONTROL_CHECK_BOX)
        {
            return;
        }
        auto const& visual = m_shown[1].visual;
        visual.StopAnimation(L"Opacity");
        m_tick.StopAnimation(L"TrimStart");
        m_tick.StopAnimation(L"TrimEnd");
        m_tick.TrimStart(0);
        m_tick.TrimEnd(1);
        visual.Opacity(on == 1 ? 1.0f : 0.0f);
        m_shown[2].visual.Opacity(on == 2 ? 1.0f : 0.0f);
        if (!animates)
        {
            return;
        }
        auto run = [&](CompositionObject const& target, wchar_t const* property, float from, CompositionEasingFunction const& easing) {
            auto animation = m_kit.compositor.CreateScalarKeyFrameAnimation();
            animation.InsertKeyFrame(0, from);
            animation.InsertKeyFrame(1, 1 - from, easing);
            animation.Duration(Span(on == 1 ? Ticks : Unticks));
            target.StartAnimation(property, animation);
        };
        if (on == 1)
        {
            run(m_tick, L"TrimEnd", 0, m_kit.draws);
            return;
        }
        run(m_tick, L"TrimStart", 0, m_kit.linear);
        auto steps = m_kit.compositor.CreateStepEasingFunction();
        steps.IsFinalStepSingleFrame(true);
        run(visual, L"Opacity", 1, steps);
    }

    void ControlPicture::Follow(LoomItemFlags row)
    {
        row &= LOOM_IS_HOVERED | LOOM_IS_PRESSED | LOOM_IS_DISABLED;
        if (row != m_row)
        {
            m_row = row;
            Restyle();
        }
    }

    void ControlPicture::Draw(double width, double height)
    {
        m_root.Offset({ float(m_edges.left), float(m_edges.top), 0 });
        width = std::max(0.0, width - m_edges.left - m_edges.right);
        height = std::max(0.0, height - m_edges.top - m_edges.bottom);
        bool fresh = !m_built;
        if (fresh)
        {
            Build();
        }
        if (fresh || width != m_width || height != m_height || m_scale != m_kit.scale || (m_retitles && m_kind == LOOM_CONTROL_SEGMENTS))
        {
            if (m_kind == LOOM_CONTROL_SWITCH && m_scale != m_kit.scale)
            {
                m_gripped = -1;
            }
            m_width = width;
            m_height = height;
            m_scale = m_kit.scale;
            Arrange();
            if (!m_dragged)
            {
                m_part = Part();
            }
            Place(m_part);
            m_restyles = true;
        }
        else
        {
            Settle();
        }
        if (m_retitles)
        {
            Retitle();
        }
        if (m_reticks)
        {
            Retick();
        }
        if (m_remarks)
        {
            m_remarks = false;
            Tick(false);
        }
        if (m_restyles)
        {
            Restyle();
        }
    }

    void ControlPicture::Redraw()
    {
        if (m_built)
        {
            m_scale = 0;
            m_retitles = true;
            Draw(m_width + m_edges.left + m_edges.right, m_height + m_edges.top + m_edges.bottom);
        }
    }

    void ControlPicture::Settle()
    {
        double part = Part();
        if (m_dragged || !m_built || part == m_part)
        {
            return;
        }
        Slide(part);
    }

    void ControlPicture::Rest()
    {
        if (m_built && !m_dragged)
        {
            Place(Part());
        }
    }

    void ControlPicture::Put(Glide const& glide, double part)
    {
        float value = float(glide.by * part + glide.from);
        if (m_slides)
        {
            glide.target.StopAnimation(glide.property);
        }
        if (auto visual = glide.target.try_as<Visual>())
        {
            if (glide.fades)
            {
                visual.Opacity(value);
            }
            else
            {
                auto at = visual.Offset();
                visual.Offset({ value, at.y, 0 });
            }
        }
        else
        {
            auto geometry = glide.target.as<CompositionRoundedRectangleGeometry>();
            geometry.Size({ value, geometry.Size().y });
        }
    }

    void ControlPicture::Place(double part)
    {
        m_part = part;
        for (auto const& glide : m_glides)
        {
            Put(glide, part);
        }
        m_slides = false;
        Tick(false);
    }

    void ControlPicture::Slide(double part)
    {
        if (m_kind == LOOM_CONTROL_SLIDER || !m_kit.look.animates)
        {
            Place(part);
            return;
        }
        m_part = part;
        m_slides = true;
        for (auto const& glide : m_glides)
        {
            auto animation = m_kit.compositor.CreateScalarKeyFrameAnimation();
            animation.InsertKeyFrame(1, float(glide.by * part + glide.from), glide.fades ? m_kit.linear : m_kit.slides);
            animation.Duration(Span(glide.fades ? Faster : Slides));
            glide.target.StartAnimation(glide.property, animation);
        }
        Tick(true);
    }

    void ControlPicture::Sink(bool pressed)
    {
        auto const& shape = m_shown[1].shapes[0];
        float rest = float(Glyph / 2);
        auto animation = m_kit.compositor.CreateScalarKeyFrameAnimation();
        if (pressed)
        {
            animation.InsertKeyFrame(1, rest + GlyphSinks, m_kit.sinks);
            animation.Duration(Span(Sinks));
        }
        else
        {
            animation.InsertKeyFrame(0, rest + GlyphSinks);
            animation.InsertKeyFrame(SpringsAt, rest + GlyphSprings, m_kit.springs);
            animation.InsertKeyFrame(1, rest, m_kit.lands);
            animation.Duration(Span(Springs));
        }
        shape.StartAnimation(L"Offset.Y", animation);
    }

    void ControlPicture::Press(int part)
    {
        if (part != m_pressed)
        {
            m_pressed = part;
            Restyle();
        }
    }

    void ControlPicture::Hover(int part)
    {
        if (part != m_over)
        {
            m_over = part;
            Restyle();
        }
    }

    void ControlPicture::Drag(double part)
    {
        m_dragged = true;
        Place(std::clamp(part, 0.0, 1.0));
    }

    void ControlPicture::Expect(double part)
    {
        m_dragged = false;
        if (part != m_part)
        {
            Slide(part);
        }
    }
}
