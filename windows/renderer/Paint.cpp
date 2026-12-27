#include "RendererParts.h"

#include "Effect.h"

#include <windows.graphics.interop.h>

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::Numerics::float2;

    namespace
    {
        float2 SizeOf(Box const& box)
        {
            return { float(box.width), float(box.height) };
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
        bool glyph = plan.holds == Holds::Image && m_window.m_glyph_names.contains(look.Image().name);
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
            if (auto brush = p.worn ? TakeMaterial(p.Material()) : nullptr)
            {
                node.sprite.Brush(brush);
                node.worn = node.sprite;
            }
            else
            {
                node.sprite.Brush(m_window.TakeColor(node.taken, p.color));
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
                if (m_window.m_glyph_names.contains(p.Image().name))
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
            if (m_window.m_paths == PathWay::Surface)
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
            ++m_window.m_created;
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
            m_window.Name(node.taken, shadow, text + name);
            Caster(node).Shadow(shadow);
        }
        if (box.clips)
        {
            auto clip = m_compositor.CreateGeometricClip(OuterGeometry(box));
            ++m_window.m_created;
            m_window.Name(node.taken, clip, "clip " + Describe(box));
            (node.inner ? node.inner : node.visual).Clip(clip);
        }
        if (node.form == 2)
        {
            auto effect = m_window.BlurBrush(p.blur);
            char text[64];
            std::snprintf(text, sizeof text, "blur %g", p.blur);
            m_window.Name(node.taken, effect, text);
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
        if (node.worn)
        {
            ReleaseMaterial(node.plan.Material());
            node.worn = nullptr;
        }
        node.sprite.Brush(nullptr);
        node.sprite.Shadow(nullptr);
        (node.inner ? node.inner : node.visual).Clip(nullptr);
        if (node.form == 2)
        {
            node.visual.as<LayerVisual>().Effect(nullptr);
        }
        m_window.Release(node.taken);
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
        ++m_window.m_created;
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
            ++m_window.m_created;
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
                ++m_window.m_created;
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
                float margin = float(1 / m_window.m_scale);
                shapes.RelativeSizeAdjustment({ 1, 1 });
                shapes.Offset({ -margin, -margin, 0 });
                shapes.Size({ 2 * margin, 2 * margin });
                ++m_window.m_created;
                AddDecoration(node, shapes);
            }
            auto sprite = m_compositor.CreateSpriteShape(geometry);
            ++m_window.m_created;
            sprite.Offset({ float(1 / m_window.m_scale), float(1 / m_window.m_scale) });
            shapes.Shapes().Append(sprite);
            return sprite;
        };
        auto cover = [&](CompositionBrush const& brush, bool under_ring = false) {
            auto sprite = AddSprite(node, brush);
            if (sprite && (box.Rounded() || (inside && !under_ring)))
            {
                sprite.Clip(m_compositor.CreateGeometricClip(under_ring ? outer : area()));
                ++m_window.m_created;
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
            m_window.m_created += 2;
            char text[48];
            std::snprintf(text, sizeof text, "clip %g around ", reach);
            m_window.Name(node.taken, clip, text + Describe(box));
            caster.Clip(clip);
            AddDecoration(node, caster);
        };
        auto worn = p.worn ? TakeMaterial(p.Material()) : nullptr;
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
                both.FillBrush(moves(LOOM_PROPERTY_BACKGROUND) ? (moving->fill = OwnColor(node, box.background, "fill")) : m_window.TakeColor(node.taken, box.background));
            }
            both.StrokeBrush(box.shaded ? TakeShade(node, p) : m_window.TakeColor(node.taken, box.line));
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
                shape(area()).FillBrush(m_window.TakeColor(node.taken, box.background));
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
                brush = m_window.TakeColor(node.taken, box.line);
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
        ++m_window.m_created;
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
        shape.FillBrush(m_window.TakeColor(node.taken, 0xffffffffu));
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
            ++m_window.m_created;
        }
        auto mask = m_compositor.CreateSurfaceBrush(surface);
        m_window.m_created += 4;
        m_window.Name(node.taken, mask, "shape mask " + Describe(box));
        return mask;
    }

    CompositionColorBrush Renderer::OwnColor(Node& node, LoomColor color, char const* role)
    {
        auto brush = m_compositor.CreateColorBrush(ToColor(color));
        ++m_window.m_created;
        char text[48];
        std::snprintf(text, sizeof text, "own %s %08x", role, color);
        m_window.Name(node.taken, brush, text);
        return brush;
    }

    CompositionGeometry Renderer::OuterGeometry(Box const& box)
    {
        ++m_window.m_created;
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
        --m_window.m_created;
        return PathGeometry(OuterPath(m_factory, box));
    }

    CompositionGeometry Renderer::PathGeometry(winrt::com_ptr<ID2D1PathGeometry> const& path)
    {
        ++m_window.m_created;
        return m_compositor.CreatePathGeometry(PathOf(path));
    }

    CompositionPath Renderer::PathOf(winrt::com_ptr<ID2D1PathGeometry> const& path)
    {
        ++m_window.m_created;
        return CompositionPath{ winrt::make<GeometrySource>(path) };
    }

    CompositionEffectBrush WindowRenderer::BlurBrush(double blur)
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

    void WindowRenderer::Name(Taken& taken, winrt::Windows::Foundation::IInspectable const& object, std::string name)
    {
        auto identity = Identity(object);
        m_names[identity] = std::move(name);
        taken.named.push_back(identity);
    }

    void WindowRenderer::Unname(Taken& taken, winrt::Windows::Foundation::IInspectable const& object)
    {
        auto identity = Identity(object);
        m_names.erase(identity);
        std::erase(taken.named, identity);
    }

    std::string WindowRenderer::NameOf(winrt::Windows::Foundation::IInspectable const& object) const
    {
        if (!object)
        {
            return "none";
        }
        auto found = m_names.find(Identity(object));
        return found == m_names.end() ? "?" : found->second;
    }
}
