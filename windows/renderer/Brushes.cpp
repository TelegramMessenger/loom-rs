#include "RendererParts.h"

#include <cmath>
#include <cstdio>

namespace loom
{
    using namespace winrt::UIComposition;
    using winrt::Windows::Foundation::Numerics::float2;

    namespace
    {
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
    }

    CompositionColorBrush WindowRenderer::TakeColor(Taken& taken, LoomColor color)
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
        taken.colors.push_back(color);
        return shared.brush.as<CompositionColorBrush>();
    }

    void WindowRenderer::ReleaseColor(LoomColor color)
    {
        auto found = m_colors.find(color);
        if (found != m_colors.end() && --found->second.users == 0)
        {
            m_names.erase(found->second.identity);
            m_colors.erase(found);
        }
    }

    CompositionBrush Renderer::TakeMaterial(std::string const& name)
    {
        if (auto worn = m_worn.find(name); worn != m_worn.end())
        {
            ++worn->second.users;
            return worn->second.brush;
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
        ++m_window.m_created;
        auto* identity = Identity(brush);
        m_window.m_names[identity] = "material " + name + " " + found->second->Shape();
        m_worn[name] = { brush, identity, 1, found->second };
        return brush;
    }

    void Renderer::ReleaseMaterial(std::string const& name)
    {
        auto found = m_worn.find(name);
        if (found != m_worn.end() && --found->second.users == 0)
        {
            m_window.m_names.erase(found->second.identity);
            m_worn.erase(found);
        }
    }

    void Renderer::Materials(MaterialTable materials)
    {
        m_materials = std::move(materials);
        bool swapped = false;
        for (auto& [name, worn] : m_worn)
        {
            auto found = m_materials.find(name);
            if (found == m_materials.end() || found->second == worn.material)
            {
                continue;
            }
            auto const& material = *found->second;
            if (material.Shape() == worn.material->Shape())
            {
                material.Recolor(worn.brush);
            }
            else
            {
                auto brush = material.Make(m_compositor);
                if (!brush)
                {
                    continue;
                }
                ++m_window.m_created;
                m_window.m_names.erase(worn.identity);
                worn.brush = brush;
                worn.identity = Identity(brush);
                m_window.m_names[worn.identity] = "material " + name + " " + material.Shape();
                swapped = true;
            }
            worn.material = found->second;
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
                    node.worn.Brush(m_worn.at(node.plan.Material()).brush);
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

    WindowRenderer::Shared* WindowRenderer::Find(Taken& taken, std::string const& key)
    {
        auto found = m_shared.find(key);
        if (found == m_shared.end())
        {
            return nullptr;
        }
        ++found->second.users;
        taken.keys.push_back(key);
        return &found->second;
    }

    WindowRenderer::Shared& WindowRenderer::Keep(Taken& taken, std::string const& key, CompositionBrush const& brush, std::string name)
    {
        auto& shared = m_shared[key];
        shared.brush = brush;
        shared.identity = Identity(brush);
        shared.users = 1;
        m_names[shared.identity] = std::move(name);
        taken.keys.push_back(key);
        return shared;
    }

    void WindowRenderer::KeepSurface(Taken& taken, std::string const& key, CompositionDrawingSurface const& surface, std::string name)
    {
        auto& shared = m_shared[key];
        shared.surface = surface;
        shared.identity = Identity(surface);
        shared.users = 1;
        m_names[shared.identity] = std::move(name);
        taken.keys.push_back(key);
        ++m_surfaces;
    }

    void WindowRenderer::Release(std::string const& key)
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

    void WindowRenderer::Release(Taken& taken)
    {
        for (auto* identity : taken.named)
        {
            m_names.erase(identity);
        }
        taken.named.clear();
        for (auto const& key : taken.keys)
        {
            Release(key);
        }
        taken.keys.clear();
        for (auto color : taken.colors)
        {
            ReleaseColor(color);
        }
        taken.colors.clear();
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
        if (auto* shared = own ? nullptr : m_window.Find(node.taken, key))
        {
            return shared->brush;
        }
        auto name = Describe(gradient, width, height);
        if (plan.fill == 2)
        {
            auto pw = std::lround(width * m_window.m_scale);
            auto ph = std::lround(height * m_window.m_scale);
            if (pw <= 0 || ph <= 0)
            {
                return nullptr;
            }
            std::vector<uint32_t> pixels(size_t(pw) * size_t(ph));
            DrawConic(gradient, uint32_t(pw), uint32_t(ph), pixels.data());
            auto surface = m_window.Upload(uint32_t(pw), uint32_t(ph), pixels.data(), uint32_t(pw) * 4);
            auto brush = m_compositor.CreateSurfaceBrush(surface);
            brush.Stretch(CompositionStretch::Fill);
            brush.BitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor);
            ++m_window.m_created;
            auto& shared = m_window.Keep(node.taken, key, brush, "conic " + name);
            shared.surface = surface;
            ++m_window.m_surfaces;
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
            ++m_window.m_created;
        }
        ++m_window.m_created;
        if (own)
        {
            node.moving->gradient = brush;
            m_window.Name(node.taken, brush, "own gradient " + name);
            return brush;
        }
        m_window.Keep(node.taken, key, brush, "gradient " + name);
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
        if (auto* shared = own ? nullptr : m_window.Find(node.taken, key))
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
            ++m_window.m_created;
        }
        ++m_window.m_created;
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
            m_window.Name(node.taken, brush, std::string("own ") + name);
            return brush;
        }
        m_window.Keep(node.taken, key, brush, name);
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
        if (auto* shared = m_window.Find(node.taken, surfaceKey))
        {
            surface = shared->surface;
        }
        else if (auto* drawn = m_window.Find(node.taken, glyphKey))
        {
            surface = drawn->surface;
            glyph = true;
        }
        else
        {
            auto bitmap = m_window.m_images ? m_window.m_images(image.name) : nullptr;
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
                m_window.m_glyph_names.insert(image.name);
                m_window.KeepSurface(node.taken, glyphKey, surface, "glyph " + image.name);
                glyph = true;
            }
            else
            {
                if (bitmap->width == 0 || bitmap->height == 0)
                {
                    return nullptr;
                }
                surface = m_window.Upload(bitmap->width, bitmap->height, bitmap->pixels.data(), bitmap->width * 4);
                m_window.KeepSurface(node.taken, surfaceKey, surface, "image " + image.name);
            }
        }
        LoomColor tint = glyph && image.tint == 0 ? m_glyph_color : image.tint;
        std::string key = "I" + std::to_string(image.fit) + " " + (glyph ? glyphKey : image.name);
        CompositionBrush brush{ nullptr };
        if (auto* shared = m_window.Find(node.taken, key))
        {
            brush = shared->brush;
        }
        else
        {
            auto source = m_compositor.CreateSurfaceBrush(surface);
            ++m_window.m_created;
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
            m_window.Keep(node.taken, key, source, "image " + Describe(untinted));
            brush = source;
        }
        if (node.moving && (node.plan.moving & (1u << LOOM_PROPERTY_FOREGROUND)))
        {
            auto masked = m_compositor.CreateMaskBrush();
            ++m_window.m_created;
            node.moving->tint = OwnColor(node, image.tint, "tint");
            masked.Source(node.moving->tint);
            masked.Mask(brush);
            m_window.Name(node.taken, masked, "moving tint " + key);
            return masked;
        }
        if ((tint >> 24) == 0 && !glyph)
        {
            return brush;
        }
        char named[16];
        std::snprintf(named, sizeof named, "T%08x ", tint);
        std::string tinted = named + key;
        if (auto* shared = m_window.Find(node.taken, tinted))
        {
            return shared->brush;
        }
        auto masked = m_compositor.CreateMaskBrush();
        masked.Source(m_window.TakeColor(node.taken, tint));
        masked.Mask(brush);
        ++m_window.m_created;
        m_window.Keep(node.taken, tinted, masked, "tinted " + Describe(image));
        return masked;
    }

    CompositionDrawingSurface Renderer::DrawGlyph(Bitmap const& glyph, LoomColor color, double shown)
    {
        if (!m_texts || m_window.m_lost || !(glyph.size > 0))
        {
            return nullptr;
        }
        auto const& text = m_texts->Glyph(glyph.glyph, glyph.family, glyph.size, color);
        double box = text.bounds.width;
        double side = std::ceil((shown > 0 ? shown : glyph.size) * m_window.m_scale);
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
}
