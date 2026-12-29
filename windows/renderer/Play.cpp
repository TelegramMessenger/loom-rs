#include "Renderer.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <numbers>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::TimeSpan;

    namespace
    {
        constexpr double Long = 1000.0;
        constexpr double Inner = 1.0 - 1e-5;
        constexpr double Degrees = 0.017453292519943295;

        enum Channel
        {
            FX,
            FY,
            FW,
            FH,
            Opacity,
            Fade,
            OX,
            OY,
            SX,
            SY,
            ScaleX,
            ScaleY,
            GrowX,
            GrowY,
            Rotation,
            TiltX,
            TiltY,
            Channels
        };

        char const* const Names[Channels] = { "fx", "fy", "fw", "fh", "o", "f", "ox", "oy", "sx", "sy", "scx", "scy", "gx", "gy", "r", "tx",
            "ty" };

        int ChannelOf(LoomProperty property, int component)
        {
            switch (property)
            {
            case LOOM_PROPERTY_FRAME:
                return FX + component;
            case LOOM_PROPERTY_OPACITY:
                return component == 0 ? Opacity : -1;
            case LOOM_PROPERTY_FADE:
                return component == 0 ? Fade : -1;
            case LOOM_PROPERTY_OFFSET:
                return component < 2 ? OX + component : -1;
            case LOOM_PROPERTY_SHIFT:
                return component < 2 ? SX + component : -1;
            case LOOM_PROPERTY_SCALE:
                return component < 2 ? ScaleX + component : -1;
            case LOOM_PROPERTY_GROW:
                return component < 2 ? GrowX + component : -1;
            case LOOM_PROPERTY_ROTATION:
                return component == 0 ? Rotation : -1;
            case LOOM_PROPERTY_TILT:
                return component < 2 ? TiltX + component : -1;
            default:
                return -1;
            }
        }

        std::string Number(double v)
        {
            char text[32];
            std::snprintf(text, sizeof text, "%.9g", v);
            return text;
        }

        bool IsShare(double v)
        {
            return v >= 0 && v <= 1;
        }

        double Overshoot(LoomCurve const& curve)
        {
            double mass = std::max(curve.values[0], 0.001);
            double ratio = std::max(curve.values[2], 0.0) / (2 * std::sqrt(std::max(curve.values[1], 0.0) * mass));
            double past = ratio < 1 ? std::exp(-std::numbers::pi * ratio / std::sqrt(1 - ratio * ratio)) : 0;
            return past > 1e-8 ? past : 0;
        }

        bool StaysAShare(Track const& track, int c, double a, double b)
        {
            for (size_t j = 1; j < track.keys.size(); ++j)
            {
                auto const& curve = track.keys[j - 1].curve;
                double from = track.keys[j - 1].value[c];
                double to = track.keys[j].value[c];
                double low = 0;
                double high = 1;
                if (curve.kind == LOOM_CURVE_BEZIER)
                {
                    low = std::min({ curve.values[1], curve.values[3], low });
                    high = std::max({ curve.values[1], curve.values[3], high });
                }
                else if (curve.kind == LOOM_CURVE_SPRING)
                {
                    high += Overshoot(curve);
                }
                for (double at : { 0.0, 1.0, low, high })
                {
                    if (!IsShare(a * (from + (to - from) * at) + b))
                    {
                        return false;
                    }
                }
            }
            return true;
        }

        TimeSpan Seconds(double seconds)
        {
            return TimeSpan(int64_t(std::llround(seconds * 1e7)));
        }

        double Precision(wchar_t const* property)
        {
            std::wstring_view name = property;
            if (name.find(L"Opacity") != name.npos || name.find(L"Trim") != name.npos || name == L"o" || name == L"f" || name == L"Color")
            {
                return 1e-3;
            }
            if (name == L"scx" || name == L"scy" || name == L"gx" || name == L"gy")
            {
                return 5e-4;
            }
            if (name == L"r" || name == L"tx" || name == L"ty")
            {
                return 0.02;
            }
            return 0.05;
        }

        double ProgressAt(Track const& track, double now)
        {
            double p = (now - track.start) / track.duration;
            if (p <= 0)
            {
                return 0;
            }
            if (p >= track.times)
            {
                return 1;
            }
            double part = p - std::floor(p);
            return (track.reverses && std::fmod(std::floor(p), 2) == 1 ? 1 - part : part) * Inner;
        }

        std::string MatrixText(Matrix const& m)
        {
            std::string text = "Matrix4x4(";
            for (int i = 0; i < 16; ++i)
            {
                text += Number(m[i]);
                text += i < 15 ? "," : ")";
            }
            return text;
        }
    }

    void Renderer::Moving::Forget()
    {
        fill = nullptr;
        line = nullptr;
        tint = nullptr;
        outer = nullptr;
        inset = nullptr;
        stroke = nullptr;
        trim = nullptr;
        gradient = nullptr;
        shade = nullptr;
        paths.clear();
    }

    std::vector<Renderer::Node*> Renderer::UnbindAll()
    {
        std::vector<Node*> playing;
        for (auto& [id, node] : m_nodes)
        {
            if (node.needs && node.moving && !node.moving->bound.empty())
            {
                playing.push_back(&node);
                Unbind(node);
            }
        }
        return playing;
    }

    void Renderer::BindAll(std::vector<Node*> const& playing)
    {
        for (auto* node : playing)
        {
            Write(*node);
            Paint(*node);
            Bind(*node);
        }
    }

    void WindowRenderer::Freeze(double now)
    {
        m_now = now;
        if (m_clock.Hold(now))
        {
            Rebind();
        }
    }

    void WindowRenderer::Keep(double now)
    {
        m_now = now;
        if (m_clock.Keep(now))
        {
            Rebind();
        }
    }

    ClockState WindowRenderer::ClockNow() const
    {
        return { m_clock.Origin(), m_clock.Rate(), m_clock.Shift(), m_clock.Anchored() };
    }

    Clock& WindowRenderer::Time()
    {
        return m_clock;
    }

    Visual Renderer::VisualOf(LoomId id) const
    {
        auto found = m_nodes.find(id);
        return found == m_nodes.end() ? nullptr : found->second.visual;
    }

    void WindowRenderer::Run(double now)
    {
        m_now = now;
        if (m_clock.Run(now))
        {
            Rebind();
        }
    }

    ExpressionAnimation WindowRenderer::Expression(std::string const& text)
    {
        auto found = m_progress.find(text);
        if (found == m_progress.end())
        {
            auto expression = m_compositor.CreateExpressionAnimation(winrt::to_hstring(text));
            expression.SetReferenceParameter(L"c", m_clock.Properties());
            ++m_created;
            found = m_progress.emplace(text, expression).first;
        }
        return found->second;
    }

    ExpressionAnimation WindowRenderer::Progress(Track const& track)
    {
        std::string p = "((" + Clock::Ahead() + "-s)*r)";
        std::string text;
        if (track.times == 1)
        {
            text = p + "<=0?0:(" + p + ">=1?1:" + p + "*k)";
        }
        else if (!track.reverses)
        {
            text = p + "<=0?0:(" + p + ">=n?1:(" + p + "-Floor(" + p + "))*k)";
        }
        else
        {
            text = p + "<=0?0:(" + p + ">=n?1:(Mod(Floor(" + p + "),2)==1?1-(" + p + "-Floor(" + p + ")):" + p + "-Floor(" + p + "))*k)";
        }
        auto expression = Expression(text);
        expression.SetScalarParameter(L"s", float(track.start - m_clock.Origin()));
        expression.SetScalarParameter(L"r", float(1.0 / track.duration));
        expression.SetScalarParameter(L"n", float(std::isinf(track.times) ? 1e9 : track.times));
        expression.SetScalarParameter(L"k", float(Inner));
        return expression;
    }

    std::string WindowRenderer::Control(CompositionObject const& target, wchar_t const* property, CompositionAnimation const& animation, Track const& track)
    {
        if (!m_controls)
        {
            target.StartAnimation(property, animation);
            auto controller = target.TryGetAnimationController(property);
            controller.Pause();
            controller.Progress(float(ProgressAt(track, m_now)));
            controller.StartAnimation(L"Progress", Progress(track));
            ++m_created;
            return {};
        }
        char key[96];
        std::snprintf(key, sizeof key, "%a %a %a %d", track.start, track.duration, track.times, int(track.reverses));
        auto& entry = m_controllers[key];
        bool fresh = !entry.controller;
        if (fresh)
        {
            entry.controller = m_compositor.CreateAnimationController();
            ++m_created;
        }
        ++entry.users;
        target.StartAnimation(property, animation, entry.controller);
        if (fresh)
        {
            entry.controller.Pause();
            entry.controller.Progress(float(ProgressAt(track, m_now)));
            entry.controller.StartAnimation(L"Progress", Progress(track));
        }
        return key;
    }

    void WindowRenderer::Release(std::vector<Bound>& bound, bool stop)
    {
        for (auto const& one : bound)
        {
            if (stop)
            {
                one.target.StopAnimation(one.property);
            }
            if (one.controller.empty())
            {
                continue;
            }
            auto found = m_controllers.find(one.controller);
            if (found != m_controllers.end() && --found->second.users == 0)
            {
                m_controllers.erase(found);
            }
        }
        bound.clear();
    }

    int WindowRenderer::SpringSteps(LoomCurve const& curve, double distance, double precision)
    {
        if (m_spring_steps > 0)
        {
            return m_spring_steps;
        }
        constexpr int First = 16;
        std::array<double, 4> key{ curve.values[0], curve.values[1], curve.values[2], curve.values[3] };
        auto found = m_spring_errors.find(key);
        if (found == m_spring_errors.end())
        {
            double most = 0;
            double before = 0;
            for (int i = 1; i <= First; ++i)
            {
                double after = loom_curve_at(&curve, double(i) / First);
                double middle = loom_curve_at(&curve, (i - 0.5) / First);
                most = std::max(most, std::abs(middle - (before + after) / 2));
                before = after;
            }
            found = m_spring_errors.emplace(key, most).first;
        }
        return std::clamp(int(std::ceil(First * std::sqrt(found->second * distance / precision) * 1.25)), 4, 4096);
    }

    void WindowRenderer::Springs(SpringWay way, int steps)
    {
        m_springs = way;
        m_spring_steps = steps;
    }

    bool Renderer::DriveSpring(Node& node, CompositionObject const& target, wchar_t const* property, Use const& use, double a, double b, double own)
    {
        auto const& track = *use.track;
        auto const& keys = track.keys;
        if (keys.size() != 2 || keys[0].curve.kind != LOOM_CURVE_SPRING || keys[0].at != 0 || keys[1].at != 1)
        {
            return false;
        }
        auto const& curve = keys[0].curve;
        double mass = std::max(curve.values[0], 0.001);
        double stiffness = std::max(curve.values[1], 0.0);
        double damping = std::max(curve.values[2], 0.0);
        double natural = std::sqrt(stiffness / mass);
        if (!(natural > 0))
        {
            return false;
        }
        double ratio = damping / (2 * std::sqrt(stiffness * mass));
        std::string x = "(@*L)";
        std::string shape = ratio < 1 ? "(1-Pow(2.718281828459045,-d*" + x + ")*(Cos(w*" + x + ")+q*Sin(w*" + x + ")))"
                                      : "(1-Pow(2.718281828459045,-d*" + x + ")*(1+d*" + x + "))";
        std::string p = "((" + Clock::Time() + "-s)*r)";
        std::string phase;
        std::string done;
        if (track.times == 1)
        {
            phase = p;
            done = p + ">=1";
        }
        else if (!track.reverses)
        {
            phase = "(" + p + "-Floor(" + p + "))";
            done = p + ">=n";
        }
        else
        {
            phase = "(Mod(Floor(" + p + "),2)==1?1-(" + p + "-Floor(" + p + ")):" + p + "-Floor(" + p + "))";
            done = p + ">=n";
        }
        std::string value = "(a*(v+u*" + shape + ")+b)";
        auto at = value;
        size_t found = 0;
        std::string with = "Max(" + phase + ",0)";
        while ((found = at.find('@', found)) != std::string::npos)
        {
            at.replace(found, 1, with);
            found += with.size();
        }
        std::string text = p + "<=0?(a*v+b):(" + done + "?o:" + at + ")";
        int c = use.component;
        if (use.is_opacity && !StaysAShare(track, c, a, b))
        {
            text = "Clamp((" + text + "),0,1)";
        }
        auto expression = m_window.Expression(text);
        double decay = ratio < 1 ? ratio * natural : natural;
        double damped = ratio < 1 ? natural * std::sqrt(1 - ratio * ratio) : 0;
        expression.SetScalarParameter(L"s", float(track.start - m_window.m_clock.Origin()));
        expression.SetScalarParameter(L"r", float(1.0 / track.duration));
        expression.SetScalarParameter(L"n", float(std::isinf(track.times) ? 1e9 : track.times));
        expression.SetScalarParameter(L"L", float(curve.values[3]));
        expression.SetScalarParameter(L"d", float(decay));
        expression.SetScalarParameter(L"w", float(damped));
        expression.SetScalarParameter(L"q", float(ratio < 1 ? decay / damped : 0));
        expression.SetScalarParameter(L"v", float(keys[0].value[c]));
        expression.SetScalarParameter(L"u", float(keys[1].value[c] - keys[0].value[c]));
        expression.SetScalarParameter(L"a", float(a));
        expression.SetScalarParameter(L"b", float(b));
        expression.SetScalarParameter(L"o", float(track.holds ? a * KeyValue(track, EndPoint(track), c) + b : own));
        target.StartAnimation(property, expression);
        auto& moving = *node.moving;
        moving.bound.push_back({ target, property });
        char played[160];
        std::snprintf(played, sizeof played, "%s %ls #%llu.%d %g %g %g spring", m_window.NameOf(target).c_str(), property, (unsigned long long)track.id, c, a,
            b, own);
        moving.plays.push_back(played);
        return true;
    }

    void Renderer::Drive(Node& node, CompositionObject const& target, wchar_t const* property, Use const& use, double a, double b, double own)
    {
        if (m_window.m_springs == SpringWay::Expression && DriveSpring(node, target, property, use, a, b, own))
        {
            return;
        }
        auto const& track = *use.track;
        auto const& keys = track.keys;
        int c = use.component;
        auto animation = m_compositor.CreateScalarKeyFrameAnimation();
        ++m_window.m_created;
        animation.Duration(Seconds(Long));
        bool clamps = use.is_opacity && !StaysAShare(track, c, a, b);
        auto value = [&](double v) { return float(clamps ? std::clamp(a * v + b, 0.0, 1.0) : a * v + b); };
        auto sample = [&](LoomCurve const& curve, double from, double to, double at0, double at1) {
            int steps = m_window.SpringSteps(curve, std::abs(a * (to - from)), Precision(property));
            for (int i = 1; i < steps; ++i)
            {
                double u = double(i) / steps;
                double f = loom_curve_at(&curve, u);
                animation.InsertKeyFrame(float(at0 + (at1 - at0) * u), value(from + (to - from) * f), m_window.m_linear);
            }
            animation.InsertKeyFrame(float(at1), value(to), m_window.m_linear);
        };
        animation.InsertKeyFrame(0, value(keys[0].value[c]));
        for (size_t j = 1; j < keys.size(); ++j)
        {
            auto const& from = keys[j - 1];
            auto const& to = keys[j];
            double at0 = from.at * Inner;
            double at1 = std::max(to.at * Inner, at0);
            auto const& curve = from.curve;
            switch (curve.kind)
            {
            case LOOM_CURVE_BEZIER:
                if (clamps && !(IsShare(curve.values[1]) && IsShare(curve.values[3])))
                {
                    sample(curve, from.value[c], to.value[c], at0, at1);
                    break;
                }
                animation.InsertKeyFrame(float(at1), value(to.value[c]),
                    m_compositor.CreateCubicBezierEasingFunction(
                        { float(curve.values[0]), float(curve.values[1]) }, { float(curve.values[2]), float(curve.values[3]) }));
                break;
            case LOOM_CURVE_HOLD:
                animation.InsertKeyFrame(float(at1), value(to.value[c]), m_window.m_step);
                break;
            case LOOM_CURVE_SPRING:
                sample(curve, from.value[c], to.value[c], at0, at1);
                break;
            default:
                animation.InsertKeyFrame(float(at1), value(to.value[c]), m_window.m_linear);
                break;
            }
        }
        animation.InsertKeyFrame(1, track.holds ? value(KeyValue(track, EndPoint(track), c)) : float(own), m_window.m_linear);
        auto controller = m_window.Control(target, property, animation, track);
        auto& moving = *node.moving;
        moving.bound.push_back({ target, property, std::move(controller) });
        char text[160];
        std::snprintf(text, sizeof text, "%s %ls #%llu.%d %g %g %g", m_window.NameOf(target).c_str(), property, (unsigned long long)track.id, c, a, b,
            own);
        moving.plays.push_back(text);
    }

    void Renderer::DriveColor(Node& node, CompositionColorBrush const& brush, Track const& track, LoomColor own)
    {
        if (!brush)
        {
            return;
        }
        auto const& keys = track.keys;
        auto animation = m_compositor.CreateColorKeyFrameAnimation();
        ++m_window.m_created;
        animation.Duration(Seconds(Long));
        animation.InterpolationColorSpace(CompositionColorSpace::Rgb);
        auto color = [](double const* argb) {
            auto c = ColorFrom(argb);
            return winrt::Windows::UI::Color{ uint8_t(c >> 24), uint8_t(c >> 16), uint8_t(c >> 8), uint8_t(c) };
        };
        animation.InsertKeyFrame(0, color(keys[0].value));
        for (size_t j = 1; j < keys.size(); ++j)
        {
            auto const& from = keys[j - 1];
            auto const& to = keys[j];
            double at0 = from.at * Inner;
            double at1 = std::max(to.at * Inner, at0);
            auto const& curve = from.curve;
            if (curve.kind == LOOM_CURVE_BEZIER)
            {
                animation.InsertKeyFrame(float(at1), color(to.value),
                    m_compositor.CreateCubicBezierEasingFunction(
                        { float(curve.values[0]), float(curve.values[1]) }, { float(curve.values[2]), float(curve.values[3]) }));
                continue;
            }
            if (curve.kind == LOOM_CURVE_HOLD)
            {
                animation.InsertKeyFrame(float(at1), color(to.value), m_window.m_step);
                continue;
            }
            if (curve.kind == LOOM_CURVE_SPRING)
            {
                double distance = 0;
                for (int c = 0; c < 4; ++c)
                {
                    distance = std::max(distance, std::abs(to.value[c] - from.value[c]));
                }
                int steps = m_window.SpringSteps(curve, distance, 1e-3);
                for (int i = 1; i < steps; ++i)
                {
                    double u = double(i) / steps;
                    double f = loom_curve_at(&curve, u);
                    double mixed[4];
                    for (int c = 0; c < 4; ++c)
                    {
                        mixed[c] = from.value[c] + (to.value[c] - from.value[c]) * f;
                    }
                    animation.InsertKeyFrame(float(at0 + (at1 - at0) * u), color(mixed), m_window.m_linear);
                }
            }
            animation.InsertKeyFrame(float(at1), color(to.value), m_window.m_linear);
        }
        auto rest = ArgbOf(own);
        if (track.holds)
        {
            for (int c = 0; c < 4; ++c)
            {
                rest[c] = KeyValue(track, EndPoint(track), c);
            }
        }
        animation.InsertKeyFrame(1, color(rest.data()), m_window.m_linear);
        auto controller = m_window.Control(brush, L"Color", animation, track);
        node.moving->bound.push_back({ brush, L"Color", std::move(controller) });
        char text[96];
        std::snprintf(text, sizeof text, "%s Color #%llu %08x", m_window.NameOf(brush).c_str(), (unsigned long long)track.id, own);
        node.moving->plays.push_back(text);
    }

    void Renderer::Express(Node& node, CompositionObject const& target, wchar_t const* property, std::string const& text)
    {
        auto expression = m_compositor.CreateExpressionAnimation(winrt::to_hstring(text));
        ++m_window.m_created;
        expression.SetReferenceParameter(L"m", node.moving->channels);
        target.StartAnimation(property, expression);
        node.moving->bound.push_back({ target, property });
        node.moving->plays.push_back(m_window.NameOf(target) + " " + winrt::to_string(property) + " = " + text);
    }

    void Renderer::Unbind(Node& node)
    {
        if (!node.moving)
        {
            return;
        }
        auto& moving = *node.moving;
        m_window.Release(moving.bound, true);
        bool repaint = moving.sized || moving.fill || moving.line || moving.tint || moving.outer || moving.trim || moving.stroke;
        moving.plays.clear();
        if (moving.channels)
        {
            m_window.Unname(node.taken, moving.channels);
            moving.channels = nullptr;
        }
        if (moving.hangs)
        {
            if (node.control)
            {
                PutBack(node.control->Root(), *moving.hangs);
            }
            if (node.guest)
            {
                PutBack(node.guest, *moving.hangs);
            }
            moving.hangs.reset();
        }
        moving.sized = false;
        moving.offsets = false;
        float nan = std::numeric_limits<float>::quiet_NaN();
        node.written = { nan, nan, nan };
        node.size = { nan, nan };
        node.opacity = nan;
        node.turned = true;
        if (repaint)
        {
            Unpaint(node);
        }
    }

    void Renderer::Loosen(Node& node)
    {
        auto sets = [](Tracks const& tracks) {
            return tracks && std::any_of(tracks->begin(), tracks->end(), [](Track const& track) { return track.property == LOOM_PROPERTY_VALUE; });
        };
        bool driven = node.control && !node.control->Glides().empty() && node.moving && (sets(node.moving->tracks) || sets(node.tracks));
        Unbind(node);
        if (driven)
        {
            node.control->Rest();
        }
    }

    uint64_t Renderer::ValueAnimation(Node const& node)
    {
        if (node.tracks)
        {
            for (auto const& track : *node.tracks)
            {
                if (track.property == LOOM_PROPERTY_VALUE)
                {
                    return track.id;
                }
            }
        }
        return 0;
    }

    void Renderer::DriveControl(Node& node)
    {
        auto const& control = *node.control;
        double by = 0;
        double from = 0;
        control.Map(by, from);
        for (auto const& track : *node.moving->tracks)
        {
            if (track.property != LOOM_PROPERTY_VALUE || !(track.components & 1) || control.Ignores(track.id))
            {
                continue;
            }
            for (auto const& glide : control.Glides())
            {
                Drive(node, glide.target, glide.property, { &track, 0 }, glide.by * by, glide.by * from + glide.from,
                    glide.by * control.Part() + glide.from);
            }
        }
    }

    bool Renderer::PlacedFromTheRight(Node const& node) const
    {
        auto parent = m_nodes.find(node.parent);
        return (parent == m_nodes.end() ? node.flags : parent->second.flags) & LOOM_IS_RIGHT_TO_LEFT;
    }

    void Renderer::HangOnTheRight(Visual const& visual, double width)
    {
        auto at = visual.Offset();
        visual.RelativeOffsetAdjustment({ 1, 0, 0 });
        visual.Offset({ float(at.x - width), at.y, at.z });
    }

    void Renderer::PutBack(Visual const& visual, double width)
    {
        auto at = visual.Offset();
        visual.RelativeOffsetAdjustment({ 0, 0, 0 });
        visual.Offset({ float(at.x + width), at.y, at.z });
    }

    void Renderer::Hang(Node& node)
    {
        double width = node.frame.width;
        node.moving->hangs = width;
        for (auto const& decoration : node.decorations)
        {
            if (decoration.RelativeSizeAdjustment().x == 0)
            {
                HangOnTheRight(decoration, width);
            }
        }
        if (node.control)
        {
            HangOnTheRight(node.control->Root(), width);
        }
        if (node.guest)
        {
            HangOnTheRight(node.guest, width);
        }
    }

    void Renderer::Bind(Node& node)
    {
        auto& moving = *node.moving;
        moving.tracks = node.tracks;
        auto const& pose = moving.pose;
        Use uses[Channels]{};
        for (auto const& track : *moving.tracks)
        {
            for (int c = 0; c < 4; ++c)
            {
                if ((track.components & (1 << c)) == 0)
                {
                    continue;
                }
                int channel = ChannelOf(track.property, c);
                if (channel >= 0)
                {
                    uses[channel] = { &track, c };
                }
            }
        }
        double statics[Channels] = { 0, 0, 0, 0, pose.opacity, pose.fade, pose.offset.x, pose.offset.y, pose.shift.x, pose.shift.y,
            pose.scale.x, pose.scale.y, pose.grow.x, pose.grow.y, pose.rotation, pose.tilt.x, pose.tilt.y };
        auto moves = [&](int channel) { return uses[channel].track != nullptr; };

        bool matrix = moves(ScaleX) || moves(ScaleY) || moves(GrowX) || moves(GrowY) || moves(Rotation) || moves(TiltX) || moves(TiltY) ||
            pose.mirrored && moves(FW);
        bool anchored = matrix && (pose.anchor.x != 0 || pose.anchor.y != 0);
        bool shared[Channels]{};
        if (matrix)
        {
            for (int ch : { ScaleX, ScaleY, GrowX, GrowY, Rotation, TiltX, TiltY })
            {
                shared[ch] = moves(ch);
            }
            shared[FW] = (anchored || pose.mirrored) && moves(FW);
            shared[FH] = anchored && moves(FH);
        }
        if (moves(Opacity) && moves(Fade))
        {
            shared[Opacity] = shared[Fade] = true;
        }
        int sums[2][3] = { { FX, OX, SX }, { FY, OY, SY } };
        for (auto const& sum : sums)
        {
            int count = 0;
            for (int ch : sum)
            {
                count += moves(ch) ? 1 : 0;
            }
            if (count > 1)
            {
                for (int ch : sum)
                {
                    shared[ch] = shared[ch] || moves(ch);
                }
            }
        }
        for (int ch = 0; ch < Channels; ++ch)
        {
            if (!shared[ch])
            {
                continue;
            }
            if (!moving.channels)
            {
                moving.channels = m_compositor.CreatePropertySet();
                ++m_window.m_created;
                m_window.Name(node.taken, moving.channels, "channels");
            }
            auto name = winrt::to_hstring(Names[ch]);
            moving.channels.InsertScalar(name, float(statics[ch]));
            Drive(node, moving.channels, name.c_str(), uses[ch], 1, 0, statics[ch]);
        }
        auto term = [&](int ch) { return shared[ch] ? std::string("m.") + Names[ch] : Number(statics[ch]); };

        auto const& visual = node.visual;
        double pad = PadOf(node);
        double y = 0;
        double x = BaseX(node, y);
        double bases[2] = { x - pose.offset.x - pose.shift.x, y - pose.offset.y - pose.shift.y };
        wchar_t const* axes[2] = { L"Offset.X", L"Offset.Y" };
        for (int axis = 0; axis < 2; ++axis)
        {
            auto const& sum = sums[axis];
            int count = 0;
            int only = -1;
            for (int ch : sum)
            {
                if (moves(ch))
                {
                    ++count;
                    only = ch;
                }
            }
            if (count == 0)
            {
                continue;
            }
            moving.offsets = true;
            double base = bases[axis];
            if (count == 1)
            {
                double rest = base;
                for (int ch : sum)
                {
                    if (ch != only)
                    {
                        rest += statics[ch];
                    }
                }
                Drive(node, visual, axes[axis], uses[only], 1, rest, rest + statics[only]);
            }
            else
            {
                Express(node, visual, axes[axis], term(sum[0]) + "+" + term(sum[1]) + "+" + term(sum[2]) + "+" + Number(base));
            }
        }

        double sizes[2] = { node.frame.width, node.frame.height };
        wchar_t const* sides[2] = { L"Size.X", L"Size.Y" };
        for (int axis = 0; axis < 2; ++axis)
        {
            int ch = FW + axis;
            if (!moves(ch))
            {
                continue;
            }
            moving.sized = true;
            double size = sizes[axis];
            Drive(node, visual, sides[axis], uses[ch], 1, size + 2 * pad, size + 2 * pad);
            if (node.form == 2)
            {
                Drive(node, node.sprite, sides[axis], uses[ch], 1, size, size);
                Drive(node, node.inner, sides[axis], uses[ch], 1, size, size);
            }
            if (auto clip = (node.inner ? node.inner : node.visual).Clip())
            {
                if (auto geometric = clip.try_as<CompositionGeometricClip>())
                {
                    auto geometry = geometric.Geometry();
                    if (geometry.try_as<CompositionRectangleGeometry>() || geometry.try_as<CompositionRoundedRectangleGeometry>())
                    {
                        Drive(node, geometry, sides[axis], uses[ch], 1, size, size);
                    }
                }
            }
        }

        if (moves(FW) && !pose.mirrored && !node.scroller && PlacedFromTheRight(node))
        {
            Hang(node);
        }

        if (moves(Opacity) || moves(Fade))
        {
            if (shared[Opacity])
            {
                auto stays = [&](int ch) { return StaysAShare(*uses[ch].track, uses[ch].component, 1, 0); };
                Express(node, visual, L"Opacity", stays(Opacity) && stays(Fade) ? "m.o*m.f" : "Clamp(m.o*m.f,0,1)");
            }
            else if (moves(Opacity))
            {
                Drive(node, visual, L"Opacity", { uses[Opacity].track, uses[Opacity].component, true }, pose.fade, 0, pose.opacity * pose.fade);
            }
            else
            {
                Drive(node, visual, L"Opacity", { uses[Fade].track, uses[Fade].component, true }, pose.opacity, 0, pose.opacity * pose.fade);
            }
        }

        if (matrix)
        {
            std::string ax = Number(pose.anchor.x * node.frame.width + pad);
            std::string ay = Number(pose.anchor.y * node.frame.height + pad);
            if (shared[FW])
            {
                ax = Number(pose.anchor.x) + "*(m.fw+" + Number(node.frame.width) + ")+" + Number(pad);
            }
            if (shared[FH])
            {
                ay = Number(pose.anchor.y) + "*(m.fh+" + Number(node.frame.height) + ")+" + Number(pad);
            }
            std::string text;
            if (pose.mirrored)
            {
                std::string across = Number(node.frame.width + 2 * pad) + (shared[FW] ? "+m.fw" : "");
                text = "Matrix4x4.CreateScale(Vector3(-1,1,1))*Matrix4x4.CreateTranslation(Vector3(" + across + ",0,0))*";
            }
            text += "Matrix4x4.CreateTranslation(Vector3(-(" + ax + "),-(" + ay + "),0))";
            if (pose.matrixed)
            {
                text += "*" + MatrixText(pose.matrix);
            }
            if (moves(TiltX) || pose.tilt.x != 0)
            {
                text += "*Matrix4x4.CreateFromAxisAngle(Vector3(1,0,0)," + term(TiltX) + "*" + Number(Degrees) + ")";
            }
            if (moves(TiltY) || pose.tilt.y != 0)
            {
                text += "*Matrix4x4.CreateFromAxisAngle(Vector3(0,1,0)," + term(TiltY) + "*" + Number(Degrees) + ")";
            }
            if (pose.perspective > 0)
            {
                auto p = Identity();
                p[11] = -1.0 / pose.perspective;
                text += "*" + MatrixText(p);
            }
            if (moves(Rotation) || pose.rotation != 0)
            {
                text += "*Matrix4x4.CreateFromAxisAngle(Vector3(0,0,1)," + term(Rotation) + "*" + Number(Degrees) + ")";
            }
            text += "*Matrix4x4.CreateScale(Vector3(" + term(ScaleX) + "*" + term(GrowX) + "," + term(ScaleY) + "*" + term(GrowY) + ",1))";
            text += "*Matrix4x4.CreateTranslation(Vector3(" + ax + "," + ay + ",0))";
            Express(node, visual, L"TransformMatrix", text);
        }

        if (moving.looks != 0)
        {
            BindLooks(node, uses[FW].track ? &uses[FW] : nullptr, uses[FH].track ? &uses[FH] : nullptr);
        }
        if (node.control)
        {
            DriveControl(node);
        }
    }

    void Renderer::BindLooks(Node& node, Use const* wide, Use const* tall)
    {
        auto& moving = *node.moving;
        auto const& look = node.look;
        auto const& box = look.box;
        bool path = look.holds == Holds::Path;
        auto find = [&](LoomProperty property) -> Track const* {
            for (auto const& track : *moving.tracks)
            {
                if (track.property == property)
                {
                    return &track;
                }
            }
            return nullptr;
        };
        if (auto const* track = find(LOOM_PROPERTY_BACKGROUND))
        {
            DriveColor(node, moving.fill, *track, path ? look.Path().fill : box.background);
        }
        if (auto const* track = find(LOOM_PROPERTY_BORDER_COLOR))
        {
            DriveColor(node, moving.line, *track, path ? look.Path().line : box.line);
        }
        if (auto const* track = find(LOOM_PROPERTY_FOREGROUND))
        {
            DriveColor(node, moving.tint, *track,
                look.holds == Holds::Image  ? look.Image().tint
                : look.holds == Holds::Text ? look.Text().Color()
                                            : 0);
        }
        auto const* corners = find(LOOM_PROPERTY_CORNERS);
        auto const* widths = find(LOOM_PROPERTY_BORDER_WIDTH);
        if (corners && !(corners->components & 1))
        {
            corners = nullptr;
        }
        if (widths && !(widths->components & 1))
        {
            widths = nullptr;
        }
        double width = path ? look.Path().width : box.border[0];
        double radius = box.UniformCorners() ? std::clamp(box.corners[0], 0.0, std::max(0.0, std::min(box.width, box.height) / 2)) : 0;
        if (widths && moving.stroke)
        {
            Drive(node, moving.stroke, L"StrokeThickness", { widths, 0 }, 1, 0, width);
        }
        if (moving.outer)
        {
            if (corners)
            {
                Drive(node, moving.outer, L"CornerRadius.X", { corners, 0 }, 1, 0, radius);
                Drive(node, moving.outer, L"CornerRadius.Y", { corners, 0 }, 1, 0, radius);
            }
            if (wide)
            {
                Drive(node, moving.outer, L"Size.X", *wide, 1, box.width, box.width);
            }
            if (tall)
            {
                Drive(node, moving.outer, L"Size.Y", *tall, 1, box.height, box.height);
            }
        }
        if (moving.inset)
        {
            if (widths)
            {
                Drive(node, moving.inset, L"Offset.X", { widths, 0 }, 0.5, 0, width / 2);
                Drive(node, moving.inset, L"Offset.Y", { widths, 0 }, 0.5, 0, width / 2);
                if (!wide && !tall)
                {
                    Drive(node, moving.inset, L"Size.X", { widths, 0 }, -1, box.width, box.width - width);
                    Drive(node, moving.inset, L"Size.Y", { widths, 0 }, -1, box.height, box.height - width);
                }
            }
            if (wide && !widths)
            {
                Drive(node, moving.inset, L"Size.X", *wide, 1, box.width - width, box.width - width);
            }
            if (tall && !widths)
            {
                Drive(node, moving.inset, L"Size.Y", *tall, 1, box.height - width, box.height - width);
            }
            if (corners || widths)
            {
                if (!moving.channels)
                {
                    moving.channels = m_compositor.CreatePropertySet();
                    ++m_window.m_created;
                    m_window.Name(node.taken, moving.channels, "channels");
                }
                if (widths && wide)
                {
                    moving.channels.InsertScalar(L"bw", float(box.width));
                    Drive(node, moving.channels, L"bw", *wide, 1, box.width, box.width);
                }
                if (widths && tall)
                {
                    moving.channels.InsertScalar(L"bh", float(box.height));
                    Drive(node, moving.channels, L"bh", *tall, 1, box.height, box.height);
                }
                std::string c = Number(radius);
                std::string w = Number(width);
                if (corners)
                {
                    moving.channels.InsertScalar(L"c", float(radius));
                    Drive(node, moving.channels, L"c", { corners, 0 }, 1, 0, radius);
                    c = "m.c";
                }
                if (widths)
                {
                    moving.channels.InsertScalar(L"w", float(width));
                    Drive(node, moving.channels, L"w", { widths, 0 }, 1, 0, width);
                    w = "m.w";
                }
                if (widths && (wide || tall))
                {
                    std::string bw = wide ? "m.bw" : Number(box.width);
                    std::string bh = tall ? "m.bh" : Number(box.height);
                    Express(node, moving.inset, L"Size", "Vector2(Max(" + bw + "-m.w,0),Max(" + bh + "-m.w,0))");
                }
                std::string inner = "Max(" + c + "-" + w + "/2,0)";
                Express(node, moving.inset, L"CornerRadius", "Vector2(" + inner + "," + inner + ")");
            }
        }
        for (auto const& [geometry, edge] : moving.paths)
        {
            DrivePath(node, geometry, edge, wide, tall, corners, widths);
        }
        if (auto const* track = find(LOOM_PROPERTY_SHADOW))
        {
            auto shadow = Caster(node).Shadow().try_as<DropShadow>();
            auto const& cast = look.Cast();
            if (shadow)
            {
                double alpha = double(cast.color >> 24) / 255.0;
                wchar_t const* names[4] = { L"Opacity", L"BlurRadius", L"Offset.X", L"Offset.Y" };
                double scales[4] = { alpha, ShadowFactor, 1, 1 };
                double owns[4] = { cast.opacity * alpha, cast.radius * ShadowFactor, cast.x, cast.y };
                for (int c = 0; c < 4; ++c)
                {
                    if (track->components & (1 << c))
                    {
                        Drive(node, shadow, names[c], { track, c, c == 0 }, scales[c], 0, owns[c]);
                    }
                }
            }
        }
        if (moving.gradient && (wide || tall))
        {
            auto const& fill = look.Fill();
            Use const* uses[2] = { wide, tall };
            double sizes[2] = { box.width, box.height };
            auto put = [&](wchar_t const* x, wchar_t const* y, double fx, double fy) {
                wchar_t const* names[2] = { x, y };
                double at[2] = { fx, fy };
                for (int i = 0; i < 2; ++i)
                {
                    if (uses[i])
                    {
                        Drive(node, moving.gradient, names[i], *uses[i], at[i], at[i] * sizes[i], at[i] * sizes[i]);
                    }
                }
            };
            if (auto radial = moving.gradient.try_as<CompositionRadialGradientBrush>())
            {
                put(L"EllipseCenter.X", L"EllipseCenter.Y", fill.start.x, fill.start.y);
                put(L"EllipseRadius.X", L"EllipseRadius.Y", std::abs(fill.end.x - fill.start.x), std::abs(fill.end.y - fill.start.y));
            }
            else
            {
                put(L"StartPoint.X", L"StartPoint.Y", fill.start.x, fill.start.y);
                put(L"EndPoint.X", L"EndPoint.Y", fill.end.x, fill.end.y);
            }
        }
        if (moving.shade && box.shaded)
        {
            auto const& shade = look.Edge();
            bool upright = shade.Upright();
            auto const* use = upright ? tall : wide;
            double size = upright ? box.height : box.width;
            auto put = [&](wchar_t const* name, Along const& along) {
                if (use && along.share != 0)
                {
                    Drive(node, moving.shade, name, *use, along.share, along.At(size), along.At(size));
                }
            };
            put(upright ? L"StartPoint.Y" : L"StartPoint.X", shade.Start());
            put(upright ? L"EndPoint.Y" : L"EndPoint.X", shade.End());
        }
        if (moving.trim && path)
        {
            auto const& line = look.Path();
            for (auto const& track : *moving.tracks)
            {
                if (track.property != LOOM_PROPERTY_STROKE)
                {
                    continue;
                }
                if (track.components & 1)
                {
                    Drive(node, moving.trim, L"TrimStart", { &track, 0 }, 1, 0, line.from);
                }
                if (track.components & 2)
                {
                    Drive(node, moving.trim, L"TrimEnd", { &track, 1 }, 1, 0, line.to);
                }
            }
        }
    }

    void Renderer::DrivePath(Node& node, CompositionPathGeometry const& geometry, Edge edge, Use const* wide, Use const* tall,
        Track const* corners, Track const* widths)
    {
        Track const* lead = nullptr;
        for (auto const* track : { wide ? wide->track : nullptr, tall ? tall->track : nullptr, corners, widths })
        {
            if (track && (!lead || track->End() > lead->End()))
            {
                lead = track;
            }
        }
        if (!lead)
        {
            return;
        }
        auto value = [&](Track const& track, double x, int c) {
            if (&track == lead || (track.start == lead->start && track.duration == lead->duration))
            {
                return KeyValue(track, x, c);
            }
            double y = std::clamp((lead->start + x * lead->duration - track.start) / track.duration, 0.0, 1.0);
            return KeyValue(track, y, c);
        };
        auto const& rest = node.look.box;
        auto shape = [&](double x) {
            Box box = rest;
            if (wide)
            {
                box.width = std::max(0.0, node.frame.width + value(*wide->track, x, wide->component));
            }
            if (tall)
            {
                box.height = std::max(0.0, node.frame.height + value(*tall->track, x, tall->component));
            }
            if (corners)
            {
                for (int c = 0; c < 4; ++c)
                {
                    if (corners->components & (1 << c))
                    {
                        box.corners[c] = value(*corners, x, c);
                    }
                }
            }
            if (widths)
            {
                std::fill(std::begin(box.border), std::end(box.border), std::max(0.0, value(*widths, x, 0)));
            }
            return box;
        };
        auto numbers = [](Box const& box) {
            return std::array<double, 9>{ box.width, box.height, box.corners[0], box.corners[1], box.corners[2], box.corners[3], box.border[0],
                box.border[1], box.border[2] };
        };
        int steps = 8;
        for (; steps < 64; steps *= 2)
        {
            double worst = 0;
            for (int i = 0; i < steps; ++i)
            {
                auto a = numbers(shape(double(i) / steps));
                auto b = numbers(shape(double(i + 1) / steps));
                auto m = numbers(shape((i + 0.5) / steps));
                for (size_t k = 0; k < m.size(); ++k)
                {
                    worst = std::max(worst, std::abs((a[k] + b[k]) / 2 - m[k]));
                }
            }
            if (worst <= 0.1)
            {
                break;
            }
        }
        bool around = edge == Edge::Around;
        double reach = around ? ReachOf(node) : 0;
        auto path = [&](Box const& box) {
            switch (edge)
            {
            case Edge::Ring:
                return PathOf(RingPath(m_factory, box, true));
            case Edge::Middle:
                return PathOf(MiddlePath(m_factory, box, true));
            case Edge::Inner:
                return PathOf(InnerPath(m_factory, box, true));
            case Edge::Around:
                return PathOf(AroundPath(m_factory, box, reach, true));
            default:
                return PathOf(OuterPath(m_factory, box, true));
            }
        };
        auto animation = m_compositor.CreatePathKeyFrameAnimation();
        ++m_window.m_created;
        ++m_window.m_path_animations;
        animation.Duration(Seconds(Long));
        animation.InsertKeyFrame(0, path(shape(0)));
        for (int i = 1; i <= steps; ++i)
        {
            animation.InsertKeyFrame(float(Inner * i / steps), path(shape(double(i) / steps)), m_window.m_linear);
        }
        animation.InsertKeyFrame(1, path(lead->holds ? shape(1) : rest), m_window.m_linear);
        auto controller = m_window.Control(geometry, L"Path", animation, *lead);
        auto& moving = *node.moving;
        moving.bound.push_back({ geometry, L"Path", std::move(controller) });
        char text[160];
        std::snprintf(text, sizeof text, "%s Path #%llu %s %d keys", m_window.NameOf(geometry).c_str(), (unsigned long long)lead->id, edge == Edge::Ring ? "ring" : edge == Edge::Middle ? "middle" : edge == Edge::Inner ? "inner" : around ? "around" : "outer",
            steps + 1);
        moving.plays.push_back(text);
    }
}
