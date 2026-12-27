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
}
