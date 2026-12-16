#include "Natives.h"

#include "Scroll.h"

#include <algorithm>
#include <cmath>
#include <limits>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIControls;
    using namespace winrt::Windows::Foundation::Numerics;

    using winrt::UIHosting::ElementCompositionPreview;

    namespace
    {
        constexpr size_t Spares = 32;
        constexpr double Wide = 160;

        wchar_t const* const SwitchColors[] = { L"ToggleSwitchFillOn", L"ToggleSwitchFillOnPointerOver", L"ToggleSwitchFillOnPressed",
            L"ToggleSwitchStrokeOn", L"ToggleSwitchStrokeOnPointerOver", L"ToggleSwitchStrokeOnPressed" };
        wchar_t const* const SliderColors[] = { L"SliderTrackValueFill", L"SliderTrackValueFillPointerOver", L"SliderTrackValueFillPressed",
            L"SliderThumbBackground", L"SliderThumbBackgroundPointerOver", L"SliderThumbBackgroundPressed" };
        wchar_t const* const SegmentColors[] = { L"ToggleButtonBackgroundChecked", L"ToggleButtonBackgroundCheckedPointerOver",
            L"ToggleButtonBackgroundCheckedPressed" };

        bool Same(LoomRect const& a, LoomRect const& b)
        {
            return a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height;
        }

        LoomRect Shared(LoomRect const& a, LoomRect const& b)
        {
            double x = std::max(a.x, b.x);
            double y = std::max(a.y, b.y);
            return { x, y, std::max(0.0, std::min(a.x + a.width, b.x + b.width) - x),
                std::max(0.0, std::min(a.y + a.height, b.y + b.height) - y) };
        }

        winrt::Windows::Foundation::Rect RectOf(LoomRect const& rect)
        {
            return { float(rect.x), float(rect.y), float(rect.width), float(rect.height) };
        }

        std::string_view TextOf(LoomString text)
        {
            return { text.data, text.size };
        }

        void Remove(Canvas const& parent, UIElement const& element)
        {
            uint32_t index = 0;
            if (parent && parent.Children().IndexOf(element, index))
            {
                parent.Children().RemoveAt(index);
            }
        }

        void Tint(FrameworkElement const& element, LoomControlKind kind, LoomColor color)
        {
            if (!color)
            {
                return;
            }
            winrt::UIMedia::SolidColorBrush brush({ uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) });
            auto set = [&](auto const& names) {
                for (auto name : names)
                {
                    element.Resources().Insert(winrt::box_value(name), brush);
                }
            };
            switch (kind)
            {
            case LOOM_CONTROL_SWITCH:
                set(SwitchColors);
                break;
            case LOOM_CONTROL_SLIDER:
                set(SliderColors);
                break;
            case LOOM_CONTROL_SEGMENTS:
                set(SegmentColors);
                break;
            default:
                element.as<Control>().Foreground(brush);
                break;
            }
        }
    }

    bool Natives::Playing::Ended(double now) const
    {
        return !(duration > 0) || now >= start + duration * times;
    }

    double Natives::Playing::At(double now) const
    {
        double turn = std::max(0.0, (now - start) / duration);
        double whole = std::floor(turn);
        double along = turn - whole;
        if (reverses && std::fmod(whole, 2) == 1)
        {
            along = 1 - along;
        }
        for (size_t i = 1; i < keys.size(); ++i)
        {
            auto const& from = keys[i - 1];
            auto const& to = keys[i];
            if (along <= to.at)
            {
                double length = to.at - from.at;
                double part = length > 0 ? loom_curve_at(&from.curve, std::clamp((along - from.at) / length, 0.0, 1.0)) : 1;
                return from.value[0] + (to.value[0] - from.value[0]) * part;
            }
        }
        return keys.back().value[0];
    }

    Natives::Natives(Canvas const& root, Renderer& renderer, Changed changed) :
        m_root(root), m_renderer(renderer), m_changed(std::move(changed)),
        m_compositor(ElementCompositionPreview::GetElementVisual(root).Compositor())
    {
        m_samples.Opacity(0);
        m_samples.IsHitTestVisible(false);
        m_root.Children().Append(m_samples);
    }

    Natives::~Natives()
    {
        m_natives.clear();
        m_spare.clear();
        m_lanes.clear();
        m_root.Children().Clear();
    }

    void Natives::Theme(bool dark, bool right_to_left)
    {
        m_root.RequestedTheme(dark ? ElementTheme::Dark : ElementTheme::Light);
        m_sizes.clear();
        m_titles.clear();
        if (std::exchange(m_right_to_left, right_to_left) == right_to_left)
        {
            return;
        }
        auto direction = right_to_left ? FlowDirection::RightToLeft : FlowDirection::LeftToRight;
        for (auto& [id, native] : m_natives)
        {
            native->element.FlowDirection(direction);
        }
        for (auto& native : m_spare)
        {
            native->element.FlowDirection(direction);
        }
    }

    FrameworkElement Natives::Build(Kind const& kind) const
    {
        FrameworkElement element{ nullptr };
        switch (kind.control)
        {
        case LOOM_CONTROL_SWITCH:
        {
            ToggleSwitch made;
            made.OnContent(nullptr);
            made.OffContent(nullptr);
            made.MinWidth(0);
            element = made;
            break;
        }
        case LOOM_CONTROL_SLIDER:
        {
            Slider made;
            made.IsThumbToolTipEnabled(false);
            element = made;
            break;
        }
        case LOOM_CONTROL_PROGRESS:
            element = ProgressBar();
            element.IsHitTestVisible(false);
            break;
        case LOOM_CONTROL_SPINNER:
        {
            ProgressRing made;
            made.IsActive(true);
            made.MinWidth(0);
            made.MinHeight(0);
            made.IsHitTestVisible(false);
            element = made;
            break;
        }
        default:
            element = Grid();
            break;
        }
        if (auto control = element.try_as<Control>())
        {
            control.IsTabStop(false);
            Tint(element, kind.control, kind.tint);
        }
        element.FlowDirection(m_right_to_left ? FlowDirection::RightToLeft : FlowDirection::LeftToRight);
        return element;
    }

    std::unique_ptr<Natives::Native> Natives::Make(Kind const& kind)
    {
        auto native = std::make_unique<Native>();
        auto* here = native.get();
        here->kind = kind;
        here->element = Build(kind);
        if (kind.control == LOOM_CONTROL_SWITCH)
        {
            here->toggled = here->element.as<ToggleSwitch>().Toggled(winrt::auto_revoke, [this, here](auto const&, auto const&) {
                LoomValue value{};
                value.kind = LOOM_VALUE_BOOL;
                value.as.boolean = here->element.as<ToggleSwitch>().IsOn();
                here->value = value.as.boolean ? 1 : 0;
                Told(*here, value);
            });
        }
        else if (kind.control == LOOM_CONTROL_SLIDER)
        {
            here->moved = here->element.as<Slider>().ValueChanged(winrt::auto_revoke, [this, here](auto const&, auto const& args) {
                LoomValue value{};
                value.kind = LOOM_VALUE_NUMBER;
                value.as.number = args.NewValue();
                here->value = value.as.number;
                Told(*here, value);
            });
        }
        return native;
    }

    std::unique_ptr<Natives::Native> Natives::Take(Kind const& kind, Canvas const& parent)
    {
        auto fits = m_spare.end();
        for (auto it = m_spare.begin(); it != m_spare.end(); ++it)
        {
            if ((*it)->kind == kind && (fits == m_spare.end() || (*it)->parent == parent))
            {
                fits = it;
                if ((*it)->parent == parent)
                {
                    break;
                }
            }
        }
        if (fits == m_spare.end())
        {
            return Make(kind);
        }
        auto native = std::move(*fits);
        m_spare.erase(fits);
        return native;
    }

    void Natives::Told(Native& native, LoomValue const& value)
    {
        if (!m_quiet && native.id)
        {
            m_stale = true;
            native.plays.clear();
            m_changed(native.id, value);
        }
    }

    void Natives::Titles(Native& native, LoomControl const& control)
    {
        auto count = control.title_count;
        if (native.titles.size() == count &&
            std::equal(native.titles.begin(), native.titles.end(), control.titles, [](auto const& a, LoomString b) { return a == TextOf(b); }))
        {
            return;
        }
        auto grid = native.element.as<Grid>();
        while (native.buttons.size() > count)
        {
            native.clicked.pop_back();
            native.buttons.pop_back();
            grid.Children().RemoveAtEnd();
            grid.ColumnDefinitions().RemoveAtEnd();
        }
        native.titles.resize(count);
        for (size_t i = 0; i < count; ++i)
        {
            if (i == native.buttons.size())
            {
                winrt::UIPrimitives::ToggleButton button;
                button.IsTabStop(false);
                button.HorizontalAlignment(HorizontalAlignment::Stretch);
                button.VerticalAlignment(VerticalAlignment::Stretch);
                button.MinWidth(0);
                button.Padding({ 8, 5, 8, 6 });
                button.IsEnabled(native.enabled);
                Tint(button, LOOM_CONTROL_SEGMENTS, native.kind.tint);
                Grid::SetColumn(button, int32_t(i));
                grid.ColumnDefinitions().Append(ColumnDefinition());
                grid.Children().Append(button);
                native.clicked.push_back(button.Click(winrt::auto_revoke, [this, here = &native, i](auto const&, auto const&) {
                    Show(*here, double(i), true);
                    LoomValue value{};
                    value.kind = LOOM_VALUE_INT;
                    value.as.integer = int64_t(i);
                    Told(*here, value);
                }));
                native.buttons.push_back(button);
            }
            native.titles[i] = TextOf(control.titles[i]);
            native.buttons[i].Content(winrt::box_value(winrt::to_hstring(native.titles[i])));
        }
        native.value = -1;
    }

    void Natives::Show(Native& native, double value, bool animated)
    {
        ++m_quiet;
        native.value = value;
        switch (native.kind.control)
        {
        case LOOM_CONTROL_SWITCH:
        {
            auto toggle = native.element.as<ToggleSwitch>();
            toggle.IsOn(value != 0);
            if (!animated)
            {
                VisualStateManager::GoToState(toggle, value != 0 ? L"On" : L"Off", false);
            }
            break;
        }
        case LOOM_CONTROL_SLIDER:
        case LOOM_CONTROL_PROGRESS:
            native.element.as<winrt::UIPrimitives::RangeBase>().Value(value);
            break;
        case LOOM_CONTROL_SEGMENTS:
            for (size_t i = 0; i < native.buttons.size(); ++i)
            {
                native.buttons[i].IsChecked(double(i) == std::round(value));
            }
            break;
        default:
            break;
        }
        --m_quiet;
    }

    Natives::Spot Natives::Find(LoomUpdate const& update, uint32_t index)
    {
        Spot spot;
        m_chain.clear();
        for (uint32_t at = index; at != LOOM_NO_INDEX; at = update.items[at].parent)
        {
            if (at != index && update.items[at].kind == LOOM_ITEM_SCROLL)
            {
                spot.list = at;
                break;
            }
            m_chain.push_back(at);
        }
        m_links.clear();
        double x = 0;
        double y = 0;
        for (auto at = m_chain.rbegin(); at != m_chain.rend(); ++at)
        {
            auto const& item = update.items[*at];
            x += item.frame.x;
            y += item.frame.y;
            LoomRect frame{ x, y, item.frame.width, item.frame.height };
            if (auto passage = m_renderer.PassageOf(item.id); passage.visual)
            {
                float3 origin{ float(x - passage.pad), float(y - passage.pad), 0 };
                m_links.push_back({ passage.visual, passage.pin, origin, passage.base });
            }
            if (*at == index)
            {
                spot.frame = frame;
            }
            else if (item.style && item.style->clips)
            {
                spot.clip = spot.clipped ? Shared(spot.clip, frame) : frame;
                spot.clipped = true;
            }
        }
        std::reverse(m_links.begin(), m_links.end());
        return spot;
    }

    void Natives::Trail(UIElement const& element, Follow& follow, double x, double y)
    {
        if (m_links == follow.links && (m_links.empty() || (follow.x == x && follow.y == y)))
        {
            return;
        }
        follow.links = m_links;
        follow.x = x;
        follow.y = y;
        if (m_links.empty())
        {
            element.StopAnimation(follow.transform);
            element.StopAnimation(follow.opacity);
            element.TransformMatrix(float4x4::identity());
            element.Opacity(1);
            follow.transform = nullptr;
            follow.opacity = nullptr;
            return;
        }
        std::wstring transform = L"Matrix4x4.CreateTranslation(at)";
        std::wstring opacity;
        for (size_t i = 0; i < m_links.size(); ++i)
        {
            auto n = std::to_wstring(i);
            transform += L"*Matrix4x4.CreateTranslation(-o" + n + L")*v" + n + L".TransformMatrix*Matrix4x4.CreateTranslation(o" + n + L"+v" + n +
                L".Offset-b" + n + (m_links[i].pin ? L"+p" + n + L".Offset)" : L")");
            opacity += (i ? L"*v" : L"v") + n + L".Opacity";
        }
        transform += L"*Matrix4x4.CreateTranslation(-at)";
        auto turns = m_compositor.CreateExpressionAnimation(transform);
        auto fades = m_compositor.CreateExpressionAnimation(opacity);
        turns.SetVector3Parameter(L"at", { float(x), float(y), 0 });
        for (size_t i = 0; i < m_links.size(); ++i)
        {
            auto const& link = m_links[i];
            auto n = std::to_wstring(i);
            turns.SetReferenceParameter(L"v" + n, link.visual);
            turns.SetVector3Parameter(L"o" + n, link.origin);
            turns.SetVector3Parameter(L"b" + n, link.base);
            if (link.pin)
            {
                turns.SetReferenceParameter(L"p" + n, link.pin);
            }
            fades.SetReferenceParameter(L"v" + n, link.visual);
        }
        turns.Target(L"TransformMatrix");
        fades.Target(L"Opacity");
        element.StartAnimation(turns);
        element.StartAnimation(fades);
        follow.transform = turns;
        follow.opacity = fades;
    }

    Canvas Natives::Over(LoomUpdate const& update, uint32_t list)
    {
        if (list == LOOM_NO_INDEX)
        {
            return m_root;
        }
        auto id = update.items[list].id;
        auto& kept = m_lanes[id];
        bool made = !kept;
        if (made)
        {
            kept = std::make_unique<Lane>();
            kept->id = id;
            winrt::UIMedia::SolidColorBrush clear(winrt::Windows::UI::Color{});
            kept->view = Canvas();
            kept->view.Background(clear);
            kept->view.Clip(winrt::UIMedia::RectangleGeometry());
            kept->area = Canvas();
            kept->area.Background(clear);
            kept->content = Canvas();
            kept->view.Children().Append(kept->area);
            kept->area.Children().Append(kept->content);
            ElementCompositionPreview::SetIsTranslationEnabled(kept->content, true);
        }
        auto& lane = *kept;
        if (std::exchange(lane.stamp, m_stamp) == m_stamp)
        {
            return lane.content;
        }
        auto spot = Find(update, list);
        auto const& frame = spot.frame;
        if (made || !Same(frame, lane.frame))
        {
            lane.frame = frame;
            Canvas::SetLeft(lane.view, frame.x);
            Canvas::SetTop(lane.view, frame.y);
            for (auto const& canvas : { lane.view, lane.area })
            {
                canvas.Width(frame.width);
                canvas.Height(frame.height);
            }
            lane.view.Clip().Rect({ 0, 0, float(frame.width), float(frame.height) });
        }
        Trail(lane.view, lane.follow, frame.x, frame.y);
        auto parent = Over(update, spot.list);
        if (parent != lane.parent)
        {
            Remove(lane.parent, lane.view);
            parent.Children().Append(lane.view);
            lane.parent = parent;
        }
        auto* scroller = m_renderer.ScrollerOf(id);
        if (scroller && scroller->Content() != lane.moves)
        {
            lane.moves = scroller->Content();
            auto follow = m_compositor.CreateExpressionAnimation(L"Vector3(c.Offset.X,c.Offset.Y,0)");
            follow.SetReferenceParameter(L"c", lane.moves);
            ElementCompositionPreview::GetElementVisual(lane.content).StartAnimation(L"Translation", follow);
            scroller->Through(ElementCompositionPreview::GetElementVisual(lane.view), ElementCompositionPreview::GetElementVisual(lane.area));
        }
        return lane.content;
    }

    void Natives::Apply(LoomUpdate const& update)
    {
        if (!std::exchange(m_stale, false) && !update.change_count && !update.removed_count)
        {
            return;
        }
        m_controls.clear();
        m_lists.clear();
        for (uint32_t i = 0; i < update.item_count; ++i)
        {
            auto const& item = update.items[i];
            if (item.kind == LOOM_ITEM_CONTROL)
            {
                m_controls.push_back(i);
            }
            else if (item.kind == LOOM_ITEM_SCROLL && m_lanes.contains(item.id))
            {
                m_lists.push_back(i);
            }
        }
        if (m_controls.empty() && m_natives.empty() && m_lanes.empty())
        {
            return;
        }
        ++m_stamp;
        for (auto index : m_controls)
        {
            auto const& item = update.items[index];
            auto found = m_natives.find(item.id);
            if (found != m_natives.end() && found->second->kind == Kind{ item.as.control->kind, item.as.control->tint })
            {
                found->second->stamp = m_stamp;
            }
        }
        for (auto it = m_natives.begin(); it != m_natives.end();)
        {
            if (it->second->stamp == m_stamp)
            {
                ++it;
                continue;
            }
            it->second->id = 0;
            it->second->plays.clear();
            m_spare.push_back(std::move(it->second));
            it = m_natives.erase(it);
        }
        for (auto index : m_controls)
        {
            auto const& item = update.items[index];
            auto spot = Find(update, index);
            auto& native = m_natives[item.id];
            bool fresh = !native;
            Canvas parent{ nullptr };
            if (fresh)
            {
                auto links = m_links;
                parent = Over(update, spot.list);
                m_links = std::move(links);
                native = Take({ item.as.control->kind, item.as.control->tint }, parent);
                native->id = item.id;
                native->stamp = m_stamp;
            }
            Sync(*native, item, spot, fresh);
            parent = parent ? parent : Over(update, spot.list);
            if (parent != native->parent)
            {
                Remove(native->parent, native->element);
                parent.Children().Append(native->element);
                native->parent = parent;
            }
        }
        for (auto index : m_lists)
        {
            Over(update, index);
        }
        if (m_spare.size() > Spares)
        {
            auto extra = m_spare.begin() + ptrdiff_t(m_spare.size() - Spares);
            std::for_each(m_spare.begin(), extra, [](auto const& native) { Remove(native->parent, native->element); });
            m_spare.erase(m_spare.begin(), extra);
        }
        for (auto& native : m_spare)
        {
            if (!std::exchange(native->hidden, true))
            {
                native->element.Visibility(Visibility::Collapsed);
            }
        }
        for (auto it = m_lanes.begin(); it != m_lanes.end();)
        {
            auto& lane = *it->second;
            if (lane.stamp == m_stamp)
            {
                ++it;
                continue;
            }
            for (auto& native : m_spare)
            {
                if (native->parent == lane.content)
                {
                    Remove(lane.content, native->element);
                    native->parent = nullptr;
                }
            }
            Remove(lane.parent, lane.view);
            it = m_lanes.erase(it);
        }
    }

    void Natives::Sync(Native& native, LoomItem const& item, Spot const& spot, bool fresh)
    {
        auto const& control = *item.as.control;
        auto const& element = native.element;
        auto const& frame = spot.frame;
        if (fresh || frame.x != native.frame.x)
        {
            Canvas::SetLeft(element, frame.x);
        }
        if (fresh || frame.y != native.frame.y)
        {
            Canvas::SetTop(element, frame.y);
        }
        if (fresh || frame.width != native.frame.width)
        {
            element.Width(frame.width);
        }
        if (fresh || frame.height != native.frame.height)
        {
            element.Height(frame.height);
        }
        native.frame = frame;
        if (std::exchange(native.hidden, false))
        {
            element.Visibility(Visibility::Visible);
        }

        bool cut = spot.clipped && !Same(Shared(spot.clip, frame), frame);
        LoomRect clip = cut ? LoomRect{ spot.clip.x - frame.x, spot.clip.y - frame.y, spot.clip.width, spot.clip.height } : LoomRect{};
        if (cut != native.clipped || !Same(clip, native.clip))
        {
            winrt::UIMedia::RectangleGeometry geometry{ nullptr };
            if (cut)
            {
                geometry = winrt::UIMedia::RectangleGeometry();
                geometry.Rect(RectOf(clip));
            }
            element.Clip(geometry);
            native.clipped = cut;
            native.clip = clip;
        }

        bool enabled = !(item.flags & LOOM_IS_DISABLED);
        if (enabled != native.enabled)
        {
            native.enabled = enabled;
            if (auto real = element.try_as<Control>())
            {
                real.IsEnabled(enabled);
            }
            for (auto const& button : native.buttons)
            {
                button.IsEnabled(enabled);
            }
        }
        bool leaves = item.flags & LOOM_IS_LEAVING;
        if (leaves != native.leaves)
        {
            native.leaves = leaves;
            element.IsHitTestVisible(!leaves && control.kind != LOOM_CONTROL_PROGRESS && control.kind != LOOM_CONTROL_SPINNER);
        }

        bool ranged = control.kind == LOOM_CONTROL_SLIDER || control.kind == LOOM_CONTROL_PROGRESS;
        if (ranged && (control.min != native.min || control.max != native.max || control.step != native.step))
        {
            native.min = control.min;
            native.max = control.max;
            native.step = control.step;
            ++m_quiet;
            auto range = element.as<winrt::UIPrimitives::RangeBase>();
            range.Minimum(std::min(control.min, range.Maximum()));
            range.Maximum(std::max(control.min, control.max));
            range.Minimum(control.min);
            if (auto slider = element.try_as<Slider>())
            {
                slider.StepFrequency(control.step > 0 ? control.step : std::max(1e-6, (control.max - control.min) / 1000));
            }
            native.value = range.Value();
            --m_quiet;
        }
        if (control.kind == LOOM_CONTROL_SEGMENTS)
        {
            Titles(native, control);
        }

        native.own = control.value;
        native.plays.clear();
        bool plays = false;
        for (size_t i = 0; i < item.animation_count; ++i)
        {
            auto const& animation = item.animations[i];
            if (animation.property != LOOM_PROPERTY_VALUE || !animation.key_count || control.value == native.value)
            {
                continue;
            }
            plays = true;
            if (control.kind != LOOM_CONTROL_SWITCH)
            {
                native.plays.push_back({ animation.start, animation.duration, animation.times, animation.reverses,
                    { animation.keys, animation.keys + animation.key_count } });
            }
        }
        if (control.value != native.value && native.plays.empty())
        {
            Show(native, control.value, plays && !fresh);
        }
        Trail(element, native.follow, frame.x, frame.y);
    }

    bool Natives::Play(double now)
    {
        bool runs = false;
        for (auto& [id, native] : m_natives)
        {
            if (native->plays.empty())
            {
                continue;
            }
            double value = native->own;
            bool running = false;
            for (auto const& play : native->plays)
            {
                if (!play.Ended(now))
                {
                    value = play.At(now);
                    running = true;
                }
            }
            if (value != native->value)
            {
                Show(*native, value, false);
            }
            if (!running)
            {
                native->plays.clear();
            }
            runs |= running;
        }
        return runs;
    }

    void Natives::Settle()
    {
        for (auto& [id, lane] : m_lanes)
        {
            auto const* scroller = m_renderer.ScrollerOf(id);
            bool rushes = scroller && scroller->Rushes();
            if (std::exchange(lane->rushes, rushes) != rushes)
            {
                lane->content.IsHitTestVisible(!rushes);
            }
        }
    }

    bool Natives::Measure(LoomMeasure const& what, LoomPoint& size)
    {
        if (what.kind != LOOM_ITEM_CONTROL || !what.as.control || what.as.control->kind == LOOM_CONTROL_SPINNER)
        {
            return false;
        }
        auto const& control = *what.as.control;
        auto sized = [&](FrameworkElement const& element) {
            constexpr float Any = std::numeric_limits<float>::infinity();
            m_samples.Children().Append(element);
            element.Measure({ Any, Any });
            auto wanted = element.DesiredSize();
            m_samples.Children().RemoveAtEnd();
            return wanted;
        };
        winrt::Windows::Foundation::Size wanted{};
        if (control.kind == LOOM_CONTROL_SEGMENTS)
        {
            std::string key;
            for (size_t i = 0; i < control.title_count; ++i)
            {
                key.append(TextOf(control.titles[i])).push_back('\0');
            }
            auto found = m_titles.find(key);
            if (found != m_titles.end())
            {
                wanted = found->second;
            }
            else
            {
                Native sample;
                sample.kind.control = control.kind;
                sample.element = Build(sample.kind);
                Titles(sample, control);
                wanted = sized(sample.element);
                float widest = 0;
                for (auto const& button : sample.buttons)
                {
                    widest = std::max(widest, button.DesiredSize().Width);
                }
                wanted.Width = widest * float(sample.buttons.size());
                if (wanted.Height > 0)
                {
                    m_titles.emplace(std::move(key), wanted);
                }
            }
        }
        else
        {
            auto found = m_sizes.find(control.kind);
            if (found != m_sizes.end())
            {
                wanted = found->second;
            }
            else
            {
                wanted = sized(Build({ control.kind, 0 }));
                if (wanted.Height > 0)
                {
                    m_sizes.emplace(control.kind, wanted);
                }
            }
        }
        bool stretches = control.kind == LOOM_CONTROL_SLIDER || control.kind == LOOM_CONTROL_PROGRESS;
        size = { stretches ? (std::isfinite(what.max_width) ? what.max_width : Wide) : double(wanted.Width), double(wanted.Height) };
        return size.y > 0;
    }
}
