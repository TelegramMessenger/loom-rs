#pragma once

#include <d2d1_1.h>
#include <d3d11.h>
#include <wincodec.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.Graphics.h>
#include <winrt/Windows.UI.h>

#include "Box.h"
#include "Clock.h"
#include "Motion.h"
#include "Style.h"
#include "UIFlavor.h"
#include "loom.h"

#include <cstdint>
#include <functional>
#include <limits>
#include <map>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

namespace loom
{
    inline constexpr double ShadowFactor = 1.5;

    enum class BoxWay
    {
        Layers,
        Shape,
        Surface,
    };

    enum class PathWay
    {
        Shape,
        Surface,
    };

    struct ClockState
    {
        double origin = 0;
        double rate = 1;
        double shift = 0;
        bool anchored = false;
    };

    enum class SpringWay
    {
        Keys,
        Expression,
    };

    struct Graphics
    {
        winrt::com_ptr<ID2D1Factory1> factory;
        winrt::com_ptr<ID2D1Device> device;
        winrt::com_ptr<ID3D11Device> d3d;
        winrt::com_ptr<IUnknown> d3d12;
        winrt::com_ptr<IUnknown> queue;
        winrt::com_ptr<IWICImagingFactory> imaging;
        winrt::UIComposition::CompositionGraphicsDevice composition{ nullptr };
        bool removable = false;
        winrt::handle removed{ CreateEventW(nullptr, FALSE, FALSE, nullptr) };
        DWORD cookie = 0;

        ~Graphics();
        static std::shared_ptr<Graphics> Create(winrt::UIComposition::Compositor const& compositor, bool removable = false);
        bool Lost() const;
        bool Replace();
        void Remove();

    private:
        void Devices();
    };

    using Materials = std::function<winrt::UIComposition::CompositionBrush(std::string const& name)>;

    class Renderer
    {
    public:
        Renderer(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::ContainerVisual const& root, double scale,
            BoxWay way, std::shared_ptr<Graphics> graphics, Materials materials = {}, Images images = {});
        ~Renderer();

        Renderer(Renderer const&) = delete;
        Renderer& operator=(Renderer const&) = delete;

        void Apply(LoomUpdate const& update);
        void Rescale(double scale);
        void Repaint();
        void Paths(PathWay way);
        void Springs(SpringWay way, int steps);
        void Freeze(double now);
        void Run(double now);
        void Keep(double now);
        ClockState ClockNow() const;
        Clock& Time();
        winrt::UIComposition::Visual VisualOf(LoomId id) const;
        void Clear();
        std::string Dump() const;

        size_t NodeCount() const;
        size_t VisualCount() const;
        size_t BrushCount() const;
        size_t SurfaceCount() const;
        size_t CreatedCount() const;
        size_t RepaintCount() const;

    private:
        struct Plan : Rare
        {
            int base = 0;
            LoomColor color = 0;
            Holds holds = Holds::Nothing;
            Box box;
            int fill = 0;
            bool split = false;
            bool masked = false;
            bool shadow = false;
            double blur = 0;
            uint32_t moving = 0;

            bool operator==(Plan const& other) const;
        };

        struct Pose
        {
            double opacity = 1;
            double fade = 1;
            LoomPoint anchor{};
            LoomPoint offset{};
            LoomPoint shift{};
            LoomPoint scale{ 1, 1 };
            LoomPoint grow{ 1, 1 };
            LoomPoint tilt{};
            double rotation = 0;
            double perspective = 0;
            bool matrixed = false;
            Matrix matrix{};
        };

        struct Bound
        {
            winrt::UIComposition::CompositionObject target{ nullptr };
            winrt::hstring property;
            std::string controller;
        };

        struct Controller
        {
            winrt::UIComposition::AnimationController controller{ nullptr };
            size_t users = 0;
        };

        struct Moving
        {
            Tracks tracks;
            Pose pose;
            std::vector<Bound> bound;
            std::vector<std::string> plays;
            winrt::UIComposition::CompositionPropertySet channels{ nullptr };
            bool sized = false;
            bool offsets = false;
            uint32_t looks = 0;
            winrt::UIComposition::CompositionColorBrush fill{ nullptr };
            winrt::UIComposition::CompositionColorBrush line{ nullptr };
            winrt::UIComposition::CompositionColorBrush tint{ nullptr };
            winrt::UIComposition::CompositionRoundedRectangleGeometry outer{ nullptr };
            winrt::UIComposition::CompositionRoundedRectangleGeometry inset{ nullptr };
            winrt::UIComposition::CompositionSpriteShape stroke{ nullptr };
            winrt::UIComposition::CompositionGeometry trim{ nullptr };
            winrt::UIComposition::CompositionGradientBrush gradient{ nullptr };
            winrt::UIComposition::ShapeVisual shapes{ nullptr };

            void Forget();
        };

        struct Use
        {
            Track const* track = nullptr;
            int component = 0;
        };

        struct Node
        {
            LoomId id = 0;
            LoomId parent = 0;
            std::vector<LoomId> children;
            LoomRect frame{};
            Look look;
            bool wants = false;
            bool needs = false;
            int form = 0;
            winrt::UIComposition::ContainerVisual visual{ nullptr };
            winrt::UIComposition::SpriteVisual sprite{ nullptr };
            winrt::UIComposition::ContainerVisual inner{ nullptr };
            std::vector<winrt::UIComposition::Visual> decorations;
            Plan plan;
            bool painted = false;
            std::vector<std::string> keys;
            std::vector<LoomColor> colors;
            std::vector<void*> named;
            LoomId host = 0;
            bool hosted = false;
            std::vector<LoomId> placed;
            winrt::Windows::Foundation::Numerics::float3 written{};
            winrt::Windows::Foundation::Numerics::float2 size{};
            float opacity = 1;
            bool turned = false;
            bool hides = false;
            uint64_t stamp = 0;
            size_t place = 0;
            std::unique_ptr<Moving> moving;
            Tracks tracks;
            bool restage = false;
        };

        struct Shared
        {
            winrt::UIComposition::CompositionBrush brush{ nullptr };
            winrt::UIComposition::CompositionDrawingSurface surface{ nullptr };
            void* identity = nullptr;
            size_t users = 0;
        };

        struct Cut
        {
            Box look;
            uint32_t left = 0;
            uint32_t top = 0;
            uint32_t right = 0;
            uint32_t bottom = 0;
            uint32_t width = 0;
            uint32_t height = 0;
        };

        void Make(LoomId id, Node& node);
        void Unmake(Node& node);
        void Erase(LoomId id);
        void Place(LoomId host);
        void Collect(Node const& node);
        void Detach(Node& node);
        void Write(Node& node);
        void Offset(Node& node);
        double BaseX(Node const& node, double& y) const;
        void Unbind(Node& node);
        void Bind(Node& node);
        int SpringSteps(LoomCurve const& curve, double distance, double precision);
        bool DriveSpring(Node& node, winrt::UIComposition::CompositionObject const& target, wchar_t const* property, Use const& use, double a,
            double b, double own);
        void BindLooks(Node& node, Use const* wide, Use const* tall);
        void Drive(Node& node, winrt::UIComposition::CompositionObject const& target, wchar_t const* property, Use const& use, double a, double b,
            double own);
        void Express(Node& node, winrt::UIComposition::CompositionObject const& target, wchar_t const* property, std::string const& text);
        winrt::UIComposition::ExpressionAnimation Progress(Track const& track);
        std::string Control(winrt::UIComposition::CompositionObject const& target, wchar_t const* property,
            winrt::UIComposition::CompositionAnimation const& animation, Track const& track);
        void Release(std::vector<Bound>& bound, bool stop);
        void Rebind();
        void Moved(Node const& node);
        void Paint(Node& node);
        void Unpaint(Node& node);
        LoomId HostOf(Node const& node) const;
        winrt::UIComposition::Visual Under(Node const& node) const;
        winrt::UIComposition::ContainerVisual Holder(Node const& node) const;
        int FormOf(Node const& node) const;
        double PadOf(Node const& node) const;
        Plan PlanOf(Node const& node) const;
        void AddDecoration(Node& node, winrt::UIComposition::Visual const& visual);
        winrt::UIComposition::SpriteVisual AddSprite(Node& node, winrt::UIComposition::CompositionBrush const& brush);
        void DecorateLayers(Node& node, Box const& box);
        void DecorateShape(Node& node, Box const& box);
        void DecorateMoving(Node& node, Box const& box);
        winrt::UIComposition::CompositionColorBrush OwnColor(Node& node, LoomColor color, char const* role);
        void DriveColor(Node& node, winrt::UIComposition::CompositionColorBrush const& brush, Track const& track, LoomColor own);
        void Name(Node& node, winrt::Windows::Foundation::IInspectable const& object, std::string name);
        void Unname(Node& node, winrt::Windows::Foundation::IInspectable const& object);
        std::string NameOf(winrt::Windows::Foundation::IInspectable const& object) const;
        void Dump(winrt::UIComposition::Visual const& visual, int depth, std::unordered_map<void*, LoomId> const& owners, std::string& out) const;

        winrt::UIComposition::CompositionGeometry OuterGeometry(Box const& box);
        winrt::UIComposition::CompositionGeometry InsetGeometry(Box const& box, double inset);
        winrt::UIComposition::CompositionGeometry PathGeometry(winrt::com_ptr<ID2D1PathGeometry> const& path);
        winrt::UIComposition::CompositionEffectBrush BlurBrush(double blur);

        Cut CutOf(Box const& box) const;
        winrt::UIComposition::CompositionColorBrush TakeColor(Node& node, LoomColor color);
        void ReleaseColor(LoomColor color);
        winrt::UIComposition::CompositionBrush TakeLook(Node& node, Box const& box);
        winrt::UIComposition::CompositionBrush TakeShape(Node& node, Box const& box);
        winrt::UIComposition::CompositionBrush TakeFill(Node& node, Plan const& plan);
        winrt::UIComposition::CompositionBrush TakeMasked(Node& node, Plan const& plan);
        winrt::UIComposition::CompositionBrush TakeImage(Node& node, ImageLook const& image);
        winrt::UIComposition::ShapeVisual MakePath(Node& node, PathLook const& path, double width, double height, double& pad);
        winrt::UIComposition::SpriteVisual DrawPath(Node& node, PathLook const& path, double width, double height, double& pad);
        void ClipContent(Node& node, winrt::UIComposition::Visual const& visual, Box const& box, double pad);
        Shared* Find(Node& node, std::string const& key);
        Shared& Keep(Node& node, std::string const& key, winrt::UIComposition::CompositionBrush const& brush, std::string name);
        void KeepSurface(Node& node, std::string const& key, winrt::UIComposition::CompositionDrawingSurface const& surface, std::string name);
        void Release(std::string const& key);
        winrt::UIComposition::CompositionDrawingSurface Upload(uint32_t width, uint32_t height, void const* pixels, uint32_t stride);
        winrt::UIComposition::CompositionDrawingSurface DrawSoftware(
            uint32_t width, uint32_t height, std::function<void(ID2D1RenderTarget*, ID2D1SolidColorBrush*)> const& draw);

        winrt::UIComposition::Compositor m_compositor;
        winrt::UIComposition::ContainerVisual m_root;
        double m_scale;
        BoxWay m_way;
        PathWay m_paths = PathWay::Shape;
        SpringWay m_springs = SpringWay::Expression;
        int m_spring_steps = 0;
        std::map<std::array<double, 4>, double> m_spring_errors;
        std::shared_ptr<Graphics> m_graphics;
        ID2D1Factory1* m_factory;
        Materials m_materials;
        Images m_images;
        LoomId m_top = 0;
        uint64_t m_stamp = 0;
        size_t m_created = 0;
        size_t m_visuals = 0;
        size_t m_surfaces = 0;
        std::unordered_map<LoomId, Node> m_nodes;
        std::unordered_map<LoomColor, Shared> m_colors;
        std::unordered_map<std::string, Shared> m_shared;
        std::unordered_map<void*, std::string> m_names;
        std::unordered_map<double, winrt::UIComposition::CompositionEffectFactory> m_blurs;
        winrt::event_token m_replaced{};
        bool m_lost = false;
        size_t m_repaints = 0;
        winrt::UIComposition::CompositionEasingFunction m_linear{ nullptr };
        winrt::UIComposition::CompositionEasingFunction m_step{ nullptr };
        std::unordered_map<std::string, winrt::UIComposition::ExpressionAnimation> m_progress;
        std::unordered_map<std::string, Controller> m_controllers;
        bool m_controls = false;
        Clock m_clock;
        std::vector<LoomId> m_changed;
        std::vector<Node*> m_touched;
        std::vector<uint32_t> m_what;
        std::vector<LoomId> m_dirty;
        std::vector<LoomId> m_moved;
        std::vector<LoomId> m_rebound;
        std::vector<LoomId> m_wanted;
        std::vector<size_t> m_places;
        std::vector<size_t> m_tails;
        std::vector<size_t> m_links;
        std::vector<bool> m_kept;
    };
}
