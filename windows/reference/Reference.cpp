#include "Reference.h"

#include <d2d1.h>
#include <wincodec.h>
#include <winrt/base.h>

namespace loom
{
    namespace
    {
        D2D1_COLOR_F ToColor(LoomColor color)
        {
            return { float((color >> 16) & 255) / 255.0f, float((color >> 8) & 255) / 255.0f, float(color & 255) / 255.0f,
                float(color >> 24) / 255.0f };
        }
    }

    Picture DrawReference(LoomUpdate const& update, uint32_t width, uint32_t height, double scale, LoomColor background)
    {
        auto imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
        winrt::com_ptr<IWICBitmap> bitmap;
        winrt::check_hresult(imaging->CreateBitmap(width, height, GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand, bitmap.put()));

        winrt::com_ptr<ID2D1Factory> factory;
        winrt::check_hresult(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, factory.put()));
        auto properties = D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED), 96.0f, 96.0f);
        winrt::com_ptr<ID2D1RenderTarget> target;
        winrt::check_hresult(factory->CreateWicBitmapRenderTarget(bitmap.get(), properties, target.put()));

        winrt::com_ptr<ID2D1SolidColorBrush> brush;
        winrt::check_hresult(target->CreateSolidColorBrush(ToColor(background), brush.put()));

        target->BeginDraw();
        target->Clear(ToColor(background));
        std::vector<LoomPoint> origins(update.item_count);
        for (size_t i = 0; i < update.item_count; ++i)
        {
            auto const& item = update.items[i];
            LoomPoint origin{ item.frame.x, item.frame.y };
            if (item.parent != LOOM_NO_INDEX)
            {
                origin.x += origins[item.parent].x;
                origin.y += origins[item.parent].y;
            }
            origins[i] = origin;

            LoomColor color = item.style ? item.style->background : 0;
            if ((color >> 24) == 0)
            {
                continue;
            }
            target->SetTransform(D2D1::Matrix3x2F::Translation(float(origin.x), float(origin.y)) *
                D2D1::Matrix3x2F::Scale(float(scale), float(scale)));
            brush->SetColor(ToColor(color));
            target->FillRectangle(D2D1::RectF(0.0f, 0.0f, float(item.frame.width), float(item.frame.height)), brush.get());
        }
        winrt::check_hresult(target->EndDraw());

        Picture picture{ width, height, std::vector<uint32_t>(size_t(width) * height) };
        winrt::check_hresult(bitmap->CopyPixels(nullptr, width * 4, width * height * 4, reinterpret_cast<BYTE*>(picture.pixels.data())));
        return picture;
    }
}
