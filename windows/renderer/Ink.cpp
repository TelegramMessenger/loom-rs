#include "RendererParts.h"

#include <algorithm>
#include <cmath>

namespace loom
{
    using namespace winrt::UIComposition;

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
        ++m_window.m_created;
        shapes.Offset({ float(-pad), float(-pad), 0 });
        shapes.Size({ float(width + 2 * pad), float(height + 2 * pad) });
        auto geometry = PathGeometry(GeometryOf(m_factory, path));
        auto add = [&](CompositionGeometry const& from) {
            auto shape = m_compositor.CreateSpriteShape(from);
            ++m_window.m_created;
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
                filling.FillBrush(m_window.TakeColor(node.taken, path.fill));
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
                line.StrokeBrush(m_window.TakeColor(node.taken, path.line));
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
        m_window.Name(node.taken, shapes, "path " + Describe(path));
        return shapes;
    }

    SpriteVisual Renderer::DrawPath(Node& node, PathLook const& path, double width, double height, double& pad)
    {
        if ((path.fill >> 24) == 0 && !path.Stroked())
        {
            return nullptr;
        }
        auto margin = uint32_t(std::ceil(PathPad(path) * m_window.m_scale)) + 1;
        pad = margin / m_window.m_scale;
        auto pw = uint32_t(std::max(0l, std::lround(width * m_window.m_scale))) + 2 * margin;
        auto ph = uint32_t(std::max(0l, std::lround(height * m_window.m_scale))) + 2 * margin;
        std::string key = "P" + Describe(path);
        Put(key, pw);
        Put(key, ph);
        CompositionBrush brush{ nullptr };
        if (auto* found = m_window.Find(node.taken, key))
        {
            brush = found->brush;
        }
        else
        {
            auto surface = m_window.DrawSoftware(pw, ph, [&](ID2D1RenderTarget* target, ID2D1SolidColorBrush*) {
                target->SetTransform(D2D1::Matrix3x2F::Translation(float(pad), float(pad)) * D2D1::Matrix3x2F::Scale(float(m_window.m_scale), float(m_window.m_scale)));
                loom::DrawPath(target, m_factory, path);
            });
            auto source = m_compositor.CreateSurfaceBrush(surface);
            source.Stretch(CompositionStretch::Fill);
            source.BitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor);
            ++m_window.m_created;
            auto& shared = m_window.Keep(node.taken, key, source, "path " + Describe(path));
            shared.surface = surface;
            ++m_window.m_surfaces;
            brush = source;
        }
        auto sprite = m_compositor.CreateSpriteVisual();
        ++m_window.m_created;
        sprite.Offset({ float(-pad), float(-pad), 0 });
        sprite.Size({ float(pw / m_window.m_scale), float(ph / m_window.m_scale) });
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
        ++m_window.m_created;
        clip.Offset({ float(at.x), float(at.y) });
        m_window.Name(node.taken, clip, "clip " + Describe(box));
        visual.Clip(clip);
    }

    void Renderer::UseTexts(Texts* texts, TextWay way)
    {
        m_texts = texts;
        m_text_way = way;
    }

    void Renderer::Titles(LoomEnvironment const& environment)
    {
        LoomFont font{ {}, 14, 400, 0 };
        for (size_t i = 0; i < environment.font_count; ++i)
        {
            if (std::string_view(environment.fonts[i].name.data, environment.fonts[i].name.size) == "body")
            {
                font = environment.fonts[i].font;
            }
        }
        if (m_texts && m_texts->TitlesIn(font))
        {
            Repaint();
        }
    }

    void Renderer::PaintText(Node& node, TextLook const& look)
    {
        if (!m_texts || m_window.m_lost)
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
        m_window.KeepSurface(node.taken, "T" + id, inked.surface, "text " + id);
        auto source = m_compositor.CreateSurfaceBrush(inked.surface);
        ++m_window.m_created;
        source.Stretch(CompositionStretch::Fill);
        CompositionBrush brush = source;
        if (coverage)
        {
            auto mask = m_compositor.CreateMaskBrush();
            ++m_window.m_created;
            if (node.moving && (node.plan.moving & (1u << LOOM_PROPERTY_FOREGROUND)))
            {
                node.moving->tint = OwnColor(node, look.Color(), "tint");
                mask.Source(node.moving->tint);
            }
            else
            {
                mask.Source(m_window.TakeColor(node.taken, look.Color()));
            }
            mask.Mask(source);
            brush = mask;
        }
        m_window.Keep(node.taken, "TB" + id, brush, "text brush " + id);
        if (auto sprite = AddSprite(node, brush))
        {
            sprite.RelativeSizeAdjustment({ 0, 0 });
            sprite.Size({ float(inked.width), float(inked.height) });
            sprite.Offset({ float(inked.x), float(inked.y), 0 });
        }
        Sprinkle(node, text, size, m_window.m_scale * ScaleOf(node.look.Transform()).x);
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
            auto dust = std::make_unique<Dust>(m_compositor, m_window.m_graphics->composition, at, scale, color);
            if (!dust->Draw())
            {
                m_window.Lose();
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

    void WindowRenderer::Lose()
    {
        m_lost = true;
        m_graphics->Lose();
    }

    std::shared_ptr<Title const> Renderer::TitleOf(std::string const& name, bool right_to_left)
    {
        auto title = std::make_shared<Title>();
        if (!m_texts || m_window.m_lost)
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
        double sx = m_window.m_scale * stretch.x;
        double sy = m_window.m_scale * stretch.y;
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
        auto surface = MakeSurface(m_window.m_graphics->composition, pw, ph, format);
        if (!surface)
        {
            m_window.Lose();
            return false;
        }
        ++m_window.m_created;
        auto interop = surface.as<winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop>();
        winrt::com_ptr<ID2D1DeviceContext> context;
        POINT offset{};
        HRESULT began = interop->BeginDraw(nullptr, __uuidof(ID2D1DeviceContext), context.put_void(), &offset);
        if (IsLoss(began))
        {
            m_window.Lose();
            return false;
        }
        winrt::check_hresult(began);
        context->PushAxisAlignedClip(D2D1::RectF(float(offset.x), float(offset.y), float(offset.x + pw), float(offset.y + ph)),
            D2D1_ANTIALIAS_MODE_ALIASED);
        context->Clear(D2D1::ColorF(0, 0.0f));
        context->SetTransform(
            D2D1::Matrix3x2F::Scale(float(sx), float(sy)) * D2D1::Matrix3x2F::Translation(float(offset.x - x0), float(offset.y - y0)));
        m_texts->Draw(context.get(), text, size, { 0, 0 }, coverage, m_window.m_images);
        context->PopAxisAlignedClip();
        HRESULT ended = interop->EndDraw();
        if (IsLoss(ended))
        {
            m_window.Lose();
            return false;
        }
        winrt::check_hresult(ended);
        inked = { surface, x0 / sx, y0 / sy, pw / sx, ph / sy };
        return true;
    }

    CompositionDrawingSurface WindowRenderer::DrawSoftware(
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

    CompositionDrawingSurface WindowRenderer::Upload(uint32_t width, uint32_t height, void const* pixels, uint32_t stride)
    {
        auto surface = MakeSurface(m_graphics->composition, width, height);
        ++m_created;
        if (!surface || !Fill(*m_graphics, surface, width, height, pixels, stride))
        {
            Lose();
        }
        return surface;
    }
}
