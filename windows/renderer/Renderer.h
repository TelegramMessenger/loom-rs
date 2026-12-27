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
#include "Controls.h"
#include "Dust.h"
#include "Motion.h"
#include "Ring.h"
#include "Scroll.h"
#include "Style.h"
#include "UIFlavor.h"
#include "loom.h"

#include <cstdint>
#include <functional>
#include <limits>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace loom
{
    inline constexpr double ShadowFactor = 1.5;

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

    enum class TextWay
    {
        Color,
        Coverage,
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
        bool fails = false;
        winrt::handle removed{ CreateEventW(nullptr, FALSE, FALSE, nullptr) };
        DWORD cookie = 0;

        ~Graphics();
        static std::shared_ptr<Graphics> Create(winrt::UIComposition::Compositor const& compositor, bool removable = false);
        bool Lost() const;
        void Lose();
        bool Replace();
        void Remove();

    private:
        void Devices();
    };

    bool IsLoss(HRESULT result);
    winrt::UIComposition::CompositionDrawingSurface MakeSurface(winrt::UIComposition::CompositionGraphicsDevice const& device, uint32_t width,
        uint32_t height,
        winrt::GraphicsDirectX::DirectXPixelFormat format = winrt::GraphicsDirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized);
    bool Fill(Graphics const& graphics, winrt::UIComposition::CompositionDrawingSurface const& surface, uint32_t width, uint32_t height,
        void const* pixels, uint32_t stride);

    class Material
    {
    public:
        virtual ~Material() = default;
        virtual std::string Shape() const = 0;
        virtual winrt::UIComposition::CompositionBrush Make(winrt::UIComposition::Compositor const& compositor) const = 0;
        virtual void Recolor(winrt::UIComposition::CompositionBrush const& brush) const = 0;
    };

    using MaterialTable = std::unordered_map<std::string, std::shared_ptr<Material const>>;

    struct Passage
    {
        winrt::UIComposition::Visual visual{ nullptr };
        winrt::UIComposition::Visual pin{ nullptr };
        winrt::Windows::Foundation::Numerics::float3 base{};
        double pad = 0;
        std::optional<double> hangs;
    };

    class Renderer
    {
    public:
        Renderer(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::ContainerVisual const& root, double scale,
            std::shared_ptr<Graphics> graphics, MaterialTable materials = {}, Images images = {});
        ~Renderer();

        Renderer(Renderer const&) = delete;
        Renderer& operator=(Renderer const&) = delete;

        void Apply(LoomUpdate const& update);
        void Rescale(double scale);
        void Repaint();
        void Paths(PathWay way);
        void UseTexts(Texts* texts, TextWay way);
        void Titles(LoomTheme const& theme);
        void Springs(SpringWay way, int steps);
        void Bars(std::optional<BarLook> const& look);
        void Controls(ControlLook const& look);
        void Materials(MaterialTable materials);
        void GlyphColor(LoomColor color);
        void Focused(std::optional<RingLook> const& look);
        void Freeze(double now);
        void Run(double now);
        void Keep(double now);
        ClockState ClockNow() const;
        Clock& Time();
        winrt::UIComposition::Visual VisualOf(LoomId id) const;
        Scroller* ScrollerOf(LoomId id) const;
        ControlPicture* ControlOf(LoomId id) const;
        bool RightToLeft(LoomId id) const;
        void Expect(LoomId id);
        void Expect(LoomId id, double part);
        void Drop(LoomId id, double told);
        void Give(LoomId id, winrt::UIComposition::Visual const& visual, LoomRect const& at);
        Passage PassageOf(LoomId id) const;
        void ListsOver(LoomId id, std::vector<LoomId>& lists) const;
        bool NextScrolled(LoomId& id, double& at, double& rest);
        void Listen(std::function<void()> scrolled);
        void Recovers(std::function<void()> repainted);
        void Clear();
        bool Watch(double width, double height, bool shown);
        bool Shake();
        std::string Dump() const;

        size_t NodeCount() const;
        size_t VisualCount() const;
        size_t BrushCount() const;
        size_t MaterialCount() const;
        size_t SurfaceCount() const;
        size_t CreatedCount() const;
        size_t PathAnimationCount() const;
        size_t RepaintCount() const;

    private:
        struct Plan : Rare
        {
            int base = 0;
            LoomColor color = 0;
            Holds holds = Holds::Nothing;
            Box box;
            int fill = 0;
            bool masked = false;
            bool shadow = false;
            bool hollow = false;
            bool in_hand = false;
            double blur = 0;
            uint32_t moving = 0;
            bool worn = false;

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
            bool mirrored = false;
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

        enum class Edge
        {
            Outer,
            Inner,
            Ring,
            Around,
            Middle,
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
            std::optional<double> hangs;
            uint32_t looks = 0;
            winrt::UIComposition::CompositionColorBrush fill{ nullptr };
            winrt::UIComposition::CompositionColorBrush line{ nullptr };
            winrt::UIComposition::CompositionColorBrush tint{ nullptr };
            winrt::UIComposition::CompositionRoundedRectangleGeometry outer{ nullptr };
            winrt::UIComposition::CompositionRoundedRectangleGeometry inset{ nullptr };
            winrt::UIComposition::CompositionSpriteShape stroke{ nullptr };
            winrt::UIComposition::CompositionGeometry trim{ nullptr };
            winrt::UIComposition::CompositionGradientBrush gradient{ nullptr };
            winrt::UIComposition::CompositionLinearGradientBrush shade{ nullptr };
            std::vector<std::pair<winrt::UIComposition::CompositionPathGeometry, Edge>> paths;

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
            winrt::UIComposition::SpriteVisual worn{ nullptr };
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
            std::unique_ptr<Scroller> scroller;
            ScrollLook scroll;
            std::unique_ptr<ControlPicture> control;
            std::vector<std::unique_ptr<Dust>> dust;
            LoomItemFlags flags = 0;
            winrt::UIComposition::Visual guest{ nullptr };
            std::optional<LoomSticky> sticky;
            winrt::UIComposition::ContainerVisual pin{ nullptr };
            winrt::Windows::Foundation::Numerics::float2 stuck{};
            LoomId sticks_to = 0;
            bool sticks_across = false;
            bool lifts = false;
        };

        struct Lifted
        {
            LoomId id = 0;
            LoomLift lift{};
            winrt::Windows::Foundation::Numerics::float2 at{};
            LoomId to = 0;
            bool started = false;
        };

        struct Inked
        {
            winrt::UIComposition::CompositionDrawingSurface surface{ nullptr };
            double x = 0;
            double y = 0;
            double width = 0;
            double height = 0;
        };

        struct Shared
        {
            winrt::UIComposition::CompositionBrush brush{ nullptr };
            winrt::UIComposition::CompositionDrawingSurface surface{ nullptr };
            void* identity = nullptr;
            size_t users = 0;
            std::shared_ptr<Material const> material;
        };

        void Make(LoomId id, Node& node);
        void Unmake(Node& node);
        void Erase(LoomId id);
        void Place(LoomId host);
        void Collect(Node const& node);
        void Detach(Node& node);
        void Stick();
        void Lift();
        void Encircle();
        void HideRing();
        void Encircled(Node const& node, LoomRect const& room, LoomPoint at, bool row);
        void Write(Node& node);
        void Offset(Node& node);
        double BaseX(Node const& node, double& y) const;
        void Unbind(Node& node);
        void Loosen(Node& node);
        void DriveControl(Node& node);
        bool Expects(LoomId id) const;
        static uint64_t ValueAnimation(Node const& node);
        void FollowRows();
        bool PlacedFromTheRight(Node const& node) const;
        void Hang(Node& node);
        static void HangOnTheRight(winrt::UIComposition::Visual const& visual, double width);
        static void PutBack(winrt::UIComposition::Visual const& visual, double width);
        void Bind(Node& node);
        int SpringSteps(LoomCurve const& curve, double distance, double precision);
        bool DriveSpring(Node& node, winrt::UIComposition::CompositionObject const& target, wchar_t const* property, Use const& use, double a,
            double b, double own);
        void BindLooks(Node& node, Use const* wide, Use const* tall);
        void DrivePath(Node& node, winrt::UIComposition::CompositionPathGeometry const& geometry, Edge edge, Use const* wide, Use const* tall,
            Track const* corners, Track const* widths);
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
        winrt::UIComposition::Visual Outer(Node const& node) const;
        winrt::UIComposition::ContainerVisual Holder(Node const& node) const;
        int FormOf(Node const& node) const;
        double PadOf(Node const& node) const;
        Plan PlanOf(Node const& node) const;
        void AddDecoration(Node& node, winrt::UIComposition::Visual const& visual);
        winrt::UIComposition::SpriteVisual AddSprite(Node& node, winrt::UIComposition::CompositionBrush const& brush);
        winrt::UIComposition::CompositionGeometry DecorateBox(Node& node, Plan const& plan);
        winrt::UIComposition::CompositionRoundedRectangleGeometry InsetOf(Box const& box, double width, Moving* moving);
        winrt::UIComposition::SpriteVisual Caster(Node const& node) const;
        double ReachOf(Node const& node) const;
        winrt::UIComposition::CompositionBrush ShapeMask(Node& node, winrt::UIComposition::CompositionGeometry const& outline, Box const& box);
        winrt::UIComposition::CompositionColorBrush OwnColor(Node& node, LoomColor color, char const* role);
        void DriveColor(Node& node, winrt::UIComposition::CompositionColorBrush const& brush, Track const& track, LoomColor own);
        void Name(Node& node, winrt::Windows::Foundation::IInspectable const& object, std::string name);
        void Unname(Node& node, winrt::Windows::Foundation::IInspectable const& object);
        std::string NameOf(winrt::Windows::Foundation::IInspectable const& object) const;
        void Dump(winrt::UIComposition::Visual const& visual, int depth, std::unordered_map<void*, LoomId> const& owners, std::string& out) const;

        winrt::UIComposition::CompositionGeometry OuterGeometry(Box const& box);
        winrt::UIComposition::CompositionGeometry PathGeometry(winrt::com_ptr<ID2D1PathGeometry> const& path);
        winrt::UIComposition::CompositionPath PathOf(winrt::com_ptr<ID2D1PathGeometry> const& path);
        winrt::UIComposition::CompositionEffectBrush BlurBrush(double blur);

        winrt::UIComposition::CompositionColorBrush TakeColor(Node& node, LoomColor color);
        winrt::UIComposition::CompositionBrush TakeMaterial(Node& node, std::string const& name);
        void ReleaseColor(LoomColor color);
        winrt::UIComposition::CompositionBrush TakeFill(Node& node, Plan const& plan);
        winrt::UIComposition::CompositionBrush TakeShade(Node& node, Plan const& plan);
        winrt::UIComposition::CompositionBrush TakeImage(Node& node, ImageLook const& image);
        winrt::UIComposition::ShapeVisual MakePath(Node& node, PathLook const& path, double width, double height, double& pad);
        winrt::UIComposition::SpriteVisual DrawPath(Node& node, PathLook const& path, double width, double height, double& pad);
        void PaintText(Node& node, TextLook const& look);
        void Sprinkle(Node& node, LoomText const& text, LoomPoint size, double scale);
        bool Shows(Node const& node, LoomRect at) const;
        void Lose();
        bool Ink(LoomText const& text, LoomPoint size, LoomPoint stretch, bool coverage, Inked& inked);
        bool Ink(LoomText const& text, LoomPoint size, double sx, double sy, LoomRect pixels, bool coverage, Inked& inked);
        winrt::UIComposition::CompositionDrawingSurface DrawGlyph(Bitmap const& glyph, LoomColor color, double shown);
        std::shared_ptr<Title const> TitleOf(std::string const& title, bool right_to_left);
        void ClipContent(Node& node, winrt::UIComposition::Visual const& visual, Box const& box, LoomPoint at);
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
        double m_now = 0;
        PathWay m_paths = PathWay::Shape;
        Texts* m_texts = nullptr;
        TextWay m_text_way = TextWay::Coverage;
        std::vector<LoomRun> m_runs;
        SpringWay m_springs = SpringWay::Expression;
        int m_spring_steps = 0;
        std::map<std::array<double, 4>, double> m_spring_errors;
        std::shared_ptr<Graphics> m_graphics;
        ID2D1Factory1* m_factory;
        MaterialTable m_materials;
        Images m_images;
        std::unordered_set<std::string> m_glyph_names;
        LoomColor m_glyph_color = UntintedGlyph;
        LoomId m_top = 0;
        uint64_t m_stamp = 0;
        size_t m_created = 0;
        size_t m_path_animations = 0;
        size_t m_visuals = 0;
        size_t m_surfaces = 0;
        std::unordered_map<LoomId, Node> m_nodes;
        std::unordered_map<LoomColor, Shared> m_colors;
        std::unordered_map<std::string, Shared> m_shared;
        std::unordered_map<void*, std::string> m_names;
        std::unordered_map<double, winrt::UIComposition::CompositionEffectFactory> m_blurs;
        winrt::event_token m_replaced{};
        std::function<void()> m_repainted;
        bool m_lost = false;
        std::vector<LoomId> m_dusty;
        double m_seen_width = 0;
        double m_seen_height = 0;
        bool m_seen = false;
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
        std::vector<LoomId> m_scrolls;
        std::function<void()> m_scrolled;
        std::vector<LoomId> m_stuck;
        std::vector<Lifted> m_lifted;
        std::vector<LoomId> m_followers;
        std::unique_ptr<BarKit> m_bars;
        std::unique_ptr<ControlKit> m_control_kit;
        std::vector<LoomId> m_expected;
        std::unique_ptr<Ring> m_ring;
        std::vector<RingBox> m_boxes;
        std::vector<LoomRect> m_lines;
        LoomId m_focused = 0;
        uint32_t m_focused_part = LOOM_NO_INDEX;
        LoomId m_ring_top = 0;
    };
}
