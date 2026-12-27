#include "RendererParts.h"

#include <algorithm>

namespace loom
{
    using namespace winrt::UIComposition;

    namespace
    {
        constexpr uint32_t Flipped = 0x80000000u;
        constexpr uint32_t Restacked = 0x40000000u;
        constexpr uint32_t LookBits = BoxBits | (1u << LOOM_PROPERTY_FOREGROUND) | (1u << LOOM_PROPERTY_SHADOW) | (1u << LOOM_PROPERTY_STROKE);
        constexpr double RowInset = 1;
        constexpr double RowSlack = 0.5;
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
}
