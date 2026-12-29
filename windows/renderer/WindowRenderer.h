#pragma once

#include <d2d1_1.h>
#include <d3d11.h>
#include <wincodec.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.h>

#include "Clock.h"
#include "Content.h"
#include "Motion.h"
#include "UIFlavor.h"
#include "loom.h"

#include <array>
#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace loom
{
    class Renderer;

    enum class PathWay
    {
        Shape,
        Surface,
    };

    enum class SpringWay
    {
        Keys,
        Expression,
    };

    struct ClockState
    {
        double origin = 0;
        double rate = 1;
        double shift = 0;
        bool anchored = false;
    };

    struct Graphics : std::enable_shared_from_this<Graphics>
    {
        winrt::com_ptr<ID2D1Factory1> factory;
        winrt::com_ptr<ID2D1Device> device;
        winrt::com_ptr<ID3D11Device> d3d;
        winrt::com_ptr<IUnknown> d3d12;
        winrt::com_ptr<IUnknown> queue;
        winrt::com_ptr<IWICImagingFactory> imaging;
        winrt::UIComposition::CompositionGraphicsDevice composition{ nullptr };
        winrt::event<winrt::delegate<>> replaced;
        bool given = false;
        bool removable = false;
        bool fails = false;
        winrt::handle removed{ CreateEventW(nullptr, FALSE, FALSE, nullptr) };
        DWORD cookie = 0;
        winrt::event_token swaps{};

        ~Graphics();
        static std::shared_ptr<Graphics> Create(winrt::UIComposition::Compositor const& compositor, bool removable = false,
            D2D1_FACTORY_TYPE threads = D2D1_FACTORY_TYPE_SINGLE_THREADED);
        static std::shared_ptr<Graphics> On(
            winrt::UIComposition::CompositionGraphicsDevice const& given, winrt::UIComposition::Compositor const& compositor);
        bool Lost() const;
        void Lose();
        bool Replace();
        void Remove();

    private:
        bool Removed() const;
        void Devices();
        void Take();
        void Watch();
        void Forget();
        void Listen();
        void Swapped();
    };

    bool IsLoss(HRESULT result);
    bool EndDraw(winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop& surface);
    winrt::UIComposition::CompositionDrawingSurface MakeSurface(winrt::UIComposition::CompositionGraphicsDevice const& device, uint32_t width,
        uint32_t height,
        winrt::GraphicsDirectX::DirectXPixelFormat format = winrt::GraphicsDirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized);
    bool Fill(Graphics const& graphics, winrt::UIComposition::CompositionDrawingSurface const& surface, uint32_t width, uint32_t height,
        void const* pixels, uint32_t stride);

    struct Bound
    {
        winrt::UIComposition::CompositionObject target{ nullptr };
        winrt::hstring property;
        std::string controller;
    };

    struct Taken
    {
        std::vector<std::string> keys;
        std::vector<LoomColor> colors;
        std::vector<void*> named;
    };

    class WindowRenderer
    {
    public:
        WindowRenderer(winrt::UIComposition::Compositor const& compositor, double scale, std::shared_ptr<Graphics> graphics, Images images = {});
        ~WindowRenderer();

        WindowRenderer(WindowRenderer const&) = delete;
        WindowRenderer& operator=(WindowRenderer const&) = delete;

        void Rescale(double scale);
        void Repaint();
        void Paths(PathWay way);
        void Springs(SpringWay way, int steps);
        void Freeze(double now);
        void Run(double now);
        void Keep(double now);
        ClockState ClockNow() const;
        Clock& Time();

        size_t BrushCount() const;
        size_t SurfaceCount() const;
        size_t CreatedCount() const;
        size_t PathAnimationCount() const;

    private:
        friend class Renderer;

        struct Shared
        {
            winrt::UIComposition::CompositionBrush brush{ nullptr };
            winrt::UIComposition::CompositionDrawingSurface surface{ nullptr };
            void* identity = nullptr;
            size_t users = 0;
        };

        struct Controller
        {
            winrt::UIComposition::AnimationController controller{ nullptr };
            size_t users = 0;
        };

        void Rebind();
        void Lose();

        winrt::UIComposition::CompositionColorBrush TakeColor(Taken& taken, LoomColor color);
        void ReleaseColor(LoomColor color);
        Shared* Find(Taken& taken, std::string const& key);
        Shared& Keep(Taken& taken, std::string const& key, winrt::UIComposition::CompositionBrush const& brush, std::string name);
        void KeepSurface(Taken& taken, std::string const& key, winrt::UIComposition::CompositionDrawingSurface const& surface, std::string name);
        void Release(std::string const& key);
        void Release(Taken& taken);
        void Name(Taken& taken, winrt::Windows::Foundation::IInspectable const& object, std::string name);
        void Unname(Taken& taken, winrt::Windows::Foundation::IInspectable const& object);
        std::string NameOf(winrt::Windows::Foundation::IInspectable const& object) const;

        winrt::UIComposition::ExpressionAnimation Expression(std::string const& text);
        winrt::UIComposition::ExpressionAnimation Progress(Track const& track);
        std::string Control(winrt::UIComposition::CompositionObject const& target, wchar_t const* property,
            winrt::UIComposition::CompositionAnimation const& animation, Track const& track);
        void Release(std::vector<Bound>& bound, bool stop);
        int SpringSteps(LoomCurve const& curve, double distance, double precision);

        winrt::UIComposition::CompositionEffectBrush BlurBrush(double blur);
        winrt::UIComposition::CompositionDrawingSurface Upload(uint32_t width, uint32_t height, void const* pixels, uint32_t stride);
        winrt::UIComposition::CompositionDrawingSurface DrawSoftware(
            uint32_t width, uint32_t height, std::function<void(ID2D1RenderTarget*, ID2D1SolidColorBrush*)> const& draw);

        winrt::UIComposition::Compositor m_compositor;
        double m_scale;
        double m_now = 0;
        std::shared_ptr<Graphics> m_graphics;
        ID2D1Factory1* m_factory;
        Images m_images;
        std::vector<Renderer*> m_pages;
        PathWay m_paths = PathWay::Shape;
        SpringWay m_springs = SpringWay::Expression;
        int m_spring_steps = 0;
        std::map<std::array<double, 4>, double> m_spring_errors;
        std::unordered_set<std::string> m_glyph_names;
        size_t m_created = 0;
        size_t m_path_animations = 0;
        size_t m_surfaces = 0;
        std::unordered_map<LoomColor, Shared> m_colors;
        std::unordered_map<std::string, Shared> m_shared;
        std::unordered_map<void*, std::string> m_names;
        std::unordered_map<double, winrt::UIComposition::CompositionEffectFactory> m_blurs;
        winrt::event_token m_replaced{};
        bool m_lost = false;
        winrt::UIComposition::CompositionEasingFunction m_linear{ nullptr };
        winrt::UIComposition::CompositionEasingFunction m_step{ nullptr };
        std::unordered_map<std::string, winrt::UIComposition::ExpressionAnimation> m_progress;
        std::unordered_map<std::string, Controller> m_controllers;
        bool m_controls = false;
        Clock m_clock;
    };
}
