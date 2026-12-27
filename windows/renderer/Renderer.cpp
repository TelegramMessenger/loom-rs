#include "Renderer.h"

#include "Effect.h"

#include <d2d1effects.h>
#include <d3d11_4.h>
#include <d3d11on12.h>
#include <d3d12.h>
#include <windows.graphics.effects.interop.h>
#include <windows.graphics.interop.h>
#include <winrt/Windows.Graphics.Effects.h>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::Numerics::float2;
    using winrt::Windows::Foundation::Numerics::float3;
    using winrt::Windows::Foundation::Numerics::float4x4;

    namespace
    {
        constexpr size_t New = std::numeric_limits<size_t>::max();
        constexpr uint32_t Flipped = 0x80000000u;
        constexpr uint32_t Restacked = 0x40000000u;
        constexpr uint32_t BoxBits = (1u << LOOM_PROPERTY_BACKGROUND) | (1u << LOOM_PROPERTY_BORDER_COLOR) |
            (1u << LOOM_PROPERTY_BORDER_WIDTH) | (1u << LOOM_PROPERTY_CORNERS);
        constexpr uint32_t LookBits = BoxBits | (1u << LOOM_PROPERTY_FOREGROUND) | (1u << LOOM_PROPERTY_SHADOW) | (1u << LOOM_PROPERTY_STROKE);
        constexpr uint32_t SizeBit = 1u << LOOM_PROPERTY_FRAME;
        constexpr double RowInset = 1;
        constexpr double RowSlack = 0.5;

        winrt::Windows::UI::Color ToColor(LoomColor color)
        {
            return { uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) };
        }

        void* Identity(winrt::Windows::Foundation::IInspectable const& object)
        {
            return winrt::get_abi(object.as<winrt::Windows::Foundation::IUnknown>());
        }

        template <typename Value>
        void Put(std::string& key, Value const& value)
        {
            key.append(reinterpret_cast<char const*>(&value), sizeof value);
        }

        void PutBox(std::string& key, Box const& box)
        {
            Put(key, box.width);
            Put(key, box.height);
            Put(key, box.corners);
            Put(key, box.border);
            Put(key, box.background);
            Put(key, box.line);
            Put(key, box.inside);
            Put(key, box.dash);
            Put(key, box.gap);
            Put(key, box.dash_start);
        }

        void PutGradient(std::string& key, Gradient const& gradient)
        {
            Put(key, gradient.kind);
            Put(key, gradient.start);
            Put(key, gradient.end);
            for (auto const& stop : gradient.stops)
            {
                Put(key, stop.at);
                Put(key, stop.color);
            }
        }

        std::string Describe(Box const& box)
        {
            char text[256];
            std::snprintf(text, sizeof text, "%g,%g corners %g,%g,%g,%g border %g,%g,%g,%g %08x %08x", box.width, box.height,
                box.corners[0], box.corners[1], box.corners[2], box.corners[3], box.border[0], box.border[1], box.border[2],
                box.border[3], box.background, box.line);
            std::string described = box.Inside() ? std::string(text) + " inside" : text;
            if (box.Dashed())
            {
                std::snprintf(text, sizeof text, " dashed %g,%g from %g", box.dash, box.gap, box.dash_start);
                described += text;
            }
            return described;
        }

        std::string Describe(Gradient const& gradient, double width, double height)
        {
            char text[160];
            std::snprintf(text, sizeof text, "%u %g,%g from %g,%g to %g,%g", gradient.kind, width, height, gradient.start.x,
                gradient.start.y, gradient.end.x, gradient.end.y);
            std::string out = text;
            for (auto const& stop : gradient.stops)
            {
                std::snprintf(text, sizeof text, " %g:%08x", stop.at, stop.color);
                out += text;
            }
            return out;
        }

        double Clamp(Box const& box, int corner)
        {
            return std::clamp(box.corners[corner], 0.0, std::max(0.0, std::min(box.width, box.height) / 2));
        }

        float2 SizeOf(Box const& box)
        {
            return { float(box.width), float(box.height) };
        }

        float4x4 ToMatrix(Matrix const& m)
        {
            return { float(m[0]), float(m[1]), float(m[2]), float(m[3]), float(m[4]), float(m[5]), float(m[6]), float(m[7]), float(m[8]),
                float(m[9]), float(m[10]), float(m[11]), float(m[12]), float(m[13]), float(m[14]), float(m[15]) };
        }

        struct GeometrySource : winrt::implements<GeometrySource, winrt::Windows::Graphics::IGeometrySource2D,
                                    ABI::Windows::Graphics::IGeometrySource2DInterop>
        {
            explicit GeometrySource(winrt::com_ptr<ID2D1PathGeometry> geometry) : m_geometry(std::move(geometry))
            {
            }

            HRESULT __stdcall GetGeometry(ID2D1Geometry** value) noexcept override
            {
                m_geometry.as<ID2D1Geometry>().copy_to(value);
                return S_OK;
            }

            HRESULT __stdcall TryGetGeometryUsingFactory(ID2D1Factory*, ID2D1Geometry** value) noexcept override
            {
                *value = nullptr;
                return E_NOTIMPL;
            }

            winrt::com_ptr<ID2D1PathGeometry> m_geometry;
        };
    }

    bool Renderer::Plan::operator==(Plan const& other) const
    {
        return base == other.base && color == other.color && SameLook(box, other.box) && fill == other.fill &&
            masked == other.masked && shadow == other.shadow && hollow == other.hollow && in_hand == other.in_hand && blur == other.blur && moving == other.moving && worn == other.worn &&
            Material() == other.Material() &&
            (fill == 0 || Fill() == other.Fill()) && (!box.shaded || Edge() == other.Edge()) && (!shadow || Cast() == other.Cast()) && holds == other.holds &&
            (holds != Holds::Image || Image() == other.Image()) && (holds != Holds::Path || Path() == other.Path()) &&
            (holds != Holds::Text || (Text() == other.Text() && ScaleOf(Transform()).x == ScaleOf(other.Transform()).x &&
                                            ScaleOf(Transform()).y == ScaleOf(other.Transform()).y));
    }

    Renderer::Renderer(Compositor const& compositor, ContainerVisual const& root, double scale, std::shared_ptr<Graphics> graphics,
        MaterialTable materials, Images images) :
        m_compositor(compositor),
        m_root(root), m_scale(scale), m_graphics(std::move(graphics)), m_factory(m_graphics->factory.get()),
        m_materials(std::move(materials)), m_images(std::move(images)), m_clock(compositor)
    {
        m_linear = m_compositor.CreateLinearEasingFunction();
        m_step = m_compositor.CreateStepEasingFunction();
        try
        {
            m_compositor.CreateAnimationController();
            m_controls = true;
        }
        catch (winrt::hresult_error const&)
        {
        }
        m_replaced = m_graphics->composition.RenderingDeviceReplaced([this](auto&&, auto&&) {
            m_lost = false;
            Repaint();
            if (m_repainted)
            {
                m_repainted();
            }
        });
    }

    Renderer::~Renderer()
    {
        try
        {
            m_graphics->composition.RenderingDeviceReplaced(m_replaced);
            Clear();
        }
        catch (...)
        {
        }
    }

    size_t Renderer::NodeCount() const
    {
        return m_nodes.size();
    }

    size_t Renderer::VisualCount() const
    {
        size_t bars = 0;
        for (auto id : m_scrolls)
        {
            bars += m_nodes.at(id).scroller->Shown() ? Bar::Visuals : 0;
        }
        return m_visuals + bars;
    }

    size_t Renderer::BrushCount() const
    {
        return m_colors.size() + m_shared.size();
    }

    size_t Renderer::MaterialCount() const
    {
        return std::count_if(m_shared.begin(), m_shared.end(), [](auto const& shared) { return shared.second.material != nullptr; });
    }

    size_t Renderer::RepaintCount() const
    {
        return m_repaints;
    }

    void Renderer::Rescale(double scale)
    {
        if (scale == m_scale)
        {
            return;
        }
        m_scale = scale;
        if (m_control_kit)
        {
            m_control_kit->Rescale(scale);
        }
        m_blurs.clear();
        Repaint();
        for (auto id : m_scrolls)
        {
            auto& node = m_nodes.at(id);
            node.scroll.scale = scale;
            node.scroller->Set(node.scroll, node.frame.width, node.frame.height);
        }
        Encircle();
    }

    void Renderer::Repaint()
    {
        ++m_repaints;
        if (m_control_kit)
        {
            m_control_kit->ForgetTitles();
        }
        std::vector<Node*> painted;
        for (auto& [id, node] : m_nodes)
        {
            if (!node.painted)
            {
                continue;
            }
            painted.push_back(&node);
            Loosen(node);
            Unpaint(node);
        }
        for (auto* node : painted)
        {
            bool moves = node->moving && node->tracks;
            if (moves)
            {
                Write(*node);
            }
            Paint(*node);
            if (node->control)
            {
                node->control->Redraw();
            }
            if (moves)
            {
                Bind(*node);
            }
        }
    }

    size_t Renderer::SurfaceCount() const
    {
        return m_surfaces;
    }

    size_t Renderer::PathAnimationCount() const
    {
        return m_path_animations;
    }

    size_t Renderer::CreatedCount() const
    {
        return m_created;
    }

    void Renderer::Clear()
    {
        auto top = m_nodes.find(m_top);
        if (top != m_nodes.end() && top->second.visual)
        {
            m_root.Children().Remove(top->second.visual);
        }
        if (m_ring)
        {
            HideRing();
        }
        m_focused = 0;
        m_top = 0;
        m_nodes.clear();
        m_dusty.clear();
        m_colors.clear();
        m_shared.clear();
        m_names.clear();
        m_controllers.clear();
        m_scrolls.clear();
        m_stuck.clear();
        m_lifted.clear();
        m_followers.clear();
        m_visuals = m_ring ? 1 : 0;
        m_surfaces = 0;
    }

    Scroller* Renderer::ScrollerOf(LoomId id) const
    {
        auto found = m_nodes.find(id);
        return found == m_nodes.end() ? nullptr : found->second.scroller.get();
    }

    Passage Renderer::PassageOf(LoomId id) const
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end() || !found->second.visual)
        {
            return {};
        }
        auto const& node = found->second;
        auto const& offset = node.look.offset;
        if (!node.tracks && !node.turned && !node.pin && node.opacity == 1 && offset.x == 0 && offset.y == 0)
        {
            return {};
        }
        return { node.visual, node.pin, { float(node.written.x - offset.x), float(node.written.y - offset.y), 0 }, PadOf(node),
            node.moving ? node.moving->hangs : std::nullopt };
    }

    ControlPicture* Renderer::ControlOf(LoomId id) const
    {
        auto found = m_nodes.find(id);
        return found == m_nodes.end() ? nullptr : found->second.control.get();
    }

    bool Renderer::RightToLeft(LoomId id) const
    {
        auto found = m_nodes.find(id);
        return found != m_nodes.end() && found->second.flags & LOOM_IS_RIGHT_TO_LEFT;
    }

    void Renderer::Expect(LoomId id)
    {
        if (!Expects(id))
        {
            m_expected.push_back(id);
        }
    }

    void Renderer::Expect(LoomId id, double part)
    {
        if (auto* control = ControlOf(id))
        {
            control->Expect(part);
            Expect(id);
        }
    }

    void Renderer::Drop(LoomId id, double told)
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end() || !found->second.control || !found->second.control->Dragged())
        {
            return;
        }
        auto& control = *found->second.control;
        if (Expects(id))
        {
            control.Land();
            control.Expect(control.PartOf(told));
        }
        else
        {
            control.Landed(ValueAnimation(found->second));
            control.Expect(control.Part());
        }
    }

    bool Renderer::Expects(LoomId id) const
    {
        return std::find(m_expected.begin(), m_expected.end(), id) != m_expected.end();
    }

    void Renderer::ListsOver(LoomId id, std::vector<LoomId>& lists) const
    {
        for (auto found = m_nodes.find(id); found != m_nodes.end(); found = m_nodes.find(found->second.parent))
        {
            if (found->second.scroller)
            {
                lists.push_back(found->first);
            }
        }
    }

    bool Renderer::NextScrolled(LoomId& id, double& at, double& rest)
    {
        for (auto next : m_scrolls)
        {
            if (m_nodes.at(next).scroller->Heard(at, rest))
            {
                id = next;
                return true;
            }
        }
        return false;
    }

    void Renderer::Listen(std::function<void()> scrolled)
    {
        m_scrolled = std::move(scrolled);
    }

    void Renderer::Recovers(std::function<void()> repainted)
    {
        m_repainted = std::move(repainted);
    }

    void Renderer::Bars(std::optional<BarLook> const& look)
    {
        auto old = std::move(m_bars);
        if (look)
        {
            m_bars = old ? std::move(old) : std::make_unique<BarKit>(m_compositor, m_factory, [this](auto const& path) { return PathOf(path); });
            m_bars->Set(*look);
        }
        for (auto id : m_scrolls)
        {
            m_nodes.at(id).scroller->Bars(m_bars.get());
        }
    }

    void Renderer::Controls(ControlLook const& look)
    {
        if (!m_control_kit)
        {
            m_control_kit = std::make_unique<ControlKit>(
                m_compositor, m_factory, [this](auto const& path) { return PathOf(path); },
                [this](std::string const& title, bool right_to_left) { return TitleOf(title, right_to_left); });
            m_control_kit->Rescale(m_scale);
        }
        m_control_kit->Set(look);
        for (auto& [id, node] : m_nodes)
        {
            if (!node.control || !node.needs)
            {
                continue;
            }
            bool moves = node.moving && node.tracks;
            if (moves)
            {
                Loosen(node);
                Write(node);
                Paint(node);
            }
            node.control->Redraw();
            if (moves)
            {
                Bind(node);
            }
        }
    }

    void Renderer::Focused(std::optional<RingLook> const& look)
    {
        if (look)
        {
            if (!m_ring)
            {
                m_ring = std::make_unique<Ring>(m_compositor, m_factory, [this](auto const& path) { return PathOf(path); });
                ++m_visuals;
                ++m_created;
            }
            m_ring->Color(*look);
        }
        else if (m_ring)
        {
            HideRing();
            m_ring.reset();
            --m_visuals;
        }
        Encircle();
    }

    void Renderer::HideRing()
    {
        if (auto parent = m_ring->Root().Parent())
        {
            parent.Children().Remove(m_ring->Root());
            m_ring->Follow(nullptr);
        }
    }

    void Renderer::Encircle()
    {
        if (!m_ring)
        {
            return;
        }
        auto found = m_nodes.find(m_focused);
        if (found == m_nodes.end())
        {
            HideRing();
            return;
        }
        auto const& node = found->second;
        Node const* anchor = node.needs ? &node : nullptr;
        Node const* list = nullptr;
        Node const* top = &node;
        LoomPoint at{};
        LoomPoint place{};
        for (auto parent = m_nodes.find(node.parent); parent != m_nodes.end(); parent = m_nodes.find(top->parent))
        {
            place.x += top->frame.x;
            place.y += top->frame.y;
            if (!anchor)
            {
                at.x += top->frame.x;
                at.y += top->frame.y;
                anchor = parent->second.needs ? &parent->second : nullptr;
            }
            top = &parent->second;
            if (top->scroller)
            {
                list = top;
                break;
            }
        }
        auto parent = list ? list->scroller->Content() : m_root;
        if (!anchor)
        {
            HideRing();
            return;
        }
        auto const& root = m_ring->Root();
        if (root.Parent() != parent || (!list && m_ring_top != m_top))
        {
            if (auto old = root.Parent())
            {
                old.Children().Remove(root);
            }
            parent.Children().InsertAtTop(root);
            m_ring_top = m_top;
        }
        m_ring->Follow(anchor == list ? nullptr : anchor == &node ? node.sprite : Holder(*anchor));

        LoomRect room{ -place.x, -place.y, top->frame.width, top->frame.height };
        bool across = list && (list->scroll.flags & LOOM_SCROLL_ACROSS);
        if (list)
        {
            (across ? room.x : room.y) += list->scroll.min;
            (across ? room.width : room.height) += list->scroll.max - list->scroll.min;
        }
        bool row = !across && room.x >= -RowSlack && room.x + room.width <= node.frame.width + RowSlack;
        Encircled(node, room, at, row);
    }

    void Renderer::Encircled(Node const& node, LoomRect const& room, LoomPoint at, bool row)
    {
        m_lines.clear();
        bool words = m_focused_part != LOOM_NO_INDEX && m_texts && node.look.holds == Holds::Text;
        if (words)
        {
            m_texts->Words(node.look.Text().View(m_runs), { node.frame.width, node.frame.height }, m_focused_part, m_lines);
        }
        bool links = !m_lines.empty();
        if (!links)
        {
            m_lines.push_back({ 0, 0, node.frame.width, node.frame.height });
        }
        double grows = row && !links ? -RowInset : Ring::Around(m_scale);
        m_boxes.clear();
        for (auto const& line : m_lines)
        {
            double left = std::min(line.x, std::max(line.x - grows, room.x));
            double top = std::min(line.y, std::max(line.y - grows, room.y));
            double right = std::max(line.x + line.width, std::min(line.x + line.width + grows, room.x + room.width));
            double bottom = std::max(line.y + line.height, std::min(line.y + line.height + grows, room.y + room.height));
            if (grows < 0)
            {
                left = line.x - grows;
                top = line.y - grows;
                right = line.x + line.width + grows;
                bottom = line.y + line.height + grows;
            }
            RingBox box{ left + at.x, top + at.y, right - left, bottom - top };
            for (int i = 0; i < 4 && !links; ++i)
            {
                double corner = Clamp(node.look.box, i);
                box.corners[i] = corner > 0 ? std::max(0.0, corner + grows) : 0;
            }
            m_boxes.push_back(box);
        }
        bool sized = !links && node.needs && node.moving && (node.moving->looks & SizeBit);
        m_ring->Set(m_boxes, m_scale, sized);
    }

    void Renderer::Paths(PathWay way)
    {
        m_paths = way;
    }

    void Renderer::Apply(LoomUpdate const& update)
    {
        auto const* items = update.items;
        m_changed.clear();
        m_what.clear();
        m_dirty.clear();
        m_moved.clear();
        bool follows = false;
        for (size_t k = 0; k < update.change_count; ++k)
        {
            auto const& change = update.changes[k];
            auto const& item = items[change.index];
            Node* node;
            if (change.what & LOOM_CHANGE_ADDED)
            {
                node = &m_nodes[item.id];
                node->id = item.id;
                node->parent = item.parent == LOOM_NO_INDEX ? 0 : items[item.parent].id;
            }
            else
            {
                auto found = m_nodes.find(item.id);
                if (found == m_nodes.end())
                {
                    continue;
                }
                node = &found->second;
            }
            node->frame = item.frame;
            node->look = LookOf(item);
            node->wants = NeedsVisual(item, node->look);
            if (item.sticky)
            {
                if (!node->sticky)
                {
                    m_stuck.push_back(item.id);
                }
                node->sticky = *item.sticky;
            }
            else if (node->sticky)
            {
                std::erase(m_stuck, item.id);
                node->sticky.reset();
            }
            if (item.lift)
            {
                if (!std::exchange(node->lifts, true))
                {
                    m_lifted.push_back({ item.id });
                }
                std::ranges::find(m_lifted, item.id, &Lifted::id)->lift = *item.lift;
            }
            else if (std::exchange(node->lifts, false))
            {
                std::erase_if(m_lifted, [&](Lifted const& lifted) { return lifted.id == item.id; });
            }
            if (item.kind == LOOM_ITEM_SCROLL)
            {
                auto const& scroll = *item.as.scroll;
                node->scroll = { scroll.flags, scroll.min, scroll.max, 0, m_scale, scroll.bar_start, scroll.bar_end,
                    (item.flags & LOOM_IS_RIGHT_TO_LEFT) != 0 };
                if (!node->scroller)
                {
                    node->scroller = std::make_unique<Scroller>(m_compositor, &m_scrolled);
                    node->scroller->Bars(m_bars.get());
                    m_scrolls.push_back(item.id);
                    m_visuals += 2;
                    m_created += 2;
                }
            }
            if (item.kind == LOOM_ITEM_CONTROL && m_control_kit)
            {
                if (!node->control)
                {
                    node->control = std::make_unique<ControlPicture>(*m_control_kit);
                }
                node->control->Take(item);
                if (node->control->Follows() && std::find(m_followers.begin(), m_followers.end(), item.id) == m_followers.end())
                {
                    m_followers.push_back(item.id);
                    follows = true;
                }
            }
            follows |= node->flags != item.flags;
            uint32_t restacked = (node->flags ^ item.flags) & LOOM_IS_LANDING ? Restacked : 0;
            node->flags = item.flags;
            if (item.animation_count > 0 || node->moving)
            {
                node->tracks = TracksOf(item);
                node->restage = true;
                if (node->tracks)
                {
                    if (!node->moving)
                    {
                        node->moving = std::make_unique<Moving>();
                    }
                    uint32_t looks = 0;
                    for (auto const& track : *node->tracks)
                    {
                        if (track.property != LOOM_PROPERTY_FRAME)
                        {
                            looks |= 1u << track.property;
                        }
                        else if (track.Resizes())
                        {
                            looks |= SizeBit;
                        }
                    }
                    node->moving->looks = looks & (LookBits | SizeBit);
                    auto& pose = node->moving->pose;
                    pose = Pose{};
                    if (auto const* style = item.style)
                    {
                        pose.opacity = style->opacity;
                        pose.fade = style->fade;
                        pose.anchor = style->anchor;
                        pose.offset = style->offset;
                        pose.shift = style->shift;
                        pose.scale = style->scale;
                        pose.grow = style->grow;
                        pose.tilt = style->tilt;
                        pose.rotation = style->rotation;
                        pose.perspective = style->perspective;
                        pose.mirrored = style->mirrored;
                        pose.matrixed = style->matrix != nullptr;
                        if (style->matrix)
                        {
                            std::copy(style->matrix, style->matrix + 16, pose.matrix.begin());
                        }
                    }
                }
            }
            if (change.what & (LOOM_CHANGE_ADDED | LOOM_CHANGE_CHILDREN))
            {
                node->children.clear();
                for (uint32_t j = change.index + 1; j < item.end; j = items[j].end)
                {
                    node->children.push_back(items[j].id);
                }
                for (auto child : node->children)
                {
                    auto found = m_nodes.find(child);
                    if (found != m_nodes.end())
                    {
                        found->second.parent = item.id;
                    }
                }
            }
            m_changed.push_back(item.id);
            m_what.push_back(change.what | restacked);
        }

        for (size_t k = 0; k < update.removed_count; ++k)
        {
            Erase(update.removed[k]);
        }
        if (follows)
        {
            FollowRows();
        }

        m_touched.clear();
        for (size_t i = 0; i < m_changed.size(); ++i)
        {
            auto found = m_nodes.find(m_changed[i]);
            if (found != m_nodes.end())
            {
                m_what[m_touched.size()] = m_what[i];
                m_touched.push_back(&found->second);
            }
        }
        m_what.resize(m_touched.size());

        for (size_t i = 0; i < m_touched.size(); ++i)
        {
            auto& node = *m_touched[i];
            int form = FormOf(node);
            if (node.wants != node.needs || (node.wants && (form != node.form || bool(node.pin) != (node.sticky || node.lifts))))
            {
                if (node.needs)
                {
                    Unmake(node);
                }
                node.needs = node.wants;
                node.form = node.needs ? form : 0;
                if (node.needs)
                {
                    Make(node.id, node);
                }
                m_what[i] |= Flipped;
            }
        }

        for (size_t i = 0; i < m_touched.size(); ++i)
        {
            auto const& node = *m_touched[i];
            uint32_t what = m_what[i];
            if (what & (LOOM_CHANGE_ADDED | LOOM_CHANGE_CHILDREN | Flipped))
            {
                m_dirty.push_back(node.needs ? node.id : HostOf(node));
            }
            if ((what & (LOOM_CHANGE_ADDED | Flipped | Restacked)) && node.parent != 0)
            {
                m_dirty.push_back(HostOf(node));
            }
        }
        std::sort(m_dirty.begin(), m_dirty.end());
        m_dirty.erase(std::unique(m_dirty.begin(), m_dirty.end()), m_dirty.end());
        for (auto host : m_dirty)
        {
            if (host != 0)
            {
                Place(host);
            }
        }

        for (size_t i = 0; i < m_touched.size(); ++i)
        {
            auto& node = *m_touched[i];
            if (node.needs)
            {
                if (node.restage)
                {
                    Loosen(node);
                }
                Write(node);
                Paint(node);
                if (node.control)
                {
                    node.control->Draw(node.frame.width, node.frame.height);
                }
                if (node.scroller)
                {
                    node.scroller->Set(node.scroll, node.frame.width, node.frame.height);
                }
                if (node.restage)
                {
                    node.restage = false;
                    if (node.tracks)
                    {
                        Bind(node);
                    }
                    else
                    {
                        node.moving.reset();
                    }
                }
            }
            else if (m_what[i] & (LOOM_CHANGE_FRAME | Flipped))
            {
                Moved(node);
            }
        }
        for (auto id : m_moved)
        {
            auto found = m_nodes.find(id);
            if (found != m_nodes.end() && found->second.needs)
            {
                Offset(found->second);
            }
        }
        for (size_t i = 0; i < m_rebound.size(); ++i)
        {
            auto found = m_nodes.find(m_rebound[i]);
            if (found == m_nodes.end() || !found->second.needs || !found->second.moving)
            {
                continue;
            }
            auto& node = found->second;
            Loosen(node);
            Write(node);
            Paint(node);
            Bind(node);
        }
        m_rebound.clear();
        for (auto id : m_expected)
        {
            auto found = m_nodes.find(id);
            if (found == m_nodes.end() || !found->second.control)
            {
                continue;
            }
            auto& control = *found->second.control;
            if (control.Lands())
            {
                control.Landed(ValueAnimation(found->second));
            }
            control.Settle();
        }
        m_expected.clear();
        Stick();
        Lift();
        m_focused = update.focused;
        m_focused_part = update.focused_part;
        Encircle();
    }

    int Renderer::FormOf(Node const& node) const
    {
        auto const& look = node.look;
        if (look.blur > 0)
        {
            return 2;
        }
        return look.box.clips && look.shadow ? 1 : 0;
    }

    double Renderer::PadOf(Node const& node) const
    {
        return node.form == 2 ? std::ceil(3 * node.look.blur) : 0;
    }

    ContainerVisual Renderer::Holder(Node const& node) const
    {
        return node.scroller ? node.scroller->Content() : node.inner ? node.inner : node.sprite;
    }

    void Renderer::Make(LoomId id, Node& node)
    {
        node.sprite = m_compositor.CreateSpriteVisual();
        ++m_visuals;
        ++m_created;
        if (node.form == 2)
        {
            auto layer = m_compositor.CreateLayerVisual();
            node.inner = m_compositor.CreateContainerVisual();
            layer.Children().InsertAtBottom(node.sprite);
            layer.Children().InsertAtTop(node.inner);
            node.visual = layer;
            m_visuals += 2;
            m_created += 2;
        }
        else
        {
            node.visual = node.sprite;
            if (node.form == 1)
            {
                node.inner = m_compositor.CreateContainerVisual();
                node.inner.RelativeSizeAdjustment({ 1, 1 });
                node.sprite.Children().InsertAtTop(node.inner);
                ++m_visuals;
                ++m_created;
            }
        }
        if (node.scroller)
        {
            (node.inner ? node.inner : node.sprite).Children().InsertAtTop(node.scroller->Area());
            node.scroller->Attach(node.visual);
        }
        if (node.control)
        {
            (node.inner ? node.inner : node.sprite).Children().InsertAtTop(node.control->Root());
        }
        if (node.guest)
        {
            (node.inner ? node.inner : node.sprite).Children().InsertAtTop(node.guest);
        }
        if (node.sticky || node.lifts)
        {
            node.pin = m_compositor.CreateContainerVisual();
            node.pin.Children().InsertAtTop(node.visual);
            node.sticks_to = 0;
            if (node.lifts)
            {
                std::ranges::find(m_lifted, node.id, &Lifted::id)->started = false;
            }
            ++m_visuals;
            ++m_created;
        }
        node.painted = false;
        node.hosted = false;
        node.placed.clear();
        float nan = std::numeric_limits<float>::quiet_NaN();
        node.written = { nan, nan, nan };
        node.size = { nan, nan };
        node.opacity = 1;
        node.turned = false;
        node.hides = false;
        if (node.parent == 0)
        {
            auto old = m_nodes.find(m_top);
            if (old != m_nodes.end() && old->second.visual && m_top != id)
            {
                m_root.Children().Remove(old->second.visual);
            }
            node.visual.BorderMode(CompositionBorderMode::Soft);
            m_root.Children().InsertAtTop(node.visual);
            m_top = id;
        }
    }

    void Renderer::Unmake(Node& node)
    {
        Unpaint(node);
        if (node.hosted)
        {
            Detach(node);
        }
        if (node.id == m_top)
        {
            m_root.Children().Remove(node.visual);
            m_top = 0;
        }
        for (auto id : node.placed)
        {
            auto found = m_nodes.find(id);
            if (found != m_nodes.end() && found->second.host == node.id)
            {
                found->second.hosted = false;
            }
        }
        if (!node.placed.empty())
        {
            Holder(node).Children().RemoveAll();
        }
        node.placed.clear();
        if (node.scroller)
        {
            node.scroller->Detach();
        }
        if (node.control)
        {
            (node.inner ? node.inner : node.sprite).Children().Remove(node.control->Root());
        }
        if (node.guest)
        {
            (node.inner ? node.inner : node.sprite).Children().Remove(node.guest);
        }
        if (node.moving)
        {
            Release(node.moving->bound, false);
            node.moving->plays.clear();
            node.moving->channels = nullptr;
            node.moving->sized = false;
            node.moving->offsets = false;
        }
        m_visuals -= (node.form == 2 ? 3 : node.form == 1 ? 2 : 1) + (node.pin ? 1 : 0);
        node.pin = nullptr;
        node.visual = nullptr;
        node.sprite = nullptr;
        node.inner = nullptr;
        node.form = 0;
    }

    void Renderer::Give(LoomId id, Visual const& visual, LoomRect const& at)
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end())
        {
            return;
        }
        auto& node = found->second;
        if (node.guest != visual)
        {
            auto holder = node.inner ? node.inner : node.sprite.as<ContainerVisual>();
            if (node.guest && holder)
            {
                holder.Children().Remove(node.guest);
            }
            node.guest = visual;
            if (visual && holder)
            {
                holder.Children().InsertAtTop(visual);
            }
        }
        if (visual)
        {
            visual.Offset({ float(at.x), float(at.y), 0 });
            visual.Size({ float(at.width), float(at.height) });
            visual.RelativeOffsetAdjustment({ 0, 0, 0 });
            if (node.moving && node.moving->hangs)
            {
                HangOnTheRight(visual, *node.moving->hangs);
            }
        }
    }

    void Renderer::FollowRows()
    {
        for (auto id : m_followers)
        {
            auto const& node = m_nodes.at(id);
            LoomItemFlags row = 0;
            for (auto found = m_nodes.find(node.parent); found != m_nodes.end(); found = m_nodes.find(found->second.parent))
            {
                row |= found->second.flags;
            }
            node.control->Follow(row);
        }
    }

    void Renderer::Erase(LoomId id)
    {
        auto top = m_nodes.find(id);
        if (top == m_nodes.end())
        {
            return;
        }
        if (top->second.parent != 0)
        {
            auto parent = m_nodes.find(top->second.parent);
            if (parent != m_nodes.end())
            {
                std::erase(parent->second.children, id);
            }
        }
        std::vector<LoomId> stack{ id };
        while (!stack.empty())
        {
            auto next = stack.back();
            stack.pop_back();
            auto found = m_nodes.find(next);
            if (found == m_nodes.end())
            {
                continue;
            }
            for (auto child : found->second.children)
            {
                auto other = m_nodes.find(child);
                if (other != m_nodes.end() && other->second.parent == next)
                {
                    stack.push_back(child);
                }
            }
            if (found->second.needs)
            {
                Unmake(found->second);
            }
            if (found->second.scroller)
            {
                std::erase(m_scrolls, next);
                m_visuals -= 2;
            }
            if (found->second.sticky)
            {
                std::erase(m_stuck, next);
            }
            if (found->second.lifts)
            {
                std::erase_if(m_lifted, [&](Lifted const& lifted) { return lifted.id == next; });
            }
            if (found->second.control && found->second.control->Follows())
            {
                std::erase(m_followers, next);
            }
            m_nodes.erase(found);
        }
    }

    LoomId Renderer::HostOf(Node const& node) const
    {
        for (auto parent = node.parent; parent != 0;)
        {
            auto found = m_nodes.find(parent);
            if (found == m_nodes.end())
            {
                return 0;
            }
            if (found->second.needs)
            {
                return parent;
            }
            parent = found->second.parent;
        }
        return 0;
    }

    void Renderer::Collect(Node const& node)
    {
        auto on_top = [](Node const& child) { return child.needs && (child.lifts || (child.flags & LOOM_IS_LANDING)); };
        bool sticks = false;
        bool rises = false;
        for (auto child : node.children)
        {
            auto found = m_nodes.find(child);
            if (found == m_nodes.end() || found->second.parent != node.id)
            {
                continue;
            }
            if (on_top(found->second))
            {
                rises = true;
            }
            else if (found->second.sticky)
            {
                sticks = true;
            }
            else if (found->second.needs)
            {
                m_wanted.push_back(child);
            }
            else
            {
                Collect(found->second);
            }
        }
        for (size_t i = 0; sticks && i < node.children.size(); ++i)
        {
            auto found = m_nodes.find(node.children[i]);
            if (found != m_nodes.end() && found->second.parent == node.id && found->second.sticky && !on_top(found->second))
            {
                m_wanted.push_back(found->first);
            }
        }
        for (size_t i = 0; rises && i < node.children.size(); ++i)
        {
            auto found = m_nodes.find(node.children[i]);
            if (found != m_nodes.end() && found->second.parent == node.id && on_top(found->second))
            {
                m_wanted.push_back(found->first);
            }
        }
    }

    void Renderer::Detach(Node& node)
    {
        auto host = m_nodes.find(node.host);
        if (host != m_nodes.end() && host->second.visual)
        {
            Holder(host->second).Children().Remove(Outer(node));
            std::erase(host->second.placed, node.id);
        }
        node.hosted = false;
    }

    Visual Renderer::Under(Node const& node) const
    {
        if (node.inner || node.scroller)
        {
            return nullptr;
        }
        return node.decorations.empty() ? nullptr : node.decorations.back();
    }

    Visual Renderer::Outer(Node const& node) const
    {
        return node.pin ? node.pin : node.visual;
    }

    void Renderer::Stick()
    {
        for (auto id : m_stuck)
        {
            auto& node = m_nodes.at(id);
            auto owner = m_nodes.find(node.sticky->scroll);
            if (!node.pin || owner == m_nodes.end() || !owner->second.scroller)
            {
                continue;
            }
            auto const& scroll = owner->second;
            bool across = scroll.scroll.flags & LOOM_SCROLL_ACROSS;
            double start = across ? node.frame.x : node.frame.y;
            double edge = node.sticky->inset - start;
            for (auto parent = node.parent; parent != 0 && parent != scroll.id;)
            {
                auto const& found = m_nodes.at(parent);
                edge -= across ? found.frame.x : found.frame.y;
                parent = found.parent;
            }
            float2 stuck{ float(edge), float(std::min(node.sticky->limit - start, 1e9)) };
            bool starts = node.sticks_to != scroll.id || node.sticks_across != across;
            if (starts || stuck != node.stuck)
            {
                node.pin.Properties().InsertVector2(L"stuck", stuck);
                node.stuck = stuck;
            }
            if (starts)
            {
                node.pin.StopAnimation(across ? L"Offset.Y" : L"Offset.X");
                node.pin.Offset({});
                auto follow = m_compositor.CreateExpressionAnimation(
                    across ? L"Min(Max(0,p.stuck.X-c.Offset.X),p.stuck.Y)" : L"Min(Max(0,p.stuck.X-c.Offset.Y),p.stuck.Y)");
                follow.SetReferenceParameter(L"p", node.pin);
                follow.SetReferenceParameter(L"c", scroll.scroller->Content());
                node.pin.StartAnimation(across ? L"Offset.X" : L"Offset.Y", follow);
                node.sticks_to = scroll.id;
                node.sticks_across = across;
            }
        }
    }

    void Renderer::Lift()
    {
        for (auto& lifted : m_lifted)
        {
            auto& node = m_nodes.at(lifted.id);
            if (!node.pin)
            {
                continue;
            }
            auto owner = m_nodes.find(lifted.lift.scroll);
            bool scrolls = lifted.lift.scroll != 0 && owner != m_nodes.end() && owner->second.scroller;
            LoomPoint start{ node.frame.x, node.frame.y };
            for (auto parent = node.parent; scrolls && parent != 0 && parent != lifted.lift.scroll;)
            {
                auto const& found = m_nodes.at(parent);
                start.x += found.frame.x;
                start.y += found.frame.y;
                parent = found.parent;
            }
            float2 at{ float(lifted.lift.at.x - start.x), float(lifted.lift.at.y - start.y) };
            if (!scrolls)
            {
                if (std::exchange(lifted.started, false))
                {
                    node.pin.StopAnimation(L"Offset");
                }
                node.pin.Offset({ at.x, at.y, 0 });
                continue;
            }
            bool starts = !lifted.started || lifted.to != owner->first;
            if (starts || at != lifted.at)
            {
                node.pin.Properties().InsertVector2(L"lifted", at);
                lifted.at = at;
            }
            if (starts)
            {
                auto follow = m_compositor.CreateExpressionAnimation(L"Vector3(p.lifted.X-c.Offset.X,p.lifted.Y-c.Offset.Y,0)");
                follow.SetReferenceParameter(L"p", node.pin);
                follow.SetReferenceParameter(L"c", owner->second.scroller->Content());
                node.pin.StartAnimation(L"Offset", follow);
                lifted.to = owner->first;
                lifted.started = true;
            }
        }
    }

    void Renderer::Place(LoomId id)
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end() || !found->second.needs)
        {
            return;
        }
        auto& host = found->second;
        m_wanted.clear();
        Collect(host);
        bool same = m_wanted == host.placed;
        for (size_t i = 0; same && i < m_wanted.size(); ++i)
        {
            auto const& child = m_nodes.at(m_wanted[i]);
            same = child.hosted && child.host == id;
        }
        if (same)
        {
            return;
        }

        auto children = Holder(host).Children();
        ++m_stamp;
        for (auto child : m_wanted)
        {
            m_nodes.at(child).stamp = m_stamp;
        }
        size_t kept = 0;
        for (auto child : host.placed)
        {
            auto other = m_nodes.find(child);
            if (other == m_nodes.end() || !other->second.hosted || other->second.host != id)
            {
                continue;
            }
            if (other->second.stamp != m_stamp)
            {
                children.Remove(Outer(other->second));
                other->second.hosted = false;
                continue;
            }
            other->second.place = kept++;
        }

        m_places.clear();
        for (auto child : m_wanted)
        {
            auto const& other = m_nodes.at(child);
            m_places.push_back(other.hosted && other.host == id ? other.place : New);
        }
        m_tails.clear();
        m_links.assign(m_places.size(), New);
        for (size_t i = 0; i < m_places.size(); ++i)
        {
            if (m_places[i] == New)
            {
                continue;
            }
            size_t low = 0;
            size_t high = m_tails.size();
            while (low < high)
            {
                size_t middle = (low + high) / 2;
                if (m_places[m_tails[middle]] < m_places[i])
                {
                    low = middle + 1;
                }
                else
                {
                    high = middle;
                }
            }
            m_links[i] = low > 0 ? m_tails[low - 1] : New;
            if (low == m_tails.size())
            {
                m_tails.push_back(i);
            }
            else
            {
                m_tails[low] = i;
            }
        }
        m_kept.assign(m_places.size(), false);
        for (size_t i = m_tails.empty() ? New : m_tails.back(); i != New; i = m_links[i])
        {
            m_kept[i] = true;
        }

        auto under = Under(host);
        Visual previous{ nullptr };
        for (size_t i = 0; i < m_wanted.size(); ++i)
        {
            auto& child = m_nodes.at(m_wanted[i]);
            auto outer = Outer(child);
            if (!m_kept[i])
            {
                if (child.hosted && child.host == id)
                {
                    children.Remove(outer);
                }
                else if (child.hosted)
                {
                    Detach(child);
                }
                if (previous)
                {
                    children.InsertAbove(outer, previous);
                }
                else if (under)
                {
                    children.InsertAbove(outer, under);
                }
                else
                {
                    children.InsertAtBottom(outer);
                }
                child.hosted = true;
                child.host = id;
                m_moved.push_back(child.id);
            }
            previous = outer;
        }
        host.placed.swap(m_wanted);
    }

    double Renderer::BaseX(Node const& node, double& y) const
    {
        double x = node.frame.x + node.look.offset.x;
        y = node.frame.y + node.look.offset.y;
        for (auto parent = node.parent; parent != 0;)
        {
            auto found = m_nodes.find(parent);
            if (found == m_nodes.end() || found->second.needs)
            {
                break;
            }
            x += found->second.frame.x;
            y += found->second.frame.y;
            parent = found->second.parent;
        }
        double pad = PadOf(node);
        y -= pad;
        return x - pad;
    }

    void Renderer::Offset(Node& node)
    {
        double y = 0;
        double x = BaseX(node, y);
        float3 offset{ float(x), float(y), 0 };
        if (offset != node.written)
        {
            node.visual.Offset(offset);
            node.written = offset;
            if (node.moving && node.moving->offsets && !node.restage)
            {
                m_rebound.push_back(node.id);
            }
        }
    }

    void Renderer::Moved(Node const& node)
    {
        for (auto child : node.children)
        {
            auto found = m_nodes.find(child);
            if (found == m_nodes.end() || found->second.parent != node.id)
            {
                continue;
            }
            if (found->second.needs)
            {
                Offset(found->second);
            }
            else
            {
                Moved(found->second);
            }
        }
    }

    void Renderer::Write(Node& node)
    {
        auto const& look = node.look;
        float width = float(node.frame.width);
        float height = float(node.frame.height);
        auto const* matrix = &look.Transform();
        Matrix padded;
        if (node.form == 2)
        {
            double pad = PadOf(node);
            padded = Multiply(Multiply(Translation(-pad, -pad), *matrix), Translation(pad, pad));
            matrix = &padded;
            float3 inside{ float(pad), float(pad), 0 };
            node.sprite.Offset(inside);
            node.sprite.Size({ width, height });
            node.inner.Offset(inside);
            node.inner.Size({ width, height });
            node.visual.Size({ float(width + 2 * pad), float(height + 2 * pad) });
            node.written.x = std::numeric_limits<float>::quiet_NaN();
        }
        else if (node.size.x != width || node.size.y != height)
        {
            node.visual.Size({ width, height });
            node.size = { width, height };
        }
        Offset(node);
        float opacity = float(look.opacity);
        if (opacity != node.opacity)
        {
            node.visual.Opacity(opacity);
            node.opacity = opacity;
        }
        bool turned = look.turned || node.form == 2;
        if (turned || node.turned)
        {
            node.visual.TransformMatrix(ToMatrix(*matrix));
            node.turned = turned;
        }
        if (look.hides_back != node.hides)
        {
            node.visual.BackfaceVisibility(look.hides_back ? CompositionBackfaceVisibility::Hidden : CompositionBackfaceVisibility::Inherit);
            node.hides = look.hides_back;
        }
    }

    Renderer::Plan Renderer::PlanOf(Node const& node) const
    {
        auto const& look = node.look;
        Plan plan;
        plan.box = look.box;
        auto const& box = plan.box;
        plan.worn = !look.Material().empty() && m_materials.contains(look.Material());
        plan.moving = node.moving && !node.tracks ? 0 : node.moving ? node.moving->looks : 0;
        bool solid = look.Solid() && !plan.worn && !(plan.moving & (1u << LOOM_PROPERTY_BACKGROUND));
        plan.hollow = look.shadow && !solid;
        plan.in_hand = plan.hollow && node.lifts && !plan.worn;
        bool shaped = plan.hollow || box.Rounded() || box.Bordered() || box.Inside();
        if (!shaped)
        {
            if (box.background || plan.worn)
            {
                plan.base = 1;
                plan.color = box.background;
            }
        }
        else
        {
            plan.base = 3;
        }
        plan.extra = look.extra;
        if (look.gradient)
        {
            plan.fill = look.Fill().kind == LOOM_GRADIENT_CONIC ? 2 : 1;
        }
        bool covers = plan.fill != 0;
        plan.shadow = look.shadow;
        plan.masked = plan.base == 3 && plan.shadow;
        plan.blur = node.form == 2 ? look.blur : 0;
        plan.holds = look.holds;
        if (plan.fill != 1 && plan.base != 3)
        {
            plan.moving &= ~SizeBit;
        }
        if (plan.moving & (1u << LOOM_PROPERTY_SHADOW))
        {
            plan.shadow = true;
        }
        if ((plan.moving & BoxBits) && plan.holds != Holds::Path)
        {
            plan.base = 3;
            plan.masked = plan.shadow;
        }
        bool glyph = plan.holds == Holds::Image && m_glyph_names.contains(look.Image().name);
        if (plan.base < 3 && !covers && !plan.masked && !box.clips && plan.holds != Holds::Path && !glyph && (plan.moving & ~SizeBit) == 0)
        {
            plan.box.width = 0;
            plan.box.height = 0;
        }
        return plan;
    }

    void Renderer::Paint(Node& node)
    {
        auto plan = PlanOf(node);
        if (node.painted && plan == node.plan)
        {
            return;
        }
        Unpaint(node);
        node.plan = std::move(plan);
        node.painted = true;
        auto const& p = node.plan;
        auto const& box = p.box;

        CompositionGeometry outline{ nullptr };
        if (p.base == 1)
        {
            if (auto brush = p.worn ? TakeMaterial(node, p.Material()) : nullptr)
            {
                node.sprite.Brush(brush);
                node.worn = node.sprite;
            }
            else
            {
                node.sprite.Brush(TakeColor(node, p.color));
            }
        }
        else if (p.base == 3)
        {
            outline = DecorateBox(node, p);
        }
        if (p.base != 3 && p.fill)
        {
            AddSprite(node, TakeFill(node, p));
        }
        if (p.holds == Holds::Image)
        {
            if (auto sprite = AddSprite(node, TakeImage(node, p.Image())))
            {
                auto const& edges = p.Image().edges;
                sprite.Offset({ float(edges.left), float(edges.top), 0 });
                sprite.Size({ float(-edges.left - edges.right), float(-edges.top - edges.bottom) });
                ClipContent(node, sprite, box, { -edges.left, -edges.top });
                if (m_glyph_names.contains(p.Image().name))
                {
                    node.plan.box.width = node.look.box.width;
                    node.plan.box.height = node.look.box.height;
                }
            }
        }
        else if (p.holds == Holds::Text)
        {
            PaintText(node, p.Text());
        }
        else if (p.holds == Holds::Path)
        {
            double pad = 0;
            Visual content{ nullptr };
            if (m_paths == PathWay::Surface)
            {
                content = DrawPath(node, p.Path(), node.frame.width, node.frame.height, pad);
            }
            else
            {
                content = MakePath(node, p.Path(), node.frame.width, node.frame.height, pad);
            }
            if (content)
            {
                AddDecoration(node, content);
                ClipContent(node, content, box, { pad, pad });
            }
        }
        if (p.shadow)
        {
            auto shadow = m_compositor.CreateDropShadow();
            ++m_created;
            auto const& cast = p.Cast();
            auto color = cast.color;
            shadow.Color(ToColor(color | 0xff000000u));
            shadow.Opacity(float(cast.opacity * double(color >> 24) / 255.0));
            shadow.BlurRadius(float(cast.radius * ShadowFactor));
            shadow.Offset({ float(cast.x), float(cast.y), 0 });
            std::string name;
            if (p.masked && outline)
            {
                auto mask = ShapeMask(node, outline, box);
                shadow.Mask(mask);
                name = " mask shape";
            }
            char text[128];
            std::snprintf(text, sizeof text, "shadow %08x %g %g %g,%g", color, cast.opacity, cast.radius, cast.x, cast.y);
            Name(node, shadow, text + name);
            Caster(node).Shadow(shadow);
        }
        if (box.clips)
        {
            auto clip = m_compositor.CreateGeometricClip(OuterGeometry(box));
            ++m_created;
            Name(node, clip, "clip " + Describe(box));
            (node.inner ? node.inner : node.visual).Clip(clip);
        }
        if (node.form == 2)
        {
            auto effect = BlurBrush(p.blur);
            char text[64];
            std::snprintf(text, sizeof text, "blur %g", p.blur);
            Name(node, effect, text);
            node.visual.as<LayerVisual>().Effect(effect);
        }
    }

    void Renderer::Unpaint(Node& node)
    {
        if (!node.painted)
        {
            return;
        }
        if (!node.decorations.empty())
        {
            auto children = node.sprite.Children();
            for (auto const& decoration : node.decorations)
            {
                children.Remove(decoration);
            }
            m_visuals -= node.decorations.size();
            node.decorations.clear();
        }
        node.dust.clear();
        node.worn = nullptr;
        node.sprite.Brush(nullptr);
        node.sprite.Shadow(nullptr);
        (node.inner ? node.inner : node.visual).Clip(nullptr);
        if (node.form == 2)
        {
            node.visual.as<LayerVisual>().Effect(nullptr);
        }
        for (auto* identity : node.named)
        {
            m_names.erase(identity);
        }
        node.named.clear();
        for (auto const& key : node.keys)
        {
            Release(key);
        }
        node.keys.clear();
        for (auto color : node.colors)
        {
            ReleaseColor(color);
        }
        node.colors.clear();
        if (node.moving)
        {
            node.moving->Forget();
        }
        node.painted = false;
    }

    void Renderer::AddDecoration(Node& node, Visual const& visual)
    {
        auto children = node.sprite.Children();
        if (node.decorations.empty())
        {
            children.InsertAtBottom(visual);
        }
        else
        {
            children.InsertAbove(visual, node.decorations.back());
        }
        node.decorations.push_back(visual);
        ++m_visuals;
    }

    SpriteVisual Renderer::AddSprite(Node& node, CompositionBrush const& brush)
    {
        if (!brush)
        {
            return nullptr;
        }
        auto sprite = m_compositor.CreateSpriteVisual();
        ++m_created;
        sprite.RelativeSizeAdjustment({ 1, 1 });
        sprite.Brush(brush);
        AddDecoration(node, sprite);
        return sprite;
    }

    CompositionGeometry Renderer::DecorateBox(Node& node, Plan const& p)
    {
        auto const& box = p.box;
        Moving* moving = node.moving && (p.moving & (BoxBits | SizeBit)) ? node.moving.get() : nullptr;
        auto moves = [&](LoomProperty property) { return (p.moving & (1u << property)) != 0; };
        bool uniform = box.UniformCorners();
        bool reshapes = moving && (moves(LOOM_PROPERTY_CORNERS) || moves(LOOM_PROPERTY_BORDER_WIDTH) || (p.moving & SizeBit));
        auto path = [&](winrt::com_ptr<ID2D1PathGeometry> const& source, Edge edge) {
            auto geometry = PathGeometry(source);
            if (reshapes)
            {
                moving->paths.emplace_back(geometry.as<CompositionPathGeometry>(), edge);
            }
            return geometry;
        };
        CompositionGeometry outer{ nullptr };
        if (uniform)
        {
            auto rounded = m_compositor.CreateRoundedRectangleGeometry();
            ++m_created;
            rounded.Size(SizeOf(box));
            float radius = float(Clamp(box, 0));
            rounded.CornerRadius({ radius, radius });
            if (moving)
            {
                moving->outer = rounded;
            }
            outer = rounded;
        }
        else
        {
            outer = path(OuterPath(m_factory, box, reshapes), Edge::Outer);
        }
        bool widths = moves(LOOM_PROPERTY_BORDER_WIDTH);
        bool inside = box.Inside() || (box.inside && widths);
        CompositionGeometry filling{ nullptr };
        auto area = [&]() -> CompositionGeometry const& {
            if (!filling && inside && uniform && box.UniformBorder() && !reshapes)
            {
                float width = float(box.border[0]);
                auto rounded = m_compositor.CreateRoundedRectangleGeometry();
                ++m_created;
                rounded.Offset({ width, width });
                rounded.Size({ std::max(0.0f, float(box.width) - 2 * width), std::max(0.0f, float(box.height) - 2 * width) });
                float radius = std::max(0.0f, float(Clamp(box, 0)) - width);
                rounded.CornerRadius({ radius, radius });
                filling = rounded;
            }
            if (!filling)
            {
                filling = inside ? path(InnerPath(m_factory, box, reshapes), Edge::Inner) : outer;
            }
            return filling;
        };
        ShapeVisual shapes{ nullptr };
        auto shape = [&](CompositionGeometry const& geometry) {
            if (!shapes)
            {
                shapes = m_compositor.CreateShapeVisual();
                float margin = float(1 / m_scale);
                shapes.RelativeSizeAdjustment({ 1, 1 });
                shapes.Offset({ -margin, -margin, 0 });
                shapes.Size({ 2 * margin, 2 * margin });
                ++m_created;
                AddDecoration(node, shapes);
            }
            auto sprite = m_compositor.CreateSpriteShape(geometry);
            ++m_created;
            sprite.Offset({ float(1 / m_scale), float(1 / m_scale) });
            shapes.Shapes().Append(sprite);
            return sprite;
        };
        auto cover = [&](CompositionBrush const& brush, bool under_ring = false) {
            auto sprite = AddSprite(node, brush);
            if (sprite && (box.Rounded() || (inside && !under_ring)))
            {
                sprite.Clip(m_compositor.CreateGeometricClip(under_ring ? outer : area()));
                ++m_created;
            }
            shapes = nullptr;
            return sprite;
        };
        auto surround = [&] {
            bool follows = moving && ((p.moving & SizeBit) || (moves(LOOM_PROPERTY_CORNERS) && !p.in_hand));
            auto caster = m_compositor.CreateSpriteVisual();
            caster.RelativeSizeAdjustment({ 1, 1 });
            double reach = ReachOf(node);
            auto around = PathGeometry(AroundPath(m_factory, box, reach, follows));
            if (follows)
            {
                moving->paths.emplace_back(around.as<CompositionPathGeometry>(), Edge::Around);
            }
            auto clip = m_compositor.CreateGeometricClip(around);
            m_created += 2;
            char text[48];
            std::snprintf(text, sizeof text, "clip %g around ", reach);
            Name(node, clip, text + Describe(box));
            caster.Clip(clip);
            AddDecoration(node, caster);
        };
        auto worn = p.worn ? TakeMaterial(node, p.Material()) : nullptr;
        if (p.hollow && !worn)
        {
            surround();
        }
        bool lines = moves(LOOM_PROPERTY_BORDER_COLOR) && !box.shaded;
        bool filled = box.background || moves(LOOM_PROPERTY_BACKGROUND) || p.worn;
        bool stroked = uniform && box.UniformBorder() && (box.Bordered() || widths);
        if (stroked && !box.Dashed() && !p.fill && !p.worn && !lines && ((!box.shaded && (box.line >> 24) == 255) || !filled))
        {
            double width = box.border[0];
            auto inset = InsetOf(box, width, moving);
            auto both = shape(inset);
            if (filled)
            {
                both.FillBrush(moves(LOOM_PROPERTY_BACKGROUND) ? (moving->fill = OwnColor(node, box.background, "fill")) : TakeColor(node, box.background));
            }
            both.StrokeBrush(box.shaded ? TakeShade(node, p) : TakeColor(node, box.line));
            both.StrokeThickness(float(width));
            both.StrokeMiterLimit(10);
            if (moving)
            {
                moving->stroke = both;
            }
            return outer;
        }
        if (filled)
        {
            if (worn)
            {
                bool under_ring = inside && box.Bordered() && !box.Dashed() && !box.shaded && !lines && (box.line >> 24) == 255;
                node.worn = cover(worn, under_ring);
                if (p.hollow)
                {
                    surround();
                }
            }
            else if (moves(LOOM_PROPERTY_BACKGROUND))
            {
                shape(area()).FillBrush(moving->fill = OwnColor(node, box.background, "fill"));
            }
            else
            {
                shape(area()).FillBrush(TakeColor(node, box.background));
            }
        }
        if (p.fill == 1)
        {
            if (auto brush = TakeFill(node, p))
            {
                shape(area()).FillBrush(brush);
            }
        }
        else if (p.fill == 2)
        {
            if (auto brush = TakeFill(node, p))
            {
                cover(brush);
            }
        }
        if (box.Bordered() || widths || lines)
        {
            CompositionBrush brush{ nullptr };
            if (box.shaded)
            {
                brush = TakeShade(node, p);
            }
            else if (lines)
            {
                brush = moving->line = OwnColor(node, box.line, "line");
            }
            else
            {
                brush = TakeColor(node, box.line);
            }
            if (box.Dashed())
            {
                auto stroke = shape(path(MiddlePath(m_factory, box, reshapes), Edge::Middle));
                stroke.StrokeBrush(brush);
                stroke.StrokeThickness(float(box.border[0]));
                stroke.StrokeMiterLimit(10);
                auto dashes = stroke.StrokeDashArray();
                dashes.Append(float(box.dash));
                dashes.Append(float(box.gap));
                stroke.StrokeDashOffset(float(box.dash_start));
                if (moving)
                {
                    moving->stroke = stroke;
                }
            }
            else if (stroked)
            {
                double width = box.border[0];
                auto stroke = shape(InsetOf(box, width, moving));
                stroke.StrokeBrush(brush);
                stroke.StrokeThickness(float(width));
                stroke.StrokeMiterLimit(10);
                if (moving)
                {
                    moving->stroke = stroke;
                }
            }
            else
            {
                shape(path(RingPath(m_factory, box, reshapes), Edge::Ring)).FillBrush(brush);
            }
        }
        return outer;
    }

    CompositionRoundedRectangleGeometry Renderer::InsetOf(Box const& box, double width, Moving* moving)
    {
        auto rounded = m_compositor.CreateRoundedRectangleGeometry();
        ++m_created;
        rounded.Offset({ float(width / 2), float(width / 2) });
        rounded.Size({ float(std::max(0.0, box.width - width)), float(std::max(0.0, box.height - width)) });
        float inner = float(std::max(0.0, Clamp(box, 0) - width / 2));
        rounded.CornerRadius({ inner, inner });
        if (moving)
        {
            moving->inset = rounded;
        }
        return rounded;
    }

    SpriteVisual Renderer::Caster(Node const& node) const
    {
        return node.plan.hollow ? node.decorations[node.worn ? 1 : 0].as<SpriteVisual>() : node.sprite;
    }

    double Renderer::ReachOf(Node const& node) const
    {
        auto reach = [](double radius, double x, double y) {
            return std::ceil(2 * ShadowFactor * std::max(0.0, radius) + std::max(std::abs(x), std::abs(y)) + 1);
        };
        auto const& cast = node.plan.Cast();
        double most = reach(cast.radius, cast.x, cast.y);
        if (node.plan.moving & (1u << LOOM_PROPERTY_SHADOW))
        {
            for (auto const& track : *node.tracks)
            {
                auto value = [&](double at, int component, double own) {
                    return track.components & (1 << component) ? KeyValue(track, at, component) : own;
                };
                for (int i = 0; track.property == LOOM_PROPERTY_SHADOW && i <= 32; ++i)
                {
                    double at = i / 32.0;
                    most = std::max(most, reach(value(at, 1, cast.radius), value(at, 2, cast.x), value(at, 3, cast.y)));
                }
            }
        }
        return most;
    }

    CompositionBrush Renderer::ShapeMask(Node& node, CompositionGeometry const& outline, Box const& box)
    {
        auto source = m_compositor.CreateShapeVisual();
        auto shape = m_compositor.CreateSpriteShape(outline);
        shape.FillBrush(TakeColor(node, 0xffffffffu));
        source.Shapes().Append(shape);
        source.Size(SizeOf(box));
        auto surface = m_compositor.CreateVisualSurface();
        surface.SourceVisual(source);
        surface.SourceSize(SizeOf(box));
        if (node.plan.moving & SizeBit)
        {
            auto size = m_compositor.CreateExpressionAnimation(L"v.Size");
            size.SetReferenceParameter(L"v", node.sprite);
            source.StartAnimation(L"Size", size);
            surface.StartAnimation(L"SourceSize", size);
            ++m_created;
        }
        auto mask = m_compositor.CreateSurfaceBrush(surface);
        m_created += 4;
        Name(node, mask, "shape mask " + Describe(box));
        return mask;
    }

    CompositionColorBrush Renderer::OwnColor(Node& node, LoomColor color, char const* role)
    {
        auto brush = m_compositor.CreateColorBrush(ToColor(color));
        ++m_created;
        char text[48];
        std::snprintf(text, sizeof text, "own %s %08x", role, color);
        Name(node, brush, text);
        return brush;
    }

    CompositionGeometry Renderer::OuterGeometry(Box const& box)
    {
        ++m_created;
        if (!box.Rounded())
        {
            auto rectangle = m_compositor.CreateRectangleGeometry();
            rectangle.Size(SizeOf(box));
            return rectangle;
        }
        if (box.UniformCorners())
        {
            auto rounded = m_compositor.CreateRoundedRectangleGeometry();
            rounded.Size(SizeOf(box));
            float radius = float(Clamp(box, 0));
            rounded.CornerRadius({ radius, radius });
            return rounded;
        }
        --m_created;
        return PathGeometry(OuterPath(m_factory, box));
    }

    CompositionGeometry Renderer::PathGeometry(winrt::com_ptr<ID2D1PathGeometry> const& path)
    {
        ++m_created;
        return m_compositor.CreatePathGeometry(PathOf(path));
    }

    CompositionPath Renderer::PathOf(winrt::com_ptr<ID2D1PathGeometry> const& path)
    {
        ++m_created;
        return CompositionPath{ winrt::make<GeometrySource>(path) };
    }

    CompositionEffectBrush Renderer::BlurBrush(double blur)
    {
        auto found = m_blurs.find(blur);
        if (found == m_blurs.end())
        {
            auto effect = BlurEffect(float(blur * m_scale), false, CompositionEffectSourceParameter(L"source"));
            found = m_blurs.emplace(blur, m_compositor.CreateEffectFactory(effect)).first;
        }
        ++m_created;
        return found->second.CreateBrush();
    }

    void Renderer::Name(Node& node, winrt::Windows::Foundation::IInspectable const& object, std::string name)
    {
        auto identity = Identity(object);
        m_names[identity] = std::move(name);
        node.named.push_back(identity);
    }

    void Renderer::Unname(Node& node, winrt::Windows::Foundation::IInspectable const& object)
    {
        auto identity = Identity(object);
        m_names.erase(identity);
        std::erase(node.named, identity);
    }

    std::string Renderer::NameOf(winrt::Windows::Foundation::IInspectable const& object) const
    {
        if (!object)
        {
            return "none";
        }
        auto found = m_names.find(Identity(object));
        return found == m_names.end() ? "?" : found->second;
    }

    CompositionColorBrush Renderer::TakeColor(Node& node, LoomColor color)
    {
        auto& shared = m_colors[color];
        if (!shared.brush)
        {
            shared.brush = m_compositor.CreateColorBrush(ToColor(color));
            shared.identity = Identity(shared.brush);
            char text[32];
            std::snprintf(text, sizeof text, "color %08x", color);
            m_names[shared.identity] = text;
            ++m_created;
        }
        ++shared.users;
        node.colors.push_back(color);
        return shared.brush.as<CompositionColorBrush>();
    }

    void Renderer::ReleaseColor(LoomColor color)
    {
        auto found = m_colors.find(color);
        if (found != m_colors.end() && --found->second.users == 0)
        {
            m_names.erase(found->second.identity);
            m_colors.erase(found);
        }
    }

    CompositionBrush Renderer::TakeMaterial(Node& node, std::string const& name)
    {
        auto key = "M" + name;
        if (auto* shared = Find(node, key))
        {
            return shared->brush;
        }
        auto found = m_materials.find(name);
        if (found == m_materials.end())
        {
            return nullptr;
        }
        auto brush = found->second->Make(m_compositor);
        if (!brush)
        {
            return nullptr;
        }
        ++m_created;
        Keep(node, key, brush, "material " + name + " " + found->second->Shape()).material = found->second;
        return brush;
    }

    void Renderer::Materials(MaterialTable materials)
    {
        m_materials = std::move(materials);
        bool swapped = false;
        for (auto& [key, shared] : m_shared)
        {
            if (!shared.material)
            {
                continue;
            }
            auto name = key.substr(1);
            auto found = m_materials.find(name);
            if (found == m_materials.end() || found->second == shared.material)
            {
                continue;
            }
            auto const& material = *found->second;
            if (material.Shape() == shared.material->Shape())
            {
                material.Recolor(shared.brush);
            }
            else
            {
                auto brush = material.Make(m_compositor);
                if (!brush)
                {
                    continue;
                }
                ++m_created;
                m_names.erase(shared.identity);
                shared.brush = brush;
                shared.identity = Identity(brush);
                m_names[shared.identity] = "material " + name + " " + material.Shape();
                swapped = true;
            }
            shared.material = found->second;
        }
        for (auto& [id, node] : m_nodes)
        {
            if (!node.painted || node.plan.Material().empty())
            {
                continue;
            }
            if (PlanOf(node) == node.plan)
            {
                if (swapped && node.worn)
                {
                    node.worn.Brush(m_shared.at("M" + node.plan.Material()).brush);
                }
                continue;
            }
            bool moves = node.moving && node.tracks;
            if (moves)
            {
                Loosen(node);
                Write(node);
            }
            Paint(node);
            if (moves)
            {
                Bind(node);
            }
        }
    }

    Renderer::Shared* Renderer::Find(Node& node, std::string const& key)
    {
        auto found = m_shared.find(key);
        if (found == m_shared.end())
        {
            return nullptr;
        }
        ++found->second.users;
        node.keys.push_back(key);
        return &found->second;
    }

    Renderer::Shared& Renderer::Keep(Node& node, std::string const& key, CompositionBrush const& brush, std::string name)
    {
        auto& shared = m_shared[key];
        shared.brush = brush;
        shared.identity = Identity(brush);
        shared.users = 1;
        m_names[shared.identity] = std::move(name);
        node.keys.push_back(key);
        return shared;
    }

    void Renderer::KeepSurface(Node& node, std::string const& key, CompositionDrawingSurface const& surface, std::string name)
    {
        auto& shared = m_shared[key];
        shared.surface = surface;
        shared.identity = Identity(surface);
        shared.users = 1;
        m_names[shared.identity] = std::move(name);
        node.keys.push_back(key);
        ++m_surfaces;
    }

    void Renderer::Release(std::string const& key)
    {
        auto found = m_shared.find(key);
        if (found != m_shared.end() && --found->second.users == 0)
        {
            m_names.erase(found->second.identity);
            if (found->second.surface)
            {
                --m_surfaces;
            }
            m_shared.erase(found);
        }
    }

    CompositionBrush Renderer::TakeFill(Node& node, Plan const& plan)
    {
        auto const& gradient = plan.Fill();
        double width = plan.box.width;
        double height = plan.box.height;
        bool own = (plan.moving & SizeBit) && plan.fill == 1;
        std::string key = "G";
        PutGradient(key, gradient);
        Put(key, width);
        Put(key, height);
        if (auto* shared = own ? nullptr : Find(node, key))
        {
            return shared->brush;
        }
        auto name = Describe(gradient, width, height);
        if (plan.fill == 2)
        {
            auto pw = std::lround(width * m_scale);
            auto ph = std::lround(height * m_scale);
            if (pw <= 0 || ph <= 0)
            {
                return nullptr;
            }
            std::vector<uint32_t> pixels(size_t(pw) * size_t(ph));
            DrawConic(gradient, uint32_t(pw), uint32_t(ph), pixels.data());
            auto surface = Upload(uint32_t(pw), uint32_t(ph), pixels.data(), uint32_t(pw) * 4);
            auto brush = m_compositor.CreateSurfaceBrush(surface);
            brush.Stretch(CompositionStretch::Fill);
            brush.BitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor);
            ++m_created;
            auto& shared = Keep(node, key, brush, "conic " + name);
            shared.surface = surface;
            ++m_surfaces;
            return brush;
        }
        CompositionGradientBrush brush{ nullptr };
        if (gradient.kind == LOOM_GRADIENT_RADIAL)
        {
            auto radial = m_compositor.CreateRadialGradientBrush();
            radial.MappingMode(CompositionMappingMode::Absolute);
            radial.EllipseCenter({ float(gradient.start.x * width), float(gradient.start.y * height) });
            radial.EllipseRadius({ float(std::abs(gradient.end.x - gradient.start.x) * width),
                float(std::abs(gradient.end.y - gradient.start.y) * height) });
            brush = radial;
        }
        else
        {
            auto linear = m_compositor.CreateLinearGradientBrush();
            linear.MappingMode(CompositionMappingMode::Absolute);
            linear.StartPoint({ float(gradient.start.x * width), float(gradient.start.y * height) });
            linear.EndPoint({ float(gradient.end.x * width), float(gradient.end.y * height) });
            brush = linear;
        }
        auto stops = brush.ColorStops();
        for (auto const& stop : gradient.stops)
        {
            stops.Append(m_compositor.CreateColorGradientStop(float(stop.at), ToColor(stop.color)));
            ++m_created;
        }
        ++m_created;
        if (own)
        {
            node.moving->gradient = brush;
            Name(node, brush, "own gradient " + name);
            return brush;
        }
        Keep(node, key, brush, "gradient " + name);
        return brush;
    }

    CompositionBrush Renderer::TakeShade(Node& node, Plan const& plan)
    {
        auto const& shade = plan.Edge();
        bool upright = shade.Upright();
        double size = upright ? plan.box.height : plan.box.width;
        auto point = [&](Along const& along) {
            float at = float(along.At(size));
            return upright ? float2{ 0, at } : float2{ at, 0 };
        };
        auto start = point(shade.Start());
        auto end = point(shade.End());
        bool own = (plan.moving & SizeBit) && (shade.Start().share != 0 || shade.End().share != 0);
        std::string key = "B";
        Put(key, start);
        Put(key, end);
        for (auto const& stop : shade.stops)
        {
            Put(key, stop.at);
            Put(key, stop.color);
        }
        if (auto* shared = own ? nullptr : Find(node, key))
        {
            return shared->brush;
        }
        auto brush = m_compositor.CreateLinearGradientBrush();
        brush.MappingMode(CompositionMappingMode::Absolute);
        brush.StartPoint(start);
        brush.EndPoint(end);
        auto stops = brush.ColorStops();
        for (auto const& stop : shade.stops)
        {
            stops.Append(m_compositor.CreateColorGradientStop(float(stop.at), ToColor(stop.color)));
            ++m_created;
        }
        ++m_created;
        char name[160];
        int used = std::snprintf(name, sizeof name, "shade %g,%g to %g,%g", start.x, start.y, end.x, end.y);
        for (auto const& stop : shade.stops)
        {
            if (used > 0 && size_t(used) < sizeof name)
            {
                used += std::snprintf(name + used, sizeof name - size_t(used), " %g:%08x", stop.at, stop.color);
            }
        }
        if (own)
        {
            node.moving->shade = brush;
            Name(node, brush, std::string("own ") + name);
            return brush;
        }
        Keep(node, key, brush, name);
        return brush;
    }

    CompositionBrush Renderer::TakeImage(Node& node, ImageLook const& image)
    {
        std::string surfaceKey = "S" + image.name;
        LoomColor inked = image.tint == 0 ? m_glyph_color : image.tint;
        double shown = GlyphSide(image.fit, node.frame.width - image.edges.left - image.edges.right,
            node.frame.height - image.edges.top - image.edges.bottom);
        char ink[48];
        std::snprintf(ink, sizeof ink, "G%08x %g ", inked, shown);
        std::string glyphKey = ink + image.name;
        CompositionDrawingSurface surface{ nullptr };
        bool glyph = false;
        if (auto* shared = Find(node, surfaceKey))
        {
            surface = shared->surface;
        }
        else if (auto* drawn = Find(node, glyphKey))
        {
            surface = drawn->surface;
            glyph = true;
        }
        else
        {
            auto bitmap = m_images ? m_images(image.name) : nullptr;
            if (!bitmap)
            {
                return nullptr;
            }
            if (!bitmap->glyph.empty())
            {
                surface = DrawGlyph(*bitmap, inked, shown);
                if (!surface)
                {
                    return nullptr;
                }
                m_glyph_names.insert(image.name);
                KeepSurface(node, glyphKey, surface, "glyph " + image.name);
                glyph = true;
            }
            else
            {
                if (bitmap->width == 0 || bitmap->height == 0)
                {
                    return nullptr;
                }
                surface = Upload(bitmap->width, bitmap->height, bitmap->pixels.data(), bitmap->width * 4);
                KeepSurface(node, surfaceKey, surface, "image " + image.name);
            }
        }
        LoomColor tint = glyph && image.tint == 0 ? m_glyph_color : image.tint;
        std::string key = "I" + std::to_string(image.fit) + " " + (glyph ? glyphKey : image.name);
        CompositionBrush brush{ nullptr };
        if (auto* shared = Find(node, key))
        {
            brush = shared->brush;
        }
        else
        {
            auto source = m_compositor.CreateSurfaceBrush(surface);
            ++m_created;
            switch (image.fit)
            {
            case LOOM_FIT_STRETCH:
                source.Stretch(CompositionStretch::Fill);
                break;
            case LOOM_FIT_FILL:
                source.Stretch(CompositionStretch::UniformToFill);
                break;
            case LOOM_FIT_CENTER:
                source.Stretch(glyph ? CompositionStretch::Uniform : CompositionStretch::None);
                break;
            default:
                source.Stretch(CompositionStretch::Uniform);
                break;
            }
            ImageLook untinted = image;
            untinted.tint = 0;
            Keep(node, key, source, "image " + Describe(untinted));
            brush = source;
        }
        if (node.moving && (node.plan.moving & (1u << LOOM_PROPERTY_FOREGROUND)))
        {
            auto masked = m_compositor.CreateMaskBrush();
            ++m_created;
            node.moving->tint = OwnColor(node, image.tint, "tint");
            masked.Source(node.moving->tint);
            masked.Mask(brush);
            Name(node, masked, "moving tint " + key);
            return masked;
        }
        if ((tint >> 24) == 0 && !glyph)
        {
            return brush;
        }
        char named[16];
        std::snprintf(named, sizeof named, "T%08x ", tint);
        std::string tinted = named + key;
        if (auto* shared = Find(node, tinted))
        {
            return shared->brush;
        }
        auto masked = m_compositor.CreateMaskBrush();
        masked.Source(TakeColor(node, tint));
        masked.Mask(brush);
        ++m_created;
        Keep(node, tinted, masked, "tinted " + Describe(image));
        return masked;
    }

    CompositionDrawingSurface Renderer::DrawGlyph(Bitmap const& glyph, LoomColor color, double shown)
    {
        if (!m_texts || m_lost || !(glyph.size > 0))
        {
            return nullptr;
        }
        auto const& text = m_texts->Glyph(glyph.glyph, glyph.family, glyph.size, color);
        double box = text.bounds.width;
        double side = std::ceil((shown > 0 ? shown : glyph.size) * m_scale);
        double scale = side / box;
        Inked inked;
        if (!Ink(text, { box, box }, scale, scale, { 0, 0, side, side }, true, inked))
        {
            return nullptr;
        }
        return inked.surface;
    }

    void Renderer::GlyphColor(LoomColor color)
    {
        if (color == m_glyph_color)
        {
            return;
        }
        m_glyph_color = color;
        Repaint();
    }

    ShapeVisual Renderer::MakePath(Node& node, PathLook const& path, double width, double height, double& pad)
    {
        uint32_t moves = node.moving ? node.plan.moving : 0;
        bool filled = (path.fill >> 24) != 0 || (moves & (1u << LOOM_PROPERTY_BACKGROUND));
        bool stroked = path.Stroked() ||
            (path.width > 0 && (moves & ((1u << LOOM_PROPERTY_BORDER_COLOR) | (1u << LOOM_PROPERTY_STROKE)))) ||
            (moves & (1u << LOOM_PROPERTY_BORDER_WIDTH));
        if (!filled && !stroked)
        {
            return nullptr;
        }
        pad = stroked ? std::ceil(PathPad(path)) + 1 : 0;
        auto shapes = m_compositor.CreateShapeVisual();
        ++m_created;
        shapes.Offset({ float(-pad), float(-pad), 0 });
        shapes.Size({ float(width + 2 * pad), float(height + 2 * pad) });
        auto geometry = PathGeometry(GeometryOf(m_factory, path));
        auto add = [&](CompositionGeometry const& from) {
            auto shape = m_compositor.CreateSpriteShape(from);
            ++m_created;
            shape.Offset({ float(pad), float(pad) });
            shapes.Shapes().Append(shape);
            return shape;
        };
        CompositionSpriteShape filling{ nullptr };
        if (filled)
        {
            filling = add(geometry);
            if (moves & (1u << LOOM_PROPERTY_BACKGROUND))
            {
                node.moving->fill = OwnColor(node, path.fill, "fill");
                filling.FillBrush(node.moving->fill);
            }
            else
            {
                filling.FillBrush(TakeColor(node, path.fill));
            }
        }
        if (stroked)
        {
            CompositionSpriteShape line{ nullptr };
            if (path.Trimmed() || (moves & (1u << LOOM_PROPERTY_STROKE)))
            {
                auto trimmed = filled ? PathGeometry(GeometryOf(m_factory, path)) : geometry;
                trimmed.TrimStart(float(path.from));
                trimmed.TrimEnd(float(path.to));
                line = add(trimmed);
                if (moves & (1u << LOOM_PROPERTY_STROKE))
                {
                    node.moving->trim = trimmed;
                }
            }
            else
            {
                line = filled ? filling : add(geometry);
            }
            if (moves & ((1u << LOOM_PROPERTY_BORDER_COLOR) | (1u << LOOM_PROPERTY_BORDER_WIDTH)))
            {
                node.moving->line = OwnColor(node, path.line, "line");
                node.moving->stroke = line;
                line.StrokeBrush(node.moving->line);
            }
            else
            {
                line.StrokeBrush(TakeColor(node, path.line));
            }
            line.StrokeThickness(float(path.width));
            auto cap = path.end == LOOM_LINE_END_ROUND ? CompositionStrokeCap::Round
                : path.end == LOOM_LINE_END_SQUARE     ? CompositionStrokeCap::Square
                                                       : CompositionStrokeCap::Flat;
            line.StrokeStartCap(cap);
            line.StrokeEndCap(cap);
            line.StrokeDashCap(cap);
            line.StrokeLineJoin(path.join == LOOM_LINE_JOIN_ROUND ? CompositionStrokeLineJoin::Round
                    : path.join == LOOM_LINE_JOIN_FLAT          ? CompositionStrokeLineJoin::Bevel
                                                                : CompositionStrokeLineJoin::MiterOrBevel);
            line.StrokeMiterLimit(10);
            if (path.Dashed() && !path.Trimmed())
            {
                auto dashes = line.StrokeDashArray();
                dashes.Append(float(path.dash));
                dashes.Append(float(path.gap));
                line.StrokeDashOffset(float(path.dash_start));
            }
        }
        Name(node, shapes, "path " + Describe(path));
        return shapes;
    }

    SpriteVisual Renderer::DrawPath(Node& node, PathLook const& path, double width, double height, double& pad)
    {
        if ((path.fill >> 24) == 0 && !path.Stroked())
        {
            return nullptr;
        }
        auto margin = uint32_t(std::ceil(PathPad(path) * m_scale)) + 1;
        pad = margin / m_scale;
        auto pw = uint32_t(std::max(0l, std::lround(width * m_scale))) + 2 * margin;
        auto ph = uint32_t(std::max(0l, std::lround(height * m_scale))) + 2 * margin;
        std::string key = "P" + Describe(path);
        Put(key, pw);
        Put(key, ph);
        CompositionBrush brush{ nullptr };
        if (auto* found = Find(node, key))
        {
            brush = found->brush;
        }
        else
        {
            auto surface = DrawSoftware(pw, ph, [&](ID2D1RenderTarget* target, ID2D1SolidColorBrush*) {
                target->SetTransform(D2D1::Matrix3x2F::Translation(float(pad), float(pad)) * D2D1::Matrix3x2F::Scale(float(m_scale), float(m_scale)));
                loom::DrawPath(target, m_factory, path);
            });
            auto source = m_compositor.CreateSurfaceBrush(surface);
            source.Stretch(CompositionStretch::Fill);
            source.BitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor);
            ++m_created;
            auto& shared = Keep(node, key, source, "path " + Describe(path));
            shared.surface = surface;
            ++m_surfaces;
            brush = source;
        }
        auto sprite = m_compositor.CreateSpriteVisual();
        ++m_created;
        sprite.Offset({ float(-pad), float(-pad), 0 });
        sprite.Size({ float(pw / m_scale), float(ph / m_scale) });
        sprite.Brush(brush);
        return sprite;
    }

    void Renderer::ClipContent(Node& node, Visual const& visual, Box const& box, LoomPoint at)
    {
        if (!box.clips || !node.inner)
        {
            return;
        }
        auto clip = m_compositor.CreateGeometricClip(OuterGeometry(box));
        ++m_created;
        clip.Offset({ float(at.x), float(at.y) });
        Name(node, clip, "clip " + Describe(box));
        visual.Clip(clip);
    }

    void Renderer::UseTexts(Texts* texts, TextWay way)
    {
        m_texts = texts;
        m_text_way = way;
    }

    void Renderer::Titles(LoomTheme const& theme)
    {
        LoomFont font{ {}, 14, 400, 0 };
        for (size_t i = 0; i < theme.font_count; ++i)
        {
            if (std::string_view(theme.fonts[i].name.data, theme.fonts[i].name.size) == "body")
            {
                font = theme.fonts[i].font;
            }
        }
        if (m_texts && m_texts->TitlesIn(font))
        {
            Repaint();
        }
    }

    void Renderer::PaintText(Node& node, TextLook const& look)
    {
        if (!m_texts || m_lost)
        {
            return;
        }
        auto text = look.View(m_runs);
        LoomPoint size{ node.frame.width, node.frame.height };
        bool coverage = m_text_way == TextWay::Coverage && look.OneColor() && !m_texts->Colored(text);
        Inked inked;
        if (!Ink(text, size, ScaleOf(node.look.Transform()), coverage, inked))
        {
            return;
        }
        auto id = std::to_string(node.id);
        KeepSurface(node, "T" + id, inked.surface, "text " + id);
        auto source = m_compositor.CreateSurfaceBrush(inked.surface);
        ++m_created;
        source.Stretch(CompositionStretch::Fill);
        CompositionBrush brush = source;
        if (coverage)
        {
            auto mask = m_compositor.CreateMaskBrush();
            ++m_created;
            if (node.moving && (node.plan.moving & (1u << LOOM_PROPERTY_FOREGROUND)))
            {
                node.moving->tint = OwnColor(node, look.Color(), "tint");
                mask.Source(node.moving->tint);
            }
            else
            {
                mask.Source(TakeColor(node, look.Color()));
            }
            mask.Mask(source);
            brush = mask;
        }
        Keep(node, "TB" + id, brush, "text brush " + id);
        if (auto sprite = AddSprite(node, brush))
        {
            sprite.RelativeSizeAdjustment({ 0, 0 });
            sprite.Size({ float(inked.width), float(inked.height) });
            sprite.Offset({ float(inked.x), float(inked.y), 0 });
        }
        Sprinkle(node, text, size, m_scale * ScaleOf(node.look.Transform()).x);
    }

    void Renderer::Sprinkle(Node& node, LoomText const& text, LoomPoint size, double scale)
    {
        bool any = false;
        for (size_t i = 0; i < text.run_count; ++i)
        {
            any |= (text.runs[i].flags & LOOM_RUN_SPOILER) != 0;
        }
        if (!any)
        {
            return;
        }
        std::vector<std::pair<LoomRect, LoomColor>> lines;
        m_texts->Spoilers(text, size, lines);
        for (auto const& [at, color] : lines)
        {
            auto dust = std::make_unique<Dust>(m_compositor, m_graphics->composition, at, scale, color);
            if (!dust->Draw())
            {
                Lose();
                return;
            }
            AddDecoration(node, dust->visual);
            node.dust.push_back(std::move(dust));
        }
        if (!node.dust.empty() && std::find(m_dusty.begin(), m_dusty.end(), node.id) == m_dusty.end())
        {
            m_dusty.push_back(node.id);
        }
    }

    bool Renderer::Shows(Node const& node, LoomRect at) const
    {
        if (!m_seen)
        {
            return false;
        }
        auto meets = [](LoomRect const& r, double width, double height) {
            return r.x < width && r.y < height && r.x + r.width > 0 && r.y + r.height > 0;
        };
        at.x += node.frame.x;
        at.y += node.frame.y;
        for (auto parent = node.parent; parent != 0;)
        {
            auto found = m_nodes.find(parent);
            if (found == m_nodes.end())
            {
                return false;
            }
            auto const& owner = found->second;
            if (owner.scroller)
            {
                (owner.scroller->Across() ? at.x : at.y) -= owner.scroller->At();
                if (!meets(at, owner.frame.width, owner.frame.height))
                {
                    return false;
                }
            }
            at.x += owner.frame.x;
            at.y += owner.frame.y;
            parent = owner.parent;
        }
        return meets(at, m_seen_width, m_seen_height);
    }

    bool Renderer::Watch(double width, double height, bool shown)
    {
        m_seen_width = width;
        m_seen_height = height;
        m_seen = shown;
        for (auto id : m_dusty)
        {
            auto found = m_nodes.find(id);
            if (found == m_nodes.end())
            {
                continue;
            }
            for (auto const& dust : found->second.dust)
            {
                if (Shows(found->second, dust->at))
                {
                    return true;
                }
            }
        }
        return false;
    }

    bool Renderer::Shake()
    {
        bool shown = false;
        std::erase_if(m_dusty, [this](LoomId id) {
            auto found = m_nodes.find(id);
            return found == m_nodes.end() || found->second.dust.empty();
        });
        for (auto id : m_dusty)
        {
            auto& node = m_nodes.find(id)->second;
            for (auto const& dust : node.dust)
            {
                if (m_lost || !Shows(node, dust->at))
                {
                    continue;
                }
                shown = true;
                if (!dust->Draw())
                {
                    Lose();
                }
            }
        }
        return shown;
    }

    void Renderer::Lose()
    {
        m_lost = true;
        m_graphics->Lose();
    }

    std::shared_ptr<Title const> Renderer::TitleOf(std::string const& name, bool right_to_left)
    {
        auto title = std::make_shared<Title>();
        if (!m_texts || m_lost)
        {
            return title;
        }
        LoomTextSize measured{};
        auto const& text = m_texts->Title(name, right_to_left, measured);
        title->width = measured.width;
        title->height = measured.height;
        title->colored = m_text_way != TextWay::Coverage || m_texts->Colored(text);
        Inked inked;
        if (Ink(text, { measured.width, measured.height }, { 1, 1 }, !title->colored, inked))
        {
            title->brush = m_compositor.CreateSurfaceBrush(inked.surface);
            title->brush.Stretch(CompositionStretch::Fill);
            title->at = { float(inked.x), float(inked.y) };
            title->size = { float(inked.width), float(inked.height) };
        }
        return title;
    }

    bool Renderer::Ink(LoomText const& text, LoomPoint size, LoomPoint stretch, bool coverage, Inked& inked)
    {
        auto ink = m_texts->InkOf(text, size);
        double sx = m_scale * stretch.x;
        double sy = m_scale * stretch.y;
        double x0 = std::floor(ink.left * sx) - 1;
        double y0 = std::floor(ink.top * sy) - 1;
        double x1 = std::ceil(ink.right * sx) + 1;
        double y1 = std::ceil(ink.bottom * sy) + 1;
        return Ink(text, size, sx, sy, { x0, y0, x1 - x0, y1 - y0 }, coverage, inked);
    }

    bool Renderer::Ink(LoomText const& text, LoomPoint size, double sx, double sy, LoomRect pixels, bool coverage, Inked& inked)
    {
        double x0 = pixels.x;
        double y0 = pixels.y;
        if (!(pixels.width > 0 && pixels.height > 0) || pixels.width > 16384 || pixels.height > 16384)
        {
            return false;
        }
        auto pw = uint32_t(pixels.width);
        auto ph = uint32_t(pixels.height);
        auto format = coverage ? winrt::GraphicsDirectX::DirectXPixelFormat::A8UIntNormalized
                               : winrt::GraphicsDirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized;
        auto surface = MakeSurface(m_graphics->composition, pw, ph, format);
        if (!surface)
        {
            Lose();
            return false;
        }
        ++m_created;
        auto interop = surface.as<winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop>();
        winrt::com_ptr<ID2D1DeviceContext> context;
        POINT offset{};
        HRESULT began = interop->BeginDraw(nullptr, __uuidof(ID2D1DeviceContext), context.put_void(), &offset);
        if (IsLoss(began))
        {
            Lose();
            return false;
        }
        winrt::check_hresult(began);
        context->PushAxisAlignedClip(D2D1::RectF(float(offset.x), float(offset.y), float(offset.x + pw), float(offset.y + ph)),
            D2D1_ANTIALIAS_MODE_ALIASED);
        context->Clear(D2D1::ColorF(0, 0.0f));
        context->SetTransform(
            D2D1::Matrix3x2F::Scale(float(sx), float(sy)) * D2D1::Matrix3x2F::Translation(float(offset.x - x0), float(offset.y - y0)));
        m_texts->Draw(context.get(), text, size, { 0, 0 }, coverage, m_images);
        context->PopAxisAlignedClip();
        HRESULT ended = interop->EndDraw();
        if (IsLoss(ended))
        {
            Lose();
            return false;
        }
        winrt::check_hresult(ended);
        inked = { surface, x0 / sx, y0 / sy, pw / sx, ph / sy };
        return true;
    }

    CompositionDrawingSurface Renderer::DrawSoftware(
        uint32_t width, uint32_t height, std::function<void(ID2D1RenderTarget*, ID2D1SolidColorBrush*)> const& draw)
    {
        winrt::com_ptr<IWICBitmap> pixels;
        winrt::check_hresult(
            m_graphics->imaging->CreateBitmap(width, height, GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand, pixels.put()));
        auto properties = D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED), 96.0f, 96.0f);
        winrt::com_ptr<ID2D1RenderTarget> software;
        winrt::check_hresult(m_factory->CreateWicBitmapRenderTarget(pixels.get(), properties, software.put()));
        winrt::com_ptr<ID2D1SolidColorBrush> brush;
        winrt::check_hresult(software->CreateSolidColorBrush(D2D1::ColorF(0, 0.0f), brush.put()));
        software->BeginDraw();
        software->Clear(D2D1::ColorF(0, 0.0f));
        software->SetTransform(D2D1::Matrix3x2F::Scale(float(m_scale), float(m_scale)));
        draw(software.get(), brush.get());
        winrt::check_hresult(software->EndDraw());

        WICRect all{ 0, 0, int(width), int(height) };
        winrt::com_ptr<IWICBitmapLock> lock;
        winrt::check_hresult(pixels->Lock(&all, WICBitmapLockRead, lock.put()));
        UINT stride = 0;
        UINT size = 0;
        BYTE* data = nullptr;
        winrt::check_hresult(lock->GetStride(&stride));
        winrt::check_hresult(lock->GetDataPointer(&size, &data));
        return Upload(width, height, data, stride);
    }

    CompositionDrawingSurface Renderer::Upload(uint32_t width, uint32_t height, void const* pixels, uint32_t stride)
    {
        auto surface = MakeSurface(m_graphics->composition, width, height);
        ++m_created;
        if (!surface || !Fill(*m_graphics, surface, width, height, pixels, stride))
        {
            Lose();
        }
        return surface;
    }

    bool IsLoss(HRESULT result)
    {
        return result == DXGI_ERROR_DEVICE_REMOVED || result == DXGI_ERROR_DEVICE_RESET || result == D2DERR_RECREATE_TARGET;
    }

    CompositionDrawingSurface MakeSurface(
        CompositionGraphicsDevice const& device, uint32_t width, uint32_t height, winrt::GraphicsDirectX::DirectXPixelFormat format)
    {
        try
        {
            return device.CreateDrawingSurface({ float(width), float(height) }, format, winrt::GraphicsDirectX::DirectXAlphaMode::Premultiplied);
        }
        catch (winrt::hresult_error const& failed)
        {
            if (IsLoss(failed.code()))
            {
                return nullptr;
            }
            throw;
        }
    }

    bool Fill(Graphics const& graphics, CompositionDrawingSurface const& surface, uint32_t width, uint32_t height, void const* pixels,
        uint32_t stride)
    {
        if (!graphics.d3d)
        {
            return false;
        }
        auto interop = surface.as<winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop>();
        winrt::com_ptr<IDXGISurface> target;
        POINT offset{};
        HRESULT began = interop->BeginDraw(nullptr, __uuidof(IDXGISurface), target.put_void(), &offset);
        if (IsLoss(began))
        {
            return false;
        }
        winrt::check_hresult(began);
        winrt::com_ptr<ID3D11DeviceContext> context;
        graphics.d3d->GetImmediateContext(context.put());
        D3D11_BOX area{ UINT(offset.x), UINT(offset.y), 0, UINT(offset.x) + width, UINT(offset.y) + height, 1 };
        context->UpdateSubresource(target.as<ID3D11Resource>().get(), 0, &area, pixels, stride, 0);
        HRESULT ended = interop->EndDraw();
        if (IsLoss(ended))
        {
            return false;
        }
        winrt::check_hresult(ended);
        return true;
    }

    std::string Renderer::Dump() const
    {
        std::unordered_map<void*, LoomId> owners;
        for (auto const& [id, node] : m_nodes)
        {
            if (node.visual)
            {
                owners[Identity(node.visual)] = id;
            }
            if (node.scroller && node.scroller->Shown())
            {
                owners[Identity(node.scroller->Shown()->Root())] = 0;
            }
        }
        std::string out;
        for (auto const& visual : m_root.Children())
        {
            Dump(visual, 0, owners, out);
        }
        return out;
    }

    void Renderer::Dump(Visual const& visual, int depth, std::unordered_map<void*, LoomId> const& owners, std::string& out) const
    {
        auto owner = owners.find(Identity(visual));
        if (owner != owners.end() && owner->second == 0)
        {
            return;
        }
        std::string line(size_t(depth) * 2, ' ');
        auto layer = visual.try_as<LayerVisual>();
        auto sprite = visual.try_as<SpriteVisual>();
        auto shape = visual.try_as<ShapeVisual>();
        line += layer ? "layer" : sprite ? "sprite" : shape ? "shape" : "container";
        if (owner != owners.end())
        {
            line += " #" + std::to_string(owner->second);
        }
        char text[512];
        auto offset = visual.Offset();
        auto size = visual.Size();
        auto relative = visual.RelativeSizeAdjustment();
        std::snprintf(text, sizeof text, " at %g,%g size %g,%g", offset.x, offset.y, size.x, size.y);
        line += text;
        if (relative.x != 0 || relative.y != 0)
        {
            std::snprintf(text, sizeof text, " relative %g,%g", relative.x, relative.y);
            line += text;
        }
        if (visual.RelativeOffsetAdjustment().x != 0)
        {
            line += " from the right";
        }
        if (visual.Opacity() != 1)
        {
            std::snprintf(text, sizeof text, " opacity %g", visual.Opacity());
            line += text;
        }
        auto m = visual.TransformMatrix();
        if (m != float4x4::identity())
        {
            std::snprintf(text, sizeof text, " matrix %g %g %g %g %g %g %g %g %g %g %g %g %g %g %g %g", m.m11, m.m12, m.m13, m.m14, m.m21,
                m.m22, m.m23, m.m24, m.m31, m.m32, m.m33, m.m34, m.m41, m.m42, m.m43, m.m44);
            line += text;
        }
        if (visual.BackfaceVisibility() != CompositionBackfaceVisibility::Inherit)
        {
            line += " hides back";
        }
        if (visual.BorderMode() != CompositionBorderMode::Inherit)
        {
            line += " soft";
        }
        if (auto clip = visual.Clip())
        {
            line += " clip=" + NameOf(clip);
        }
        if (sprite)
        {
            if (auto brush = sprite.Brush())
            {
                line += " brush=" + NameOf(brush);
            }
            if (auto shadow = sprite.Shadow())
            {
                line += " shadow=" + NameOf(shadow);
            }
        }
        if (shape)
        {
            line += " shapes=" + NameOf(shape);
        }
        if (layer)
        {
            if (auto effect = layer.Effect())
            {
                line += " effect=" + NameOf(effect);
            }
        }
        if (owner != owners.end())
        {
            auto node = m_nodes.find(owner->second);
            if (node != m_nodes.end() && node->second.moving)
            {
                for (auto const& play : node->second.moving->plays)
                {
                    line += " [" + play + "]";
                }
            }
            if (node != m_nodes.end() && node->second.scroller)
            {
                line += node->second.scroller->Describe();
            }
            if (node != m_nodes.end() && node->second.pin)
            {
                std::snprintf(text, sizeof text, " sticks to #%llu from %g to %g", node->second.sticks_to, node->second.stuck.x,
                    node->second.stuck.y);
                line += text;
            }
        }
        line += '\n';
        out += line;
        if (auto container = visual.try_as<ContainerVisual>())
        {
            for (auto const& child : container.Children())
            {
                Dump(child, depth + 1, owners, out);
            }
        }
    }

    std::shared_ptr<Graphics> Graphics::Create(Compositor const& compositor, bool removable)
    {
        auto graphics = std::make_shared<Graphics>();
        graphics->removable = removable;
        winrt::check_hresult(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, graphics->factory.put()));
        graphics->imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
        graphics->Devices();
        auto interop = compositor.as<winrt::UICompositionInterop::ICompositorInterop>();
#ifdef WINUI3
        ICompositionGraphicsDevice device{ nullptr };
        winrt::check_hresult(interop->CreateGraphicsDevice(graphics->device.get(), &device));
        graphics->composition = device.as<CompositionGraphicsDevice>();
#else
        winrt::check_hresult(interop->CreateGraphicsDevice(graphics->device.get(),
            reinterpret_cast<winrt::UICompositionInterop::ICompositionGraphicsDevice**>(winrt::put_abi(graphics->composition))));
#endif
        return graphics;
    }

    Graphics::~Graphics()
    {
        if (auto four = d3d ? d3d.try_as<ID3D11Device4>() : nullptr; four && cookie)
        {
            four->UnregisterDeviceRemoved(cookie);
        }
    }

    void Graphics::Devices()
    {
        if (auto four = d3d ? d3d.try_as<ID3D11Device4>() : nullptr; four && cookie)
        {
            four->UnregisterDeviceRemoved(cookie);
        }
        cookie = 0;
        device = nullptr;
        d3d = nullptr;
        queue = nullptr;
        d3d12 = nullptr;
        fails = false;
        if (removable)
        {
            winrt::com_ptr<ID3D12Device> twelve;
            winrt::check_hresult(D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(twelve.put())));
            D3D12_COMMAND_QUEUE_DESC description{};
            description.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
            winrt::com_ptr<ID3D12CommandQueue> commands;
            winrt::check_hresult(twelve->CreateCommandQueue(&description, IID_PPV_ARGS(commands.put())));
            IUnknown* queues[] = { commands.get() };
            winrt::check_hresult(
                D3D11On12CreateDevice(twelve.get(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, queues, 1, 0, d3d.put(), nullptr, nullptr));
            d3d12 = twelve;
            queue = commands;
            removable = false;
        }
        else
        {
            auto create = [&](D3D_DRIVER_TYPE type) {
                return D3D11CreateDevice(
                    nullptr, type, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, d3d.put(), nullptr, nullptr);
            };
            bool first = !composition;
            auto created = create(D3D_DRIVER_TYPE_HARDWARE);
            if (FAILED(created) && first)
            {
                created = create(D3D_DRIVER_TYPE_WARP);
            }
            winrt::check_hresult(created);
        }
        winrt::check_hresult(factory->CreateDevice(d3d.as<IDXGIDevice>().get(), device.put()));
        if (auto four = d3d.try_as<ID3D11Device4>())
        {
            four->RegisterDeviceRemovedEvent(removed.get(), &cookie);
        }
    }

    bool Graphics::Lost() const
    {
        return fails || !d3d || d3d->GetDeviceRemovedReason() != S_OK;
    }

    void Graphics::Lose()
    {
        if (!Lost())
        {
            fails = true;
            SetEvent(removed.get());
        }
    }

    bool Graphics::Replace()
    {
        try
        {
            Devices();
            auto interop = composition.as<winrt::UICompositionInterop::ICompositionGraphicsDeviceInterop>();
            winrt::check_hresult(interop->SetRenderingDevice(device.get()));
            return true;
        }
        catch (...)
        {
            d3d = nullptr;
            return false;
        }
    }

    void Graphics::Remove()
    {
        if (auto twelve = d3d12.try_as<ID3D12Device5>())
        {
            twelve->RemoveDevice();
        }
    }
}
