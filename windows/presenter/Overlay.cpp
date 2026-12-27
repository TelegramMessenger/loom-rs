#include "Overlay.h"

#include "Items.h"
#include "Scroll.h"

#include <algorithm>
#include <string>
#include <utility>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIControls;
    using namespace winrt::Windows::Foundation::Numerics;

    using winrt::UIHosting::ElementCompositionPreview;

    namespace
    {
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

        void Rest(UIElement const& element, Follow& follow)
        {
            if (!follow.transform)
            {
                return;
            }
            element.StopAnimation(follow.transform);
            element.StopAnimation(follow.opacity);
            auto not_the_default = make_float4x4_translation(1, 0, 0);
            element.TransformMatrix(not_the_default);
            element.TransformMatrix(float4x4::identity());
            element.Opacity(1);
            follow.transform = nullptr;
            follow.opacity = nullptr;
        }

        void Detach(Canvas const& parent, UIElement const& element)
        {
            uint32_t index = 0;
            if (parent && parent.Children().IndexOf(element, index))
            {
                parent.Children().RemoveAt(index);
            }
        }
    }

    Overlay::Overlay(Canvas const& root, Renderer& renderer) :
        m_root(root), m_renderer(renderer), m_compositor(ElementCompositionPreview::GetElementVisual(root).Compositor())
    {
    }

    Overlay::~Overlay()
    {
        m_lanes.clear();
        m_root.Children().Clear();
    }

    void Overlay::Begin()
    {
        ++m_stamp;
    }

    Overlay::Spot Overlay::Find(PortUpdate const& update, uint32_t index, std::vector<Follow::Link>& links)
    {
        Spot spot;
        m_chain.clear();
        Items const items(update);
        for (uint32_t at = index; at != LOOM_NO_INDEX; at = items.Parent(at))
        {
            if (at != index && items[at].kind == LOOM_ITEM_SCROLL)
            {
                spot.list = at;
                break;
            }
            m_chain.push_back(at);
        }
        double x = 0;
        double y = 0;
        for (auto at = m_chain.rbegin(); at != m_chain.rend(); ++at)
        {
            auto const& item = items[*at];
            x += item.frame.x;
            y += item.frame.y;
            LoomRect frame{ x, y, item.frame.width, item.frame.height };
            if (auto passage = m_renderer.PassageOf(item.id); passage.visual)
            {
                float3 origin{ float(x - passage.pad), float(y - passage.pad), 0 };
                bool hangs = *at == index && passage.hangs;
                links.push_back({ passage.visual, passage.pin, origin, passage.base, hangs ? float(*passage.hangs + 2 * passage.pad) : 0 });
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
        std::reverse(links.begin(), links.end());
        return spot;
    }

    void Overlay::Trail(UIElement const& element, Follow& follow, std::vector<Follow::Link> links, double x, double y, double mirrored)
    {
        if (links == follow.links && (links.empty() || (follow.x == x && follow.y == y && follow.mirrored == mirrored)))
        {
            return;
        }
        follow.links = std::move(links);
        follow.x = x;
        follow.y = y;
        follow.mirrored = mirrored;
        if (follow.links.empty())
        {
            Rest(element, follow);
            return;
        }
        std::wstring transform = mirrored ? L"mirror*Matrix4x4.CreateTranslation(at)" : L"Matrix4x4.CreateTranslation(at)";
        std::wstring opacity;
        for (size_t i = 0; i < follow.links.size(); ++i)
        {
            auto n = std::to_wstring(i);
            transform += L"*Matrix4x4.CreateTranslation(" +
                (follow.links[i].hangs_from ? L"Vector3(v" + n + L".Size.X-w" + n + L",0,0)" : std::wstring()) + L"-o" + n + L")*v" + n +
                L".TransformMatrix*Matrix4x4.CreateTranslation(o" + n + L"+v" + n + L".Offset-b" + n +
                (follow.links[i].pin ? L"+p" + n + L".Offset)" : L")");
            opacity += (i ? L"*v" : L"v") + n + L".Opacity";
        }
        transform += mirrored ? L"*Matrix4x4.CreateTranslation(-at)*mirror" : L"*Matrix4x4.CreateTranslation(-at)";
        auto turns = m_compositor.CreateExpressionAnimation(transform);
        auto fades = m_compositor.CreateExpressionAnimation(opacity);
        turns.SetVector3Parameter(L"at", { float(x), float(y), 0 });
        if (mirrored)
        {
            turns.SetMatrix4x4Parameter(L"mirror", make_float4x4_scale(-1, 1, 1) * make_float4x4_translation(float(mirrored), 0, 0));
        }
        for (size_t i = 0; i < follow.links.size(); ++i)
        {
            auto const& link = follow.links[i];
            auto n = std::to_wstring(i);
            turns.SetReferenceParameter(L"v" + n, link.visual);
            turns.SetVector3Parameter(L"o" + n, link.origin);
            turns.SetVector3Parameter(L"b" + n, link.base);
            if (link.hangs_from)
            {
                turns.SetScalarParameter(L"w" + n, link.hangs_from);
            }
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

    Canvas Overlay::Over(PortUpdate const& update, uint32_t list)
    {
        if (list == LOOM_NO_INDEX)
        {
            return m_root;
        }
        auto id = Items(update)[list].id;
        auto& kept = m_lanes[id];
        bool made = !kept;
        if (made)
        {
            kept = std::make_unique<Lane>();
            kept->id = id;
            winrt::UIMedia::SolidColorBrush clear(winrt::Windows::UI::Color{});
            kept->moved = Canvas();
            kept->view = Canvas();
            kept->view.Background(clear);
            kept->view.Clip(winrt::UIMedia::RectangleGeometry());
            kept->area = Canvas();
            kept->area.Background(clear);
            kept->content = Canvas();
            kept->moved.Children().Append(kept->view);
            kept->view.Children().Append(kept->area);
            kept->area.Children().Append(kept->content);
            ElementCompositionPreview::SetIsTranslationEnabled(kept->content, true);
        }
        auto& lane = *kept;
        if (std::exchange(lane.stamp, m_stamp) == m_stamp)
        {
            return lane.content;
        }
        std::vector<Follow::Link> links;
        auto spot = Find(update, list, links);
        auto const& frame = spot.frame;
        if (made || !Same(frame, lane.frame))
        {
            lane.frame = frame;
            Canvas::SetLeft(lane.moved, frame.x);
            Canvas::SetTop(lane.moved, frame.y);
            for (auto const& canvas : { lane.view, lane.area })
            {
                canvas.Width(frame.width);
                canvas.Height(frame.height);
            }
            lane.view.Clip().Rect({ 0, 0, float(frame.width), float(frame.height) });
        }
        Trail(lane.moved, lane.follow, std::move(links), frame.x, frame.y);
        auto parent = Over(update, spot.list);
        if (parent != lane.parent)
        {
            Detach(lane.parent, lane.moved);
            parent.Children().Append(lane.moved);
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

    void Overlay::Place(Guest& guest, PortUpdate const& update, uint32_t index, LoomRect const* inside)
    {
        std::vector<Follow::Link> links;
        auto spot = Find(update, index, links);
        auto const& item = Items(update)[index];
        auto const& element = guest.element;
        auto const& content = guest.content;
        auto frame = spot.frame;
        if (inside)
        {
            frame = { frame.x + inside->x, frame.y + inside->y, inside->width, inside->height };
        }
        bool fresh = !guest.placed;
        if (fresh && content)
        {
            Canvas::SetLeft(content, 0);
            Canvas::SetTop(content, 0);
            element.as<Canvas>().Children().Append(content);
        }
        if (fresh || !Same(frame, guest.frame))
        {
            Canvas::SetLeft(element, frame.x);
            Canvas::SetTop(element, frame.y);
            element.Width(frame.width);
            element.Height(frame.height);
            if (content)
            {
                content.Width(frame.width);
                content.Height(frame.height);
            }
            guest.frame = frame;
            guest.placed = true;
        }
        bool right_to_left = item.flags & LOOM_IS_RIGHT_TO_LEFT;
        if (fresh || right_to_left != guest.right_to_left)
        {
            auto direction = right_to_left ? FlowDirection::RightToLeft : FlowDirection::LeftToRight;
            element.FlowDirection(direction);
            if (content)
            {
                content.FlowDirection(direction);
            }
            guest.right_to_left = right_to_left;
        }
        bool cut = spot.clipped && !Same(Shared(spot.clip, frame), frame);
        LoomRect clip = cut ? LoomRect{ spot.clip.x - frame.x, spot.clip.y - frame.y, spot.clip.width, spot.clip.height } : LoomRect{};
        if (right_to_left && cut)
        {
            clip.x = frame.width - clip.x - clip.width;
        }
        if (cut != guest.clipped || !Same(clip, guest.clip))
        {
            winrt::UIMedia::RectangleGeometry geometry{ nullptr };
            if (cut)
            {
                geometry = winrt::UIMedia::RectangleGeometry();
                geometry.Rect({ float(clip.x), float(clip.y), float(clip.width), float(clip.height) });
            }
            element.Clip(geometry);
            guest.clipped = cut;
            guest.clip = clip;
        }
        bool leaves = item.flags & LOOM_IS_LEAVING;
        if (leaves != guest.leaves)
        {
            guest.leaves = leaves;
            element.IsHitTestVisible(!leaves);
        }
        Trail(element, guest.follow, std::move(links), frame.x, frame.y, right_to_left ? frame.width : 0);
        auto parent = Over(update, spot.list);
        if (parent != guest.parent)
        {
            Detach(guest.parent, element);
            parent.Children().Append(element);
            guest.parent = parent;
        }
    }

    void Overlay::Remove(Guest& guest)
    {
        Detach(guest.parent, guest.element);
        guest.parent = nullptr;
        if (guest.content)
        {
            guest.element.as<Canvas>().Children().Clear();
        }
    }

    void Overlay::End()
    {
        for (auto it = m_lanes.begin(); it != m_lanes.end();)
        {
            auto& lane = *it->second;
            if (lane.stamp == m_stamp)
            {
                ++it;
                continue;
            }
            if (auto* scroller = m_renderer.ScrollerOf(lane.id))
            {
                scroller->Through(nullptr, nullptr);
            }
            Detach(lane.parent, lane.moved);
            it = m_lanes.erase(it);
        }
    }

    void Overlay::Settle()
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
}
