#include <windows.h>
#include <unknwn.h>

#include "Host.h"

#include "Renderer.h"
#include "Text.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <unordered_map>

namespace loom::harness
{
    namespace
    {
        void MeasureText(void* context, LoomText const* text, LoomTextSize* size)
        {
            MeasureWith(*static_cast<loom::Texts*>(context), text, size);
        }

        uint32_t TextAt(void* context, LoomText const* text, LoomPoint size, LoomPoint point)
        {
            return TextAtWith(*static_cast<loom::Texts*>(context), text, size, point);
        }

        void ForgetText(void* context, uint64_t layout)
        {
            ForgetWith(*static_cast<loom::Texts*>(context), layout);
        }

        struct Folder
        {
            std::mutex lock;
            std::wstring path;
            std::unordered_map<std::string, std::shared_ptr<Bitmap const>> images;
        };

        Folder& TheFolder()
        {
            static Folder folder;
            return folder;
        }

        std::shared_ptr<Bitmap const> Decode(std::wstring const& file)
        {
            auto imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
            winrt::com_ptr<IWICBitmapDecoder> decoder;
            if (FAILED(imaging->CreateDecoderFromFilename(file.c_str(), nullptr, GENERIC_READ, WICDecodeMetadataCacheOnDemand, decoder.put())))
            {
                return nullptr;
            }
            winrt::com_ptr<IWICBitmapFrameDecode> frame;
            winrt::check_hresult(decoder->GetFrame(0, frame.put()));
            winrt::com_ptr<IWICFormatConverter> converter;
            winrt::check_hresult(imaging->CreateFormatConverter(converter.put()));
            winrt::check_hresult(
                converter->Initialize(frame.get(), GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, nullptr, 0, WICBitmapPaletteTypeCustom));
            auto bitmap = std::make_shared<Bitmap>();
            winrt::check_hresult(converter->GetSize(&bitmap->width, &bitmap->height));
            bitmap->pixels.resize(size_t(bitmap->width) * bitmap->height);
            winrt::check_hresult(converter->CopyPixels(nullptr, bitmap->width * 4, UINT(bitmap->pixels.size() * 4),
                reinterpret_cast<BYTE*>(bitmap->pixels.data())));
            return bitmap;
        }

        std::shared_ptr<Bitmap const> ImageNamed(std::string const& name)
        {
            auto& folder = TheFolder();
            std::lock_guard hold(folder.lock);
            auto found = folder.images.find(name);
            if (found != folder.images.end())
            {
                return found->second;
            }
            std::shared_ptr<Bitmap const> bitmap;
            if (name.starts_with("glyph-"))
            {
                auto glyph = std::make_shared<Bitmap>();
                auto point = std::strtoul(name.c_str() + 6, nullptr, 16);
                wchar_t wide[2] = { wchar_t(point), 0 };
                char narrow[8]{};
                int length = WideCharToMultiByte(CP_UTF8, 0, wide, 1, narrow, sizeof narrow, nullptr, nullptr);
                glyph->glyph.assign(narrow, size_t(length));
                glyph->family = "Loom Icons";
                glyph->size = 24;
                bitmap = glyph;
            }
            else if (!folder.path.empty() && name.find_first_of("/\\:") == std::string::npos)
            {
                bitmap = Decode(folder.path + L"\\" + Wide(Text(name)) + L".png");
            }
            folder.images.emplace(name, bitmap);
            return bitmap;
        }

        bool Measure(void* context, LoomCaller const*, LoomMeasure const* what, LoomTextSize* size)
        {
            return MeasureWith(*static_cast<loom::Texts*>(context), what, size);
        }

        bool MeasureImage(LoomMeasure const* what, LoomTextSize* size)
        {
            if (what->kind != LOOM_ITEM_IMAGE || !what->as.image)
            {
                return false;
            }
            auto bitmap = ImageNamed(std::string(what->as.image->name.data, what->as.image->name.size));
            if (!bitmap)
            {
                return false;
            }
            if (!bitmap->glyph.empty())
            {
                *size = { bitmap->size, bitmap->size };
                return true;
            }
            *size = { double(bitmap->width), double(bitmap->height) };
            return true;
        }

        LoomStop const edgeStops[] = { { 0.33, 0xc0e53935u }, { 1.0, 0x601e88e5u } };
        LoomEdgeGradient const fromTop{ LOOM_EDGE_TOP, false, 8, edgeStops, 2 };
        LoomEdgeGradient const fromBottom{ LOOM_EDGE_BOTTOM, false, 8, edgeStops, 2 };
        LoomEdgeGradient const fromLeft{ LOOM_EDGE_LEFT, true, 0.5, edgeStops, 2 };
        LoomEdgeGradient const fromRight{ LOOM_EDGE_RIGHT, true, 1, edgeStops, 2 };
        LoomNamedColor const colors[] = { { { "text", 4 }, 0xff111111u }, { { "accent", 6 }, 0xff2080f0u },
            { { "edgeTop", 7 }, 0xff1e88e5u, &fromTop }, { { "edgeBottom", 10 }, 0xff1e88e5u, &fromBottom },
            { { "edgeLeft", 8 }, 0xff1e88e5u, &fromLeft }, { { "edgeRight", 9 }, 0xff1e88e5u, &fromRight } };

        std::string Said(LoomValue const& value)
        {
            char text[32];
            switch (value.kind)
            {
            case LOOM_VALUE_INT:
                return std::to_string(value.as.integer);
            case LOOM_VALUE_NUMBER:
                std::snprintf(text, sizeof text, "%g", value.as.number);
                return text;
            case LOOM_VALUE_BOOL:
                return value.as.boolean ? "true" : "false";
            case LOOM_VALUE_STRING:
                return std::string(value.as.string.data, value.as.string.size);
            default:
                return "?";
            }
        }

        LoomEnvironment MakeEnvironment()
        {
            LoomEnvironment environment{};
            environment.colors = colors;
            environment.color_count = std::size(colors);
            static LoomNamedFont const icon{ Text("icon"), { Text("Loom Icons"), 24, 400, 0 }, 0 };
            environment.fonts = &icon;
            environment.font_count = 1;
            return environment;
        }
    }

    LoomString Text(std::string_view text)
    {
        return { text.data(), text.size() };
    }

    void SetImageFolder(std::wstring path)
    {
        auto& folder = TheFolder();
        std::lock_guard hold(folder.lock);
        if (folder.path != path)
        {
            folder.path = std::move(path);
            folder.images.clear();
        }
    }

    Images const& FolderImages()
    {
        static Images const images = ImageNamed;
        return images;
    }

    std::wstring Wide(LoomString text)
    {
        int length = MultiByteToWideChar(CP_UTF8, 0, text.data, int(text.size), nullptr, 0);
        std::wstring wide(size_t(length), L'\0');
        MultiByteToWideChar(CP_UTF8, 0, text.data, int(text.size), wide.data(), length);
        return wide;
    }

    void Pump()
    {
        MSG message;
        while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE))
        {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    LoomApp AppFor(loom::Texts& texts)
    {
        LoomApp app;
        std::memset(&app, 0, sizeof app);
        app.context = &texts;
        app.measure_text = MeasureText;
        app.text_at = TextAt;
        app.forget_text = ForgetText;
        app.measure = Measure;
        return app;
    }

    void MeasureWith(loom::Texts& texts, LoomText const* text, LoomTextSize* size)
    {
        try
        {
            texts.Measure(*text, *size);
        }
        catch (...)
        {
            *size = {};
        }
    }

    bool MeasureWith(loom::Texts& texts, LoomMeasure const* what, LoomTextSize* size)
    {
        if (what->kind != LOOM_ITEM_CONTROL || !what->as.control)
        {
            return MeasureImage(what, size);
        }
        try
        {
            auto wished = ControlSize(*what->as.control, texts, what->max_width);
            *size = { wished.x, wished.y };
            return true;
        }
        catch (...)
        {
            return false;
        }
    }

    uint32_t TextAtWith(loom::Texts& texts, LoomText const* text, LoomPoint size, LoomPoint point)
    {
        try
        {
            return texts.At(*text, size, point);
        }
        catch (...)
        {
            return LOOM_NO_INDEX;
        }
    }

    bool Hear(EnginePort port, Renderer& renderer, double now, std::function<void(LoomId, double, double)> const& moved)
    {
        bool heard = false;
        LoomId id = 0;
        double at = 0;
        double rest = 0;
        while (renderer.NextScrolled(id, at, rest))
        {
            heard |= port.Scrolled(now, id, at, rest) == LOOM_OK;
            if (moved)
            {
                moved(id, at, rest);
            }
        }
        return heard;
    }

    void Obey(Engine& engine, Renderer& renderer, std::function<void(std::string const&)> const& heard, std::function<void(LoomId)> const& focused)
    {
        while (auto const* event = engine.NextEvent())
        {
            if (event->kind == LOOM_EVENT_SCROLL)
            {
                if (auto* scroller = renderer.ScrollerOf(event->item))
                {
                    scroller->Go(event->to, event->duration, event->curve);
                }
            }
            else if (event->kind == LOOM_EVENT_GLIDE)
            {
                if (auto* scroller = renderer.ScrollerOf(event->item))
                {
                    scroller->Glide(event->to, event->until);
                }
            }
            else if (event->kind == LOOM_EVENT_FOCUS && focused)
            {
                focused(event->item);
            }
            else if (event->kind == LOOM_EVENT_NAMED && heard)
            {
                std::string text(event->name.data, event->name.size);
                for (size_t i = 0; i < event->argument_count; ++i)
                {
                    text += " " + Said(event->arguments[i]);
                }
                heard(text);
            }
        }
    }

    void ForgetWith(loom::Texts& texts, uint64_t layout)
    {
        texts.Forget(layout);
    }

    LoomEnvironment const& FixedEnvironment()
    {
        static LoomEnvironment const environment = MakeEnvironment();
        return environment;
    }

    LoomRootSettings SettingsAt(double scale)
    {
        LoomRootSettings settings{};
        settings.scale = scale;
        return settings;
    }

    double Now()
    {
        LARGE_INTEGER counter, frequency;
        QueryPerformanceCounter(&counter);
        QueryPerformanceFrequency(&frequency);
        return double(counter.QuadPart) / double(frequency.QuadPart);
    }

    double Utc()
    {
        FILETIME time;
        GetSystemTimePreciseAsFileTime(&time);
        uint64_t ticks = (uint64_t(time.dwHighDateTime) << 32) | time.dwLowDateTime;
        return double(ticks - 116444736000000000ull) / 1e7;
    }
}
