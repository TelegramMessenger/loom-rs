#include "Reference.h"

#include "Box.h"
#include "Style.h"

#include <d2d1_1.h>
#include <d2d1effects_2.h>
#include <wincodec.h>
#include <winrt/base.h>

#include <cmath>

namespace loom
{
    namespace
    {
        struct Target
        {
            winrt::com_ptr<IWICBitmap> bitmap;
            winrt::com_ptr<ID2D1DeviceContext> context;
        };

        struct Drawer
        {
            LoomUpdate const& update;
            uint32_t width;
            uint32_t height;
            double scale;
            Images const& images;
            Texts* texts;
            std::vector<LoomRun> runs;
            winrt::com_ptr<IWICImagingFactory> imaging;
            winrt::com_ptr<ID2D1Factory1> factory;
            std::vector<Matrix> matrices;
            std::vector<Look> looks;
            std::vector<LoomPoint> resting;
            ReferenceMaterials const* materials = nullptr;
            LoomColor background = 0;
            uint32_t drawing = LOOM_NO_INDEX;
            uint32_t until = LOOM_NO_INDEX;
            bool stopped = false;
            bool flattened = false;
            std::unordered_map<uint32_t, winrt::com_ptr<IWICBitmap>> backdrops;

            Target Open()
            {
                Target target;
                winrt::check_hresult(
                    imaging->CreateBitmap(width, height, GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand, target.bitmap.put()));
                auto properties = D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED), 96.0f, 96.0f);
                winrt::com_ptr<ID2D1RenderTarget> plain;
                winrt::check_hresult(factory->CreateWicBitmapRenderTarget(target.bitmap.get(), properties, plain.put()));
                target.context = plain.as<ID2D1DeviceContext>();
                target.context->BeginDraw();
                target.context->Clear(D2D1::ColorF(0, 0.0f));
                return target;
            }

            D2D1_MATRIX_3X2_F Flat(Matrix const& m) const
            {
                return D2D1::Matrix3x2F(float(m[0]), float(m[1]), float(m[4]), float(m[5]), float(m[12]), float(m[13])) *
                    D2D1::Matrix3x2F::Scale(float(scale), float(scale));
            }

            winrt::com_ptr<ID2D1Bitmap> Close(ID2D1DeviceContext* into, Target& target)
            {
                winrt::check_hresult(target.context->EndDraw());
                winrt::com_ptr<ID2D1Bitmap> bitmap;
                winrt::check_hresult(into->CreateBitmapFromWicBitmap(target.bitmap.get(), bitmap.put()));
                return bitmap;
            }

            winrt::com_ptr<ID2D1LinearGradientBrush> ShadeBrush(ID2D1DeviceContext* context, Look const& look)
            {
                auto const& shade = look.Edge();
                double size = shade.Upright() ? look.box.height : look.box.width;
                float start = float(shade.Start().At(size));
                float end = float(shade.End().At(size));
                std::vector<D2D1_GRADIENT_STOP> stops;
                for (auto const& stop : shade.stops)
                {
                    stops.push_back({ float(stop.at), ColorOf(stop.color) });
                }
                winrt::com_ptr<ID2D1GradientStopCollection> collection;
                winrt::check_hresult(context->CreateGradientStopCollection(stops.data(), UINT32(stops.size()), collection.put()));
                winrt::com_ptr<ID2D1LinearGradientBrush> brush;
                winrt::check_hresult(context->CreateLinearGradientBrush(
                    shade.Upright() ? D2D1::LinearGradientBrushProperties(D2D1::Point2F(0, start), D2D1::Point2F(0, end))
                                    : D2D1::LinearGradientBrushProperties(D2D1::Point2F(start, 0), D2D1::Point2F(end, 0)),
                    collection.get(), brush.put()));
                return brush;
            }

            winrt::com_ptr<ID2D1Brush> FillBrush(ID2D1DeviceContext* context, Look const& look)
            {
                auto const& gradient = look.Fill();
                double w = look.box.width;
                double h = look.box.height;
                if (gradient.kind == LOOM_GRADIENT_CONIC)
                {
                    auto pw = std::lround(w * scale);
                    auto ph = std::lround(h * scale);
                    if (pw <= 0 || ph <= 0)
                    {
                        return nullptr;
                    }
                    std::vector<uint32_t> pixels(size_t(pw) * size_t(ph));
                    DrawConic(gradient, uint32_t(pw), uint32_t(ph), pixels.data());
                    winrt::com_ptr<ID2D1Bitmap> bitmap;
                    winrt::check_hresult(context->CreateBitmap(D2D1::SizeU(uint32_t(pw), uint32_t(ph)), pixels.data(), uint32_t(pw) * 4,
                        D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)),
                        bitmap.put()));
                    winrt::com_ptr<ID2D1BitmapBrush> brush;
                    winrt::check_hresult(context->CreateBitmapBrush(bitmap.get(),
                        D2D1::BitmapBrushProperties(D2D1_EXTEND_MODE_CLAMP, D2D1_EXTEND_MODE_CLAMP, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR),
                        brush.put()));
                    brush->SetTransform(D2D1::Matrix3x2F::Scale(float(w / double(pw)), float(h / double(ph))));
                    return brush.as<ID2D1Brush>();
                }
                std::vector<D2D1_GRADIENT_STOP> stops;
                for (auto const& stop : gradient.stops)
                {
                    stops.push_back({ float(stop.at), ColorOf(stop.color) });
                }
                winrt::com_ptr<ID2D1GradientStopCollection> collection;
                winrt::check_hresult(context->CreateGradientStopCollection(stops.data(), UINT32(stops.size()), collection.put()));
                if (gradient.kind == LOOM_GRADIENT_RADIAL)
                {
                    winrt::com_ptr<ID2D1RadialGradientBrush> brush;
                    winrt::check_hresult(context->CreateRadialGradientBrush(
                        D2D1::RadialGradientBrushProperties(D2D1::Point2F(float(gradient.start.x * w), float(gradient.start.y * h)),
                            D2D1::Point2F(), float(std::abs(gradient.end.x - gradient.start.x) * w),
                            float(std::abs(gradient.end.y - gradient.start.y) * h)),
                        collection.get(), brush.put()));
                    return brush.as<ID2D1Brush>();
                }
                winrt::com_ptr<ID2D1LinearGradientBrush> brush;
                winrt::check_hresult(context->CreateLinearGradientBrush(
                    D2D1::LinearGradientBrushProperties(D2D1::Point2F(float(gradient.start.x * w), float(gradient.start.y * h)),
                        D2D1::Point2F(float(gradient.end.x * w), float(gradient.end.y * h))),
                    collection.get(), brush.put()));
                return brush.as<ID2D1Brush>();
            }

            void DrawImage(ID2D1DeviceContext* context, Look const& look)
            {
                auto const& image = look.Image();
                auto bitmap = images ? images(image.name) : nullptr;
                if (bitmap && !bitmap->glyph.empty())
                {
                    DrawGlyph(context, look, *bitmap);
                    return;
                }
                if (!bitmap || bitmap->width == 0 || bitmap->height == 0)
                {
                    return;
                }
                winrt::com_ptr<ID2D1Bitmap> pixels;
                winrt::check_hresult(context->CreateBitmap(D2D1::SizeU(bitmap->width, bitmap->height), bitmap->pixels.data(), bitmap->width * 4,
                    D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)), pixels.put()));
                auto const& edges = image.edges;
                double wide = std::max(0.0, look.box.width - edges.left - edges.right);
                double high = std::max(0.0, look.box.height - edges.top - edges.bottom);
                auto place = Placed(image.fit, wide, high, *bitmap);
                place.left += float(edges.left);
                place.right += float(edges.left);
                place.top += float(edges.top);
                place.bottom += float(edges.top);
                context->PushAxisAlignedClip(D2D1::RectF(float(edges.left), float(edges.top), float(edges.left + wide), float(edges.top + high)),
                    D2D1_ANTIALIAS_MODE_ALIASED);
                if ((image.tint >> 24) == 0)
                {
                    context->DrawBitmap(pixels.get(), place, 1.0f, D2D1_INTERPOLATION_MODE_LINEAR);
                }
                else
                {
                    winrt::com_ptr<ID2D1SolidColorBrush> tint;
                    winrt::check_hresult(context->CreateSolidColorBrush(ColorOf(image.tint), tint.put()));
                    auto mode = context->GetAntialiasMode();
                    context->SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                    context->FillOpacityMask(pixels.get(), tint.get(), D2D1_OPACITY_MASK_CONTENT_GRAPHICS, &place, nullptr);
                    context->SetAntialiasMode(mode);
                }
                context->PopAxisAlignedClip();
            }

            void DrawGlyph(ID2D1DeviceContext* context, Look const& look, Bitmap const& glyph)
            {
                auto const& image = look.Image();
                if (!texts || !(glyph.size > 0))
                {
                    return;
                }
                LoomColor color = image.tint == 0 ? UntintedGlyph : image.tint;
                auto const& text = texts->Glyph(glyph.glyph, glyph.family, glyph.size, color);
                double box = text.bounds.width;
                auto const& edges = image.edges;
                double wide = std::max(0.0, look.box.width - edges.left - edges.right);
                double high = std::max(0.0, look.box.height - edges.top - edges.bottom);
                double shown = GlyphSide(image.fit, wide, high);
                double side = std::ceil((shown > 0 ? shown : glyph.size) * scale);
                winrt::com_ptr<ID2D1Bitmap1> local;
                winrt::check_hresult(context->CreateBitmap(D2D1::SizeU(uint32_t(side), uint32_t(side)), nullptr, 0,
                    D2D1::BitmapProperties1(D2D1_BITMAP_OPTIONS_TARGET, D2D1::PixelFormat(DXGI_FORMAT_A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)),
                    local.put()));
                winrt::com_ptr<ID2D1Image> target;
                context->GetTarget(target.put());
                D2D1_MATRIX_3X2_F saved;
                context->GetTransform(&saved);
                context->SetTarget(local.get());
                context->Clear(D2D1::ColorF(0, 0.0f));
                context->SetTransform(D2D1::Matrix3x2F::Scale(float(side / box), float(side / box)));
                texts->Draw(context, text, { box, box }, { 0, 0 }, true, images);
                context->SetTarget(target.get());
                context->SetTransform(saved);

                Bitmap square;
                square.width = square.height = 1;
                auto place = Placed(image.fit == LOOM_FIT_CENTER ? LOOM_FIT_INSIDE : image.fit, wide, high, square);
                place.left += float(edges.left);
                place.right += float(edges.left);
                place.top += float(edges.top);
                place.bottom += float(edges.top);
                context->PushAxisAlignedClip(D2D1::RectF(float(edges.left), float(edges.top), float(edges.left + wide), float(edges.top + high)),
                    D2D1_ANTIALIAS_MODE_ALIASED);
                winrt::com_ptr<ID2D1SolidColorBrush> tint;
                winrt::check_hresult(context->CreateSolidColorBrush(ColorOf(color), tint.put()));
                auto mode = context->GetAntialiasMode();
                context->SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                context->FillOpacityMask(local.get(), tint.get(), D2D1_OPACITY_MASK_CONTENT_GRAPHICS, &place, nullptr);
                context->SetAntialiasMode(mode);
                context->PopAxisAlignedClip();
            }

            void DrawText(ID2D1DeviceContext* context, Look const& look, LoomPoint k)
            {
                auto text = look.Text().View(runs);
                LoomPoint size{ look.box.width, look.box.height };
                auto ink = texts->InkOf(text, size);
                double sx = scale * k.x;
                double sy = scale * k.y;
                double x0 = std::floor(ink.left * sx) - 1;
                double y0 = std::floor(ink.top * sy) - 1;
                double x1 = std::ceil(ink.right * sx) + 1;
                double y1 = std::ceil(ink.bottom * sy) + 1;
                if (!(x1 > x0 && y1 > y0) || x1 - x0 > 16384 || y1 - y0 > 16384)
                {
                    return;
                }
                winrt::com_ptr<ID2D1Bitmap1> local;
                winrt::check_hresult(context->CreateBitmap(D2D1::SizeU(uint32_t(x1 - x0), uint32_t(y1 - y0)), nullptr, 0,
                    D2D1::BitmapProperties1(
                        D2D1_BITMAP_OPTIONS_TARGET, D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)),
                    local.put()));
                winrt::com_ptr<ID2D1Image> target;
                context->GetTarget(target.put());
                D2D1_MATRIX_3X2_F saved;
                context->GetTransform(&saved);
                context->SetTarget(local.get());
                context->Clear(D2D1::ColorF(0, 0.0f));
                context->SetTransform(D2D1::Matrix3x2F::Scale(float(sx), float(sy)) * D2D1::Matrix3x2F::Translation(float(-x0), float(-y0)));
                texts->Draw(context, text, size, { 0, 0 }, false, images);
                context->SetTarget(target.get());
                context->SetTransform(saved);
                context->DrawBitmap(local.get(), D2D1::RectF(float(x0 / sx), float(y0 / sy), float(x1 / sx), float(y1 / sy)), 1.0f,
                    D2D1_INTERPOLATION_MODE_LINEAR);
            }

            void DrawContent(ID2D1DeviceContext* context, Look const& look, LoomPoint k)
            {
                if (look.holds == Holds::Nothing)
                {
                    return;
                }
                bool clips = look.box.clips;
                if (clips)
                {
                    auto shape = OuterPath(factory.get(), look.box);
                    context->PushLayer(D2D1::LayerParameters(D2D1::InfiniteRect(), shape.get()), nullptr);
                }
                if (look.holds == Holds::Image)
                {
                    DrawImage(context, look);
                }
                else if (look.holds == Holds::Text)
                {
                    if (texts)
                    {
                        DrawText(context, look, k);
                    }
                }
                else
                {
                    loom::DrawPath(context, factory.get(), look.Path());
                }
                if (clips)
                {
                    context->PopLayer();
                }
            }

            void DrawLook(ID2D1DeviceContext* context, Look const& look, LoomPoint k)
            {
                DrawBox(context, look);
                DrawContent(context, look, k);
            }

            winrt::com_ptr<ID2D1Bitmap> Backdrop(ID2D1DeviceContext* into, uint32_t index)
            {
                auto& kept = backdrops[index];
                if (!kept)
                {
                    auto was = until;
                    auto had = stopped;
                    until = index;
                    stopped = false;
                    Target page = Open();
                    page.context->Clear(ColorOf(background));
                    Draw(page.context.get(), 0, false);
                    until = was;
                    stopped = had;
                    winrt::check_hresult(page.context->EndDraw());
                    kept = page.bitmap;
                }
                winrt::com_ptr<ID2D1Bitmap> bitmap;
                winrt::check_hresult(into->CreateBitmapFromWicBitmap(kept.get(), bitmap.put()));
                return bitmap;
            }

            bool DrawMaterial(ID2D1DeviceContext* context, Look const& look, uint32_t index)
            {
                if (!materials || flattened || look.Material().empty())
                {
                    return false;
                }
                auto found = materials->find(look.Material());
                if (found == materials->end())
                {
                    return false;
                }
                D2D1_MATRIX_3X2_F placed;
                context->GetTransform(&placed);
                if (placed._12 != 0 || placed._21 != 0)
                {
                    return false;
                }
                float x0 = placed._31;
                float y0 = placed._32;
                float x1 = placed._11 * float(look.box.width) + placed._31;
                float y1 = placed._22 * float(look.box.height) + placed._32;
                auto bounds = D2D1::RectF(std::min(x0, x1), std::min(y0, y1), std::max(x0, x1), std::max(y0, y1));

                auto backdrop = Backdrop(context, index);
                winrt::com_ptr<ID2D1Effect> crop;
                winrt::check_hresult(context->CreateEffect(CLSID_D2D1Crop, crop.put()));
                crop->SetInput(0, backdrop.get());
                crop->SetValue(D2D1_CROP_PROP_RECT, D2D1::Vector4F(bounds.left, bounds.top, bounds.right, bounds.bottom));
                winrt::com_ptr<ID2D1Effect> mirror;
                winrt::check_hresult(context->CreateEffect(CLSID_D2D1Border, mirror.put()));
                mirror->SetInputEffect(0, crop.get());
                mirror->SetValue(D2D1_BORDER_PROP_EDGE_MODE_X, D2D1_BORDER_EDGE_MODE_MIRROR);
                mirror->SetValue(D2D1_BORDER_PROP_EDGE_MODE_Y, D2D1_BORDER_EDGE_MODE_MIRROR);
                winrt::com_ptr<ID2D1Effect> blur;
                winrt::check_hresult(context->CreateEffect(CLSID_D2D1GaussianBlur, blur.put()));
                blur->SetInputEffect(0, mirror.get());
                blur->SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, float(found->second.blur * scale));
                blur->SetValue(D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION, D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED);
                winrt::com_ptr<ID2D1SolidColorBrush> tint;
                winrt::check_hresult(context->CreateSolidColorBrush(ColorOf(found->second.tint), tint.put()));

                auto const& box = look.box;
                bool under_ring = box.Inside() && box.Bordered() && !box.Dashed() && !box.shaded && (box.line >> 24) == 255;
                winrt::com_ptr<ID2D1Geometry> shape;
                if (box.Inside() && !under_ring)
                {
                    shape = InnerPath(factory.get(), box).as<ID2D1Geometry>();
                }
                else if (box.Rounded())
                {
                    shape = OuterPath(factory.get(), box).as<ID2D1Geometry>();
                }
                else
                {
                    winrt::com_ptr<ID2D1RectangleGeometry> rectangle;
                    winrt::check_hresult(
                        factory->CreateRectangleGeometry(D2D1::RectF(0, 0, float(box.width), float(box.height)), rectangle.put()));
                    shape = rectangle.as<ID2D1Geometry>();
                }
                context->PushLayer(D2D1::LayerParameters(D2D1::InfiniteRect(), shape.get()), nullptr);
                context->SetTransform(D2D1::Matrix3x2F::Identity());
                context->DrawImage(blur.get());
                context->FillRectangle(bounds, tint.get());
                context->SetTransform(placed);
                context->PopLayer();
                return true;
            }

            void DrawBox(ID2D1DeviceContext* context, Look const& look)
            {
                winrt::com_ptr<ID2D1SolidColorBrush> solid;
                winrt::check_hresult(context->CreateSolidColorBrush(D2D1::ColorF(0, 0.0f), solid.put()));
                Box box = look.box;
                if (DrawMaterial(context, look, drawing))
                {
                    box.background = 0;
                }
                if (!look.gradient && !box.shaded)
                {
                    loom::DrawBox(context, factory.get(), solid.get(), box);
                    return;
                }
                Box under = box;
                under.line = 0;
                under.shaded = false;
                loom::DrawBox(context, factory.get(), solid.get(), under);
                if (auto brush = look.gradient ? FillBrush(context, look) : nullptr)
                {
                    if (box.Inside())
                    {
                        context->FillGeometry(InnerPath(factory.get(), box).get(), brush.get());
                    }
                    else if (box.Rounded())
                    {
                        context->FillGeometry(OuterPath(factory.get(), box).get(), brush.get());
                    }
                    else
                    {
                        context->FillRectangle(D2D1::RectF(0, 0, float(box.width), float(box.height)), brush.get());
                    }
                }
                if (box.shaded && box.Dashed())
                {
                    context->DrawGeometry(MiddlePath(factory.get(), box).get(), ShadeBrush(context, look).get(), float(box.border[0]),
                        DashStroke(factory.get(), box).get());
                    return;
                }
                if (box.shaded && box.Bordered())
                {
                    context->FillGeometry(RingPath(factory.get(), box).get(), ShadeBrush(context, look).get());
                    return;
                }
                Box ring = box;
                ring.background = 0;
                loom::DrawBox(context, factory.get(), solid.get(), ring);
            }

            void DrawShadow(ID2D1DeviceContext* context, Look const& look, Matrix const& m, bool hollow)
            {
                Target layer = Open();
                winrt::com_ptr<ID2D1SolidColorBrush> solid;
                winrt::check_hresult(layer.context->CreateSolidColorBrush(D2D1::ColorF(0, 0, 0, 1), solid.put()));
                layer.context->SetTransform(D2D1::Matrix3x2F::Translation(float(look.Cast().x), float(look.Cast().y)) * Flat(m));
                Box shape;
                shape.width = look.box.width;
                shape.height = look.box.height;
                std::copy(std::begin(look.box.corners), std::end(look.box.corners), shape.corners);
                shape.background = 0xff000000u;
                loom::DrawBox(layer.context.get(), factory.get(), solid.get(), shape);
                auto bitmap = Close(context, layer);

                winrt::com_ptr<ID2D1Effect> shadow;
                winrt::check_hresult(context->CreateEffect(CLSID_D2D1Shadow, shadow.put()));
                shadow->SetInput(0, bitmap.get());
                shadow->SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION, float(look.Cast().radius / 2 * scale));
                auto color = ColorOf(look.Cast().color);
                shadow->SetValue(D2D1_SHADOW_PROP_COLOR, D2D1::Vector4F(color.r, color.g, color.b, 1.0f));
                winrt::com_ptr<ID2D1Effect> opacity;
                winrt::check_hresult(context->CreateEffect(CLSID_D2D1Opacity, opacity.put()));
                opacity->SetInputEffect(0, shadow.get());
                opacity->SetValue(D2D1_OPACITY_PROP_OPACITY, float(look.Cast().opacity * color.a));
                D2D1_MATRIX_3X2_F saved;
                context->GetTransform(&saved);
                context->SetTransform(D2D1::Matrix3x2F::Identity());
                if (hollow)
                {
                    auto const& cast = look.Cast();
                    double reach = 2 * cast.radius + std::max(std::abs(cast.x), std::abs(cast.y));
                    context->PushLayer(D2D1::LayerParameters(D2D1::InfiniteRect(), AroundPath(factory.get(), look.box, reach).get(),
                                           D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, Flat(m)),
                        nullptr);
                }
                context->DrawImage(opacity.get());
                if (hollow)
                {
                    context->PopLayer();
                }
                context->SetTransform(saved);
            }

            void DrawFlat(ID2D1DeviceContext* context, Look const& look, Matrix const& m, LoomPoint k)
            {
                if (IsAffine(m))
                {
                    context->SetTransform(Flat(m));
                    DrawLook(context, look, k);
                    return;
                }
                auto pw = std::lround(look.box.width * scale);
                auto ph = std::lround(look.box.height * scale);
                if (pw <= 0 || ph <= 0)
                {
                    return;
                }
                winrt::com_ptr<ID2D1Bitmap1> local;
                winrt::check_hresult(context->CreateBitmap(D2D1::SizeU(uint32_t(pw), uint32_t(ph)), nullptr, 0,
                    D2D1::BitmapProperties1(
                        D2D1_BITMAP_OPTIONS_TARGET, D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)),
                    local.put()));
                winrt::com_ptr<ID2D1Image> saved;
                context->GetTarget(saved.put());
                context->SetTarget(local.get());
                context->Clear(D2D1::ColorF(0, 0.0f));
                context->SetTransform(D2D1::Matrix3x2F::Scale(float(scale), float(scale)));
                flattened = true;
                DrawLook(context, look, k);
                flattened = false;
                context->SetTarget(saved.get());
                D2D1_MATRIX_4X4_F perspective;
                for (int i = 0; i < 16; ++i)
                {
                    reinterpret_cast<float*>(&perspective)[i] = float(m[i]);
                }
                context->SetTransform(D2D1::Matrix3x2F::Scale(float(scale), float(scale)));
                context->DrawBitmap(local.get(), D2D1::RectF(0, 0, float(look.box.width), float(look.box.height)), 1.0f,
                    D2D1_INTERPOLATION_MODE_LINEAR, nullptr, &perspective);
            }

            void Draw(ID2D1DeviceContext* context, uint32_t i, bool isolated)
            {
                if (stopped)
                {
                    return;
                }
                if (i == until)
                {
                    stopped = true;
                    return;
                }
                auto const& item = update.items[i];
                auto const& look = looks[i];
                if (look.opacity <= 0 || (look.hides_back && !FacesFront(matrices[i], look.box.width, look.box.height)))
                {
                    return;
                }
                if (!isolated && (look.opacity < 1 || look.blur > 0))
                {
                    Target layer = Open();
                    Draw(layer.context.get(), i, true);
                    auto bitmap = Close(context, layer);
                    D2D1_MATRIX_3X2_F saved;
                    context->GetTransform(&saved);
                    context->SetTransform(D2D1::Matrix3x2F::Identity());
                    if (look.blur > 0)
                    {
                        winrt::com_ptr<ID2D1Effect> blur;
                        winrt::check_hresult(context->CreateEffect(CLSID_D2D1GaussianBlur, blur.put()));
                        blur->SetInput(0, bitmap.get());
                        blur->SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, float(look.blur * scale));
                        winrt::com_ptr<ID2D1Effect> opacity;
                        winrt::check_hresult(context->CreateEffect(CLSID_D2D1Opacity, opacity.put()));
                        opacity->SetInputEffect(0, blur.get());
                        opacity->SetValue(D2D1_OPACITY_PROP_OPACITY, float(look.opacity));
                        context->DrawImage(opacity.get());
                    }
                    else
                    {
                        context->DrawBitmap(bitmap.get(), nullptr, float(look.opacity));
                    }
                    context->SetTransform(saved);
                    return;
                }
                auto const& m = matrices[i];
                bool shaded = look.shadow && IsAffine(m);
                bool worn = materials && materials->contains(look.Material());
                if (shaded && !worn)
                {
                    DrawShadow(context, look, m, !look.Solid());
                }
                drawing = i;
                DrawFlat(context, look, m, resting[i]);
                if (shaded && worn)
                {
                    DrawShadow(context, look, m, true);
                }
                bool clips = look.box.clips && IsAffine(m) && item.end > i + 1;
                if (clips)
                {
                    context->SetTransform(Flat(m));
                    auto shape = OuterPath(factory.get(), look.box);
                    context->PushLayer(D2D1::LayerParameters(D2D1::InfiniteRect(), shape.get()), nullptr);
                }
                for (int layer : { 0, 1, 2 })
                {
                    for (uint32_t j = i + 1; j < item.end; j = update.items[j].end)
                    {
                        auto const& child = update.items[j];
                        if ((child.lift || (child.flags & LOOM_IS_LANDING) ? 2 : child.sticky ? 1 : 0) == layer)
                        {
                            Draw(context, j, false);
                        }
                    }
                }
                if (clips)
                {
                    context->PopLayer();
                }
            }
        };
    }

    LoomPoint Stuck(LoomUpdate const& update, uint32_t index, Scrolled const& scrolled)
    {
        auto const& item = update.items[index];
        LoomPoint at{ item.frame.x, item.frame.y };
        if (item.lift)
        {
            LoomPoint lifted = item.lift->at;
            if (item.lift->scroll == 0)
            {
                return lifted;
            }
            for (uint32_t i = item.parent; i != LOOM_NO_INDEX; i = update.items[i].parent)
            {
                auto const& parent = update.items[i];
                if (parent.id == item.lift->scroll)
                {
                    auto found = scrolled.find(parent.id);
                    bool across = parent.as.scroll->flags & LOOM_SCROLL_ACROSS;
                    (across ? lifted.x : lifted.y) += found == scrolled.end() ? 0 : found->second;
                    return lifted;
                }
                lifted.x -= parent.frame.x;
                lifted.y -= parent.frame.y;
            }
            return at;
        }
        if (!item.sticky)
        {
            return at;
        }
        LoomPoint before{};
        for (uint32_t i = item.parent; i != LOOM_NO_INDEX; i = update.items[i].parent)
        {
            auto const& parent = update.items[i];
            if (parent.id == item.sticky->scroll)
            {
                auto found = scrolled.find(parent.id);
                double edge = (found == scrolled.end() ? 0 : found->second) + item.sticky->inset;
                bool across = parent.as.scroll->flags & LOOM_SCROLL_ACROSS;
                double& along = across ? at.x : at.y;
                along = std::min(std::max(along, edge - (across ? before.x : before.y)), item.sticky->limit);
                break;
            }
            before.x += parent.frame.x;
            before.y += parent.frame.y;
        }
        return at;
    }

    Picture DrawReference(
        LoomUpdate const& update, uint32_t width, uint32_t height, double scale, LoomColor background, Images const& images, Texts* texts,
        LoomUpdate const* rest, Scrolled const& scrolled, ReferenceMaterials const& materials)
    {
        Drawer drawer{ update, width, height, scale, images, texts };
        drawer.materials = materials.empty() ? nullptr : &materials;
        drawer.background = background;
        drawer.imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
        winrt::check_hresult(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, drawer.factory.put()));
        drawer.looks.resize(update.item_count);
        drawer.matrices.resize(update.item_count);
        drawer.resting.assign(update.item_count, LoomPoint{ 1, 1 });
        for (uint32_t i = 0; i < update.item_count; ++i)
        {
            auto const& item = update.items[i];
            auto& look = drawer.looks[i];
            look = LookOf(item);
            auto frame = Stuck(update, i, scrolled);
            double x = frame.x + look.offset.x;
            double y = frame.y + look.offset.y;
            if (item.parent != LOOM_NO_INDEX && update.items[item.parent].kind == LOOM_ITEM_SCROLL)
            {
                auto const& scroll = update.items[item.parent];
                if (auto found = scrolled.find(scroll.id); found != scrolled.end())
                {
                    (scroll.as.scroll->flags & LOOM_SCROLL_ACROSS ? x : y) -= found->second;
                }
            }
            auto m = Multiply(look.Transform(), Translation(x, y));
            drawer.matrices[i] = item.parent == LOOM_NO_INDEX ? m : Multiply(m, drawer.matrices[item.parent]);
            if (look.holds == Holds::Text)
            {
                bool same = rest && i < rest->item_count && rest->items[i].id == item.id;
                drawer.resting[i] = ScaleOf(same ? LookOf(rest->items[i]).Transform() : look.Transform());
            }
        }

        Target page = drawer.Open();
        page.context->Clear(ColorOf(background));
        if (update.item_count > 0)
        {
            drawer.Draw(page.context.get(), 0, false);
        }
        winrt::check_hresult(page.context->EndDraw());

        Picture picture{ width, height, std::vector<uint32_t>(size_t(width) * height) };
        winrt::check_hresult(
            page.bitmap->CopyPixels(nullptr, width * 4, width * height * 4, reinterpret_cast<BYTE*>(picture.pixels.data())));
        return picture;
    }
}
