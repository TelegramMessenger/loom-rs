#include "RendererParts.h"

#include <cstdio>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::Numerics::float4x4;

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
            line += " clip=" + m_window.NameOf(clip);
        }
        if (sprite)
        {
            if (auto brush = sprite.Brush())
            {
                line += " brush=" + m_window.NameOf(brush);
            }
            if (auto shadow = sprite.Shadow())
            {
                line += " shadow=" + m_window.NameOf(shadow);
            }
        }
        if (shape)
        {
            line += " shapes=" + m_window.NameOf(shape);
        }
        if (layer)
        {
            if (auto effect = layer.Effect())
            {
                line += " effect=" + m_window.NameOf(effect);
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
}
