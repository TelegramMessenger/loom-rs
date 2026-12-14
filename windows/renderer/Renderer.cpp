#include "Renderer.h"

#include <windows.graphics.interop.h>

#include <algorithm>
#include <cmath>
#include <limits>

namespace loom
{
    using namespace winrt::UIComposition;

    namespace
    {
        constexpr size_t New = std::numeric_limits<size_t>::max();

        winrt::Windows::UI::Color ToColor(LoomColor color)
        {
            return { uint8_t(color >> 24), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) };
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

        double Clamp(Box const& box, int corner)
        {
            return std::clamp(box.corners[corner], 0.0, std::max(0.0, std::min(box.width, box.height) / 2));
        }

        winrt::Windows::Foundation::Numerics::float2 SizeOf(Box const& box)
        {
            return { float(box.width), float(box.height) };
        }
    }

    Renderer::Renderer(Compositor const& compositor, ContainerVisual const& root, double scale, BoxWay way, std::shared_ptr<Graphics> graphics) :
        m_compositor(compositor), m_root(root), m_scale(scale), m_way(way), m_graphics(std::move(graphics)), m_factory(m_graphics->factory.get())
    {
    }

    Renderer::~Renderer()
    {
        try
        {
            Clear();
        }
        catch (...)
        {
        }
    }

    size_t Renderer::VisualCount() const
    {
        return m_nodes.size();
    }

    size_t Renderer::BrushCount() const
    {
        return m_brushes.size();
    }

    size_t Renderer::SurfaceCount() const
    {
        return m_looks.size();
    }

    size_t Renderer::CreatedCount() const
    {
        return m_created;
    }

    void Renderer::Clear()
    {
        auto top = m_nodes.find(m_top);
        if (top != m_nodes.end())
        {
            m_root.Children().Remove(top->second.visual);
        }
        m_top = 0;
        m_nodes.clear();
        m_brushes.clear();
        m_looks.clear();
    }

    void Renderer::Apply(LoomUpdate const& update)
    {
        for (size_t k = 0; k < update.change_count; ++k)
        {
            auto const& change = update.changes[k];
            auto const& item = update.items[change.index];
            if (change.what & LOOM_CHANGE_ADDED)
            {
                auto& node = Add(item);
                Place(item, node);
                Paint(item, node);
                continue;
            }
            auto found = m_nodes.find(item.id);
            if (found == m_nodes.end())
            {
                continue;
            }
            if (change.what & LOOM_CHANGE_FRAME)
            {
                Place(item, found->second);
            }
            if (change.what & (LOOM_CHANGE_STYLE | LOOM_CHANGE_FRAME))
            {
                Paint(item, found->second);
            }
        }
        for (size_t k = 0; k < update.change_count; ++k)
        {
            auto const& change = update.changes[k];
            if (change.what & (LOOM_CHANGE_ADDED | LOOM_CHANGE_CHILDREN))
            {
                auto found = m_nodes.find(update.items[change.index].id);
                if (found != m_nodes.end())
                {
                    Order(update, change.index, found->second);
                }
            }
        }
        for (size_t k = 0; k < update.removed_count; ++k)
        {
            Erase(update.removed[k]);
        }
    }

    Renderer::Node& Renderer::Add(LoomItem const& item)
    {
        auto& node = m_nodes[item.id];
        if (!node.visual)
        {
            node.visual = m_compositor.CreateSpriteVisual();
            ++m_created;
        }
        if (item.parent == LOOM_NO_INDEX && m_top != item.id)
        {
            auto old = m_nodes.find(m_top);
            if (old != m_nodes.end())
            {
                m_root.Children().Remove(old->second.visual);
            }
            node.visual.BorderMode(CompositionBorderMode::Soft);
            m_root.Children().InsertAtTop(node.visual);
            m_top = item.id;
        }
        return node;
    }

    void Renderer::Place(LoomItem const& item, Node& node)
    {
        auto const& frame = item.frame;
        node.visual.Offset({ float(frame.x), float(frame.y), 0.0f });
        node.visual.Size({ float(frame.width), float(frame.height) });
    }

    void Renderer::Paint(LoomItem const& item, Node& node)
    {
        auto box = BoxOf(item);
        if (!node.decorated && box.Plain())
        {
            node.box = box;
            if (box.background == node.fill)
            {
                return;
            }
            Release(node.fill);
            node.fill = box.background;
            node.visual.Brush(node.fill ? Take(node.fill) : nullptr);
            return;
        }
        if (node.decorated && SameLook(box, node.box))
        {
            return;
        }
        Decorate(node, box);
    }

    void Renderer::Decorate(Node& node, Box const& box)
    {
        Undecorate(node);
        node.box = box;
        if (box.Plain())
        {
            node.fill = box.background;
            if (node.fill)
            {
                node.visual.Brush(Take(node.fill));
            }
            return;
        }
        node.decorated = true;
        switch (m_way)
        {
        case BoxWay::Layers:
            DecorateLayers(node, box);
            break;
        case BoxWay::Shape:
            DecorateShape(node, box);
            break;
        case BoxWay::Surface:
            DecorateSurface(node, box);
            break;
        }
        if (box.clips)
        {
            node.visual.Clip(m_compositor.CreateGeometricClip(OuterGeometry(box)));
            ++m_created;
        }
    }

    void Renderer::Undecorate(Node& node)
    {
        if (!node.decorations.empty())
        {
            auto children = node.visual.Children();
            for (auto const& decoration : node.decorations)
            {
                children.Remove(decoration);
            }
            node.decorations.clear();
            node.under = nullptr;
        }
        if (node.decorated && node.box.clips)
        {
            node.visual.Clip(nullptr);
        }
        if ((!node.decorated && node.fill) || node.look)
        {
            node.visual.Brush(nullptr);
        }
        node.decorated = false;
        Release(node);
    }

    void Renderer::AddDecoration(Node& node, Visual const& visual)
    {
        auto children = node.visual.Children();
        if (node.under)
        {
            children.InsertAbove(visual, node.under);
        }
        else
        {
            children.InsertAtBottom(visual);
        }
        node.under = visual;
        node.decorations.push_back(visual);
    }

    void Renderer::DecorateLayers(Node& node, Box const& box)
    {
        if (box.background)
        {
            auto sprite = m_compositor.CreateSpriteVisual();
            sprite.Size(SizeOf(box));
            node.fill = box.background;
            sprite.Brush(Take(node.fill));
            ++m_created;
            if (box.Rounded())
            {
                sprite.Clip(m_compositor.CreateGeometricClip(OuterGeometry(box)));
                ++m_created;
            }
            AddDecoration(node, sprite);
        }
        if (box.Bordered())
        {
            auto shapes = m_compositor.CreateShapeVisual();
            shapes.Size(SizeOf(box));
            auto shape = m_compositor.CreateSpriteShape();
            m_created += 2;
            node.line = box.line;
            if (box.UniformBorder())
            {
                shape.Geometry(InsetGeometry(box, box.border[0] / 2));
                shape.StrokeBrush(Take(node.line));
                shape.StrokeThickness(float(box.border[0]));
            shape.StrokeMiterLimit(10);
                shape.StrokeMiterLimit(10);
            }
            else
            {
                shape.Geometry(PathGeometry(RingPath(m_factory, box)));
                shape.FillBrush(Take(node.line));
            }
            shapes.Shapes().Append(shape);
            AddDecoration(node, shapes);
        }
    }

    void Renderer::DecorateShape(Node& node, Box const& box)
    {
        auto shapes = m_compositor.CreateShapeVisual();
        shapes.Size(SizeOf(box));
        ++m_created;
        bool bordered = box.Bordered();
        bool together = bordered && box.UniformBorder() && ((box.line >> 24) == 255 || !box.background);
        if (together)
        {
            auto shape = m_compositor.CreateSpriteShape();
            ++m_created;
            shape.Geometry(InsetGeometry(box, box.border[0] / 2));
            if (box.background)
            {
                node.fill = box.background;
                shape.FillBrush(Take(node.fill));
            }
            node.line = box.line;
            shape.StrokeBrush(Take(node.line));
            shape.StrokeThickness(float(box.border[0]));
            shape.StrokeMiterLimit(10);
            shapes.Shapes().Append(shape);
        }
        else
        {
            if (box.background)
            {
                auto shape = m_compositor.CreateSpriteShape();
                ++m_created;
                shape.Geometry(OuterGeometry(box));
                node.fill = box.background;
                shape.FillBrush(Take(node.fill));
                shapes.Shapes().Append(shape);
            }
            if (bordered)
            {
                auto shape = m_compositor.CreateSpriteShape();
                ++m_created;
                node.line = box.line;
                if (box.UniformBorder())
                {
                    shape.Geometry(InsetGeometry(box, box.border[0] / 2));
                    shape.StrokeBrush(Take(node.line));
                    shape.StrokeThickness(float(box.border[0]));
            shape.StrokeMiterLimit(10);
                shape.StrokeMiterLimit(10);
                }
                else
                {
                    shape.Geometry(PathGeometry(RingPath(m_factory, box)));
                    shape.FillBrush(Take(node.line));
                }
                shapes.Shapes().Append(shape);
            }
        }
        AddDecoration(node, shapes);
    }

    void Renderer::DecorateSurface(Node& node, Box const& box)
    {
        if ((!box.background && !box.Bordered()) || std::lround(box.width * m_scale) <= 0 || std::lround(box.height * m_scale) <= 0)
        {
            return;
        }
        node.look = TakeLook(box);
        node.visual.Brush(m_looks.at(node.look).brush);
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

    CompositionGeometry Renderer::InsetGeometry(Box const& box, double inset)
    {
        if (box.UniformCorners())
        {
            ++m_created;
            auto rounded = m_compositor.CreateRoundedRectangleGeometry();
            rounded.Offset({ float(inset), float(inset) });
            rounded.Size({ float(std::max(0.0, box.width - 2 * inset)), float(std::max(0.0, box.height - 2 * inset)) });
            float radius = float(std::max(0.0, Clamp(box, 0) - inset));
            rounded.CornerRadius({ radius, radius });
            return rounded;
        }
        return PathGeometry(InsetPath(m_factory, box, inset));
    }

    CompositionGeometry Renderer::PathGeometry(winrt::com_ptr<ID2D1PathGeometry> const& path)
    {
        m_created += 2;
        CompositionPath shape{ winrt::make<GeometrySource>(path) };
        return m_compositor.CreatePathGeometry(shape);
    }

    size_t Renderer::TakeLook(Box const& box)
    {
        Box look = box;
        look.clips = false;
        for (int i = 0; i < 4; ++i)
        {
            look.corners[i] = Clamp(box, i);
        }
        auto pixels = [&](double a, double b, double c) { return uint32_t(std::ceil(std::max({ a, b, c }) * m_scale)) + 1; };
        uint32_t left = pixels(look.corners[0], look.corners[3], look.border[0]);
        uint32_t top = pixels(look.corners[0], look.corners[1], look.border[1]);
        uint32_t right = pixels(look.corners[1], look.corners[2], look.border[2]);
        uint32_t bottom = pixels(look.corners[3], look.corners[2], look.border[3]);
        uint32_t most = uint32_t(std::ceil(2 * *std::max_element(look.corners, look.corners + 4) * m_scale)) + 1;
        auto fit = [&](uint32_t& start, uint32_t& end, double side) {
            uint32_t whole = uint32_t(std::lround(side * m_scale));
            if (start + end + 1 > whole)
            {
                start = whole / 2;
                end = whole - start;
                return whole;
            }
            return std::max(start + end + 1, most);
        };
        uint32_t width = fit(left, right, box.width);
        uint32_t height = fit(top, bottom, box.height);
        look.width = width / m_scale;
        look.height = height / m_scale;

        for (auto& [id, shared] : m_looks)
        {
            if (SameLook(shared.box, look))
            {
                ++shared.users;
                return id;
            }
        }

        size_t id = m_nextLook++;
        auto& shared = m_looks[id];
        shared.box = look;
        shared.surface = m_graphics->composition.CreateDrawingSurface({ float(width), float(height) },
            winrt::GraphicsDirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, winrt::GraphicsDirectX::DirectXAlphaMode::Premultiplied);
        DrawLook(shared, width, height);
        auto source = m_compositor.CreateSurfaceBrush(shared.surface);
        source.Stretch(CompositionStretch::Fill);
        source.BitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor);
        shared.brush = m_compositor.CreateNineGridBrush();
        shared.brush.Source(source);
        shared.brush.SetInsets(float(left), float(top), float(right), float(bottom));
        shared.brush.SetInsetScales(float(1 / m_scale));
        m_created += 3;
        shared.users = 1;
        return id;
    }

    void Renderer::ReleaseLook(size_t look)
    {
        if (look == 0)
        {
            return;
        }
        auto found = m_looks.find(look);
        if (found != m_looks.end() && --found->second.users == 0)
        {
            m_looks.erase(found);
        }
    }

    void Renderer::DrawLook(Look& look, uint32_t width, uint32_t height)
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
        DrawBox(software.get(), m_factory, brush.get(), look.box);
        winrt::check_hresult(software->EndDraw());

        WICRect all{ 0, 0, int(width), int(height) };
        winrt::com_ptr<IWICBitmapLock> lock;
        winrt::check_hresult(pixels->Lock(&all, WICBitmapLockRead, lock.put()));
        UINT stride = 0;
        UINT size = 0;
        BYTE* data = nullptr;
        winrt::check_hresult(lock->GetStride(&stride));
        winrt::check_hresult(lock->GetDataPointer(&size, &data));

        auto interop = look.surface.as<winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop>();
        winrt::com_ptr<ID2D1DeviceContext> context;
        POINT offset{};
        winrt::check_hresult(interop->BeginDraw(nullptr, __uuidof(ID2D1DeviceContext), context.put_void(), &offset));
        winrt::com_ptr<ID2D1Bitmap> bitmap;
        auto format = D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED));
        HRESULT made = context->CreateBitmap(D2D1::SizeU(width, height), data, stride, format, bitmap.put());
        if (SUCCEEDED(made))
        {
            auto area = D2D1::RectF(float(offset.x), float(offset.y), float(offset.x + int(width)), float(offset.y + int(height)));
            context->PushAxisAlignedClip(area, D2D1_ANTIALIAS_MODE_ALIASED);
            context->Clear(D2D1::ColorF(0, 0.0f));
            context->PopAxisAlignedClip();
            context->DrawBitmap(bitmap.get(), area, 1.0f, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR);
        }
        winrt::check_hresult(interop->EndDraw());
        winrt::check_hresult(made);
    }

    std::shared_ptr<Graphics> Graphics::Create(Compositor const& compositor)
    {
        auto graphics = std::make_shared<Graphics>();
        winrt::check_hresult(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, graphics->factory.put()));
        graphics->imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
        winrt::com_ptr<ID3D11Device> d3d;
        winrt::check_hresult(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0,
            D3D11_SDK_VERSION, d3d.put(), nullptr, nullptr));
        winrt::check_hresult(graphics->factory->CreateDevice(d3d.as<IDXGIDevice>().get(), graphics->device.put()));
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

    void Renderer::Order(LoomUpdate const& update, uint32_t index, Node& node)
    {
        auto const* items = update.items;
        auto const id = items[index].id;
        m_wanted.clear();
        for (uint32_t j = index + 1; j < items[index].end; j = items[j].end)
        {
            m_wanted.push_back(items[j].id);
        }
        if (m_wanted == node.children)
        {
            return;
        }

        auto children = node.visual.Children();
        ++m_stamp;
        for (auto child : m_wanted)
        {
            auto found = m_nodes.find(child);
            if (found != m_nodes.end())
            {
                found->second.stamp = m_stamp;
            }
        }

        size_t kept = 0;
        for (auto child : node.children)
        {
            auto& other = m_nodes.at(child);
            if (other.parent != id)
            {
                continue;
            }
            if (other.stamp != m_stamp)
            {
                children.Remove(other.visual);
                other.parent = 0;
                continue;
            }
            other.place = kept++;
        }

        m_places.clear();
        for (auto child : m_wanted)
        {
            auto found = m_nodes.find(child);
            m_places.push_back(found != m_nodes.end() && found->second.parent == id ? found->second.place : New);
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

        Visual previous{ nullptr };
        for (size_t i = 0; i < m_wanted.size(); ++i)
        {
            auto found = m_nodes.find(m_wanted[i]);
            if (found == m_nodes.end())
            {
                continue;
            }
            auto& child = found->second;
            if (!m_kept[i])
            {
                if (child.parent == id)
                {
                    children.Remove(child.visual);
                }
                else if (child.parent != 0)
                {
                    Detach(m_wanted[i], child);
                }
                if (previous)
                {
                    children.InsertAbove(child.visual, previous);
                }
                else if (node.under)
                {
                    children.InsertAbove(child.visual, node.under);
                }
                else
                {
                    children.InsertAtBottom(child.visual);
                }
                child.parent = id;
            }
            previous = child.visual;
        }
        node.children.swap(m_wanted);
    }

    void Renderer::Detach(LoomId id, Node& node)
    {
        auto parent = m_nodes.find(node.parent);
        if (parent != m_nodes.end())
        {
            parent->second.visual.Children().Remove(node.visual);
            auto& siblings = parent->second.children;
            std::erase(siblings, id);
        }
        node.parent = 0;
    }

    void Renderer::Erase(LoomId id)
    {
        auto found = m_nodes.find(id);
        if (found == m_nodes.end())
        {
            return;
        }
        if (found->second.parent != 0)
        {
            Detach(id, found->second);
        }
        else if (id == m_top)
        {
            m_root.Children().Remove(found->second.visual);
            m_top = 0;
        }

        m_wanted.clear();
        m_wanted.push_back(id);
        while (!m_wanted.empty())
        {
            auto next = m_wanted.back();
            m_wanted.pop_back();
            auto node = m_nodes.find(next);
            if (node == m_nodes.end())
            {
                continue;
            }
            for (auto child : node->second.children)
            {
                auto other = m_nodes.find(child);
                if (other != m_nodes.end() && other->second.parent == next)
                {
                    m_wanted.push_back(child);
                }
            }
            Release(node->second);
            m_nodes.erase(node);
        }
    }

    void Renderer::Release(Node& node)
    {
        Release(node.fill);
        Release(node.line);
        ReleaseLook(node.look);
        node.fill = 0;
        node.line = 0;
        node.look = 0;
    }

    CompositionColorBrush Renderer::Take(LoomColor color)
    {
        auto& shared = m_brushes[color];
        if (!shared.brush)
        {
            shared.brush = m_compositor.CreateColorBrush(ToColor(color));
            ++m_created;
        }
        ++shared.users;
        return shared.brush;
    }

    void Renderer::Release(LoomColor color)
    {
        if (color == 0)
        {
            return;
        }
        auto found = m_brushes.find(color);
        if (found != m_brushes.end() && --found->second.users == 0)
        {
            m_brushes.erase(found);
        }
    }
}
