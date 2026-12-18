#include "Dust.h"

#include <dxgi.h>

#include <algorithm>
#include <cmath>
#include <random>

namespace loom
{
    namespace
    {
        struct Dot
        {
            int8_t x;
            int8_t y;
            uint8_t alpha;
        };

        using Pattern = std::vector<Dot>;

        constexpr uint8_t SOLID = 0;

        void Cross(Pattern& p, int d, uint8_t alpha)
        {
            p.push_back({ int8_t(-d), 0, alpha });
            p.push_back({ int8_t(d), 0, alpha });
            p.push_back({ 0, int8_t(-d), alpha });
            p.push_back({ 0, int8_t(d), alpha });
        }

        void Corners(Pattern& p, int d, uint8_t alpha)
        {
            p.push_back({ int8_t(-d), int8_t(-d), alpha });
            p.push_back({ int8_t(d), int8_t(-d), alpha });
            p.push_back({ int8_t(-d), int8_t(d), alpha });
            p.push_back({ int8_t(d), int8_t(d), alpha });
        }

        void Knight(Pattern& p, int d, int e, uint8_t alpha)
        {
            for (int sx : { -1, 1 })
            {
                for (int sy : { -1, 1 })
                {
                    p.push_back({ int8_t(sx * d), int8_t(sy * e), alpha });
                }
            }
            for (int sx : { -1, 1 })
            {
                for (int sy : { -1, 1 })
                {
                    p.push_back({ int8_t(sx * e), int8_t(sy * d), alpha });
                }
            }
        }

        Pattern Plus()
        {
            Pattern p{ { 0, 0, SOLID } };
            Cross(p, 1, SOLID);
            return p;
        }

        Pattern Square()
        {
            Pattern p = Plus();
            Corners(p, 1, SOLID);
            return p;
        }

        Pattern Small(int percent)
        {
            Pattern p;
            switch (percent)
            {
            case 100:
                p = { { 0, 0, SOLID } };
                break;
            case 125:
                p = { { 0, 0, SOLID } };
                Cross(p, 1, 64);
                break;
            case 150:
                p = { { 0, 0, SOLID } };
                Cross(p, 1, 128);
                break;
            case 200:
                p = Plus();
                break;
            case 250:
                p = Plus();
                Cross(p, 2, 96);
                Corners(p, 1, 128);
                break;
            case 400:
                p = Square();
                Cross(p, 2, 180);
                Knight(p, 2, 1, 128);
                Corners(p, 2, 64);
                break;
            }
            return p;
        }

        Pattern Large(int percent)
        {
            Pattern p;
            switch (percent)
            {
            case 100:
                p = Plus();
                break;
            case 125:
                p = Plus();
                Corners(p, 1, 96);
                break;
            case 150:
                p = Plus();
                Corners(p, 1, 160);
                break;
            case 200:
                p = Square();
                Cross(p, 2, 128);
                break;
            case 250:
                p = Square();
                Cross(p, 2, 200);
                Knight(p, 2, 1, 160);
                Corners(p, 2, 96);
                break;
            case 400:
                for (int dy = -2; dy <= 2; ++dy)
                {
                    for (int dx = -2; dx <= 2; ++dx)
                    {
                        if (dx * dx + dy * dy <= 4)
                        {
                            p.push_back({ int8_t(dx), int8_t(dy), SOLID });
                        }
                    }
                }
                Cross(p, 3, 180);
                Knight(p, 3, 1, 128);
                Knight(p, 3, 2, 96);
                Corners(p, 3, 48);
                break;
            }
            return p;
        }

        Pattern const& PatternOf(float radius, int percent)
        {
            static int const percents[6] = { 100, 125, 150, 200, 250, 400 };
            static auto const patterns = [] {
                std::vector<Pattern> all;
                for (int percent : percents)
                {
                    all.push_back(Small(percent));
                }
                for (int percent : percents)
                {
                    all.push_back(Large(percent));
                }
                return all;
            }();
            size_t at = std::find(std::begin(percents), std::end(percents), percent) - std::begin(percents);
            return patterns[(radius == 1 ? 6 : 0) + std::min<size_t>(at, 5)];
        }

        int PercentOf(double scale)
        {
            static double const scales[6] = { 1.0, 1.25, 1.5, 2.0, 2.5, 4.0 };
            double closest = scales[0];
            for (double s : scales)
            {
                if (std::abs(s - scale) < std::abs(closest - scale))
                {
                    closest = s;
                }
            }
            return int(std::lround(closest * 100));
        }

        uint32_t Blend(uint32_t pixel, uint32_t sa, uint32_t sr, uint32_t sg, uint32_t sb)
        {
            if (sa == 0)
            {
                return pixel;
            }
            if (pixel == 0)
            {
                return (sa << 24) | (sr << 16) | (sg << 8) | sb;
            }
            uint32_t da = (pixel >> 24) & 0xff;
            uint32_t dr = (pixel >> 16) & 0xff;
            uint32_t dg = (pixel >> 8) & 0xff;
            uint32_t db = pixel & 0xff;
            return ((sa + (((da * (255 - sa)) * 0x8081) >> 23)) << 24) | ((sr + (((dr * (255 - sa)) * 0x8081) >> 23)) << 16) |
                   ((sg + (((dg * (255 - sa)) * 0x8081) >> 23)) << 8) | (sb + (((db * (255 - sa)) * 0x8081) >> 23));
        }

        std::mt19937& Generator()
        {
            static std::mt19937 generator{ std::random_device{}() };
            return generator;
        }

        double Uniform()
        {
            static std::uniform_real_distribution<double> uniform(0.0, 1.0);
            return uniform(Generator());
        }
    }

    float DustField::Random(float from, float to)
    {
        return from + std::floor(float(Uniform()) * (to + 1 - from));
    }

    DustField::DustField(int32_t width, int32_t height, double scale, LoomColor color)
        : m_width(width), m_height(height), m_percent(PercentOf(scale)), m_color(color)
    {
        double w = width / scale;
        double h = height / scale;
        double count = std::min(2200.0, std::round(w * h / 35) * 4);
        m_specks.reserve(size_t(count));
        for (int i = 0; i < int(count); ++i)
        {
            Speck speck;
            speck.mx = float(width);
            speck.my = float(height);
            speck.md = 5;
            speck.cnt = float(count);
            speck.fps = 30;
            speck.lsec = 1.2f;
            speck.t = Random(0, speck.fps * speck.lsec);
            speck.radius = Uniform() >= 0.8 ? 1.0f : 0.5f;
            Reset(speck);
            Move(speck);
            m_specks.push_back(speck);
        }
    }

    void DustField::Reset(Speck& speck)
    {
        float const fastest = 8;
        float const slowest = 4;
        float const lifetime = 600;
        float value = Random(0, 2 * speck.cnt + 2);
        bool negative = value < speck.cnt + 1;
        float mod = negative ? value : value - speck.cnt - 1;
        float speed = slowest + (fastest - slowest) * mod / speck.cnt;
        float most = std::ceil(fastest * lifetime);
        float k = speed / lifetime;
        float x = (Random(0, 2 * most + 1) - most) / most;
        float y = std::sqrt(std::max(0.0f, 1 - x * x)) * (negative ? -1 : 1);
        speck.x = Random(speck.md, speck.mx - speck.md);
        speck.y = Random(speck.md, speck.my - speck.md);
        speck.dx = k * x;
        speck.dy = k * y;
    }

    void DustField::Move(Speck& speck)
    {
        float t = speck.t;
        float d = speck.fps * speck.lsec / 3;
        float k = 360 / speck.lsec / speck.fps;
        speck.X = speck.x + k * t * speck.dx;
        speck.Y = speck.y + k * t * speck.dy;
        speck.opacity = (t < d ? t / d : t < d * 2 ? 1 : (d * 3 - t) / d) * 0.95;
    }

    void DustField::Render(uint32_t* pixels)
    {
        std::fill_n(pixels, size_t(m_width) * size_t(m_height), 0u);
        uint32_t ca = (m_color >> 24) & 0xff;
        uint32_t cr = (m_color >> 16) & 0xff;
        uint32_t cg = (m_color >> 8) & 0xff;
        uint32_t cb = m_color & 0xff;
        for (auto& speck : m_specks)
        {
            auto a = uint32_t(std::clamp(speck.opacity, 0.0, 1.0) * ca);
            uint32_t r = (cr * a) >> 8;
            uint32_t g = (cg * a) >> 8;
            uint32_t b = (cb * a) >> 8;
            int cx = int(speck.X);
            int cy = int(speck.Y);
            for (auto const& dot : PatternOf(speck.radius, m_percent))
            {
                int px = cx + dot.x;
                int py = cy + dot.y;
                if (px < 0 || py < 0 || px >= m_width || py >= m_height)
                {
                    continue;
                }
                auto& pixel = pixels[size_t(py) * size_t(m_width) + size_t(px)];
                if (dot.alpha == SOLID)
                {
                    pixel = a == 255 ? (a << 24) | (r << 16) | (g << 8) | b : Blend(pixel, a, r, g, b);
                }
                else
                {
                    pixel = Blend(pixel, (a * dot.alpha) >> 8, (r * dot.alpha) >> 8, (g * dot.alpha) >> 8, (b * dot.alpha) >> 8);
                }
            }
            if (++speck.t >= speck.fps * speck.lsec)
            {
                speck.t = 0;
                Reset(speck);
            }
            Move(speck);
        }
    }

    Dust::Dust(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::CompositionGraphicsDevice const& graphics,
        LoomRect const& at, double scale, LoomColor color)
        : at(at),
          field(std::max(1, int32_t(std::ceil(at.width * scale))), std::max(1, int32_t(std::ceil(at.height * scale))), scale, color)
    {
        pixels.resize(size_t(field.Width()) * size_t(field.Height()));
        surface = graphics.CreateDrawingSurface({ float(field.Width()), float(field.Height()) },
            winrt::GraphicsDirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, winrt::GraphicsDirectX::DirectXAlphaMode::Premultiplied);
        auto brush = compositor.CreateSurfaceBrush(surface);
        brush.Stretch(winrt::UIComposition::CompositionStretch::Fill);
        visual = compositor.CreateSpriteVisual();
        visual.Brush(brush);
        visual.Offset({ float(at.x), float(at.y), 0 });
        visual.Size({ float(field.Width() / scale), float(field.Height() / scale) });
    }

    bool Dust::Draw()
    {
        field.Render(pixels.data());
        auto interop = surface.as<winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop>();
        winrt::com_ptr<ID2D1DeviceContext> context;
        POINT offset{};
        auto lost = [](HRESULT result) {
            return result == DXGI_ERROR_DEVICE_REMOVED || result == DXGI_ERROR_DEVICE_RESET || result == D2DERR_RECREATE_TARGET;
        };
        HRESULT began = interop->BeginDraw(nullptr, __uuidof(ID2D1DeviceContext), context.put_void(), &offset);
        if (lost(began))
        {
            return false;
        }
        winrt::check_hresult(began);
        winrt::com_ptr<ID2D1Device> now;
        context->GetDevice(now.put());
        auto size = D2D1::SizeU(uint32_t(field.Width()), uint32_t(field.Height()));
        auto pitch = uint32_t(field.Width()) * 4;
        if (!bitmap || now != device)
        {
            bitmap = nullptr;
            device = now;
            winrt::check_hresult(context->CreateBitmap(size, pixels.data(), pitch,
                D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)), bitmap.put()));
        }
        else
        {
            winrt::check_hresult(bitmap->CopyFromMemory(nullptr, pixels.data(), pitch));
        }
        auto box = D2D1::RectF(float(offset.x), float(offset.y), float(offset.x + field.Width()), float(offset.y + field.Height()));
        context->PushAxisAlignedClip(box, D2D1_ANTIALIAS_MODE_ALIASED);
        context->Clear(D2D1::ColorF(0, 0.0f));
        context->DrawBitmap(bitmap.get(), box, 1.0f, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR);
        context->PopAxisAlignedClip();
        HRESULT ended = interop->EndDraw();
        if (lost(ended))
        {
            return false;
        }
        winrt::check_hresult(ended);
        return true;
    }
}
