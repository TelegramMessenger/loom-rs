#pragma once

#include "Text.h"
#include "UIFlavor.h"
#include "loom.h"

#include <array>
#include <d2d1_1.h>
#include <functional>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/base.h>

namespace loom
{
    struct ControlLook
    {
        std::array<LoomColor, 4> accent;
        std::array<LoomColor, 4> hollow;
        std::array<LoomColor, 2> hollow_line;
        std::array<LoomColor, 2> knob_off;
        std::array<LoomColor, 2> knob_on;
        std::array<LoomColor, 2> track;
        std::array<LoomColor, 2> text;
        std::array<LoomColor, 2> edge;
        std::array<LoomColor, 2> dot_edge;
        std::array<LoomColor, 4> field;
        LoomColor secondary = 0;
        LoomColor mark_pressed = 0;
        LoomColor thumb = 0;
        LoomColor line = 0;
        LoomColor frame = 0;
        LoomColor frame_line = 0;
        LoomColor tile = 0;
        LoomColor hovered = 0;
        LoomColor pressed = 0;
        bool edge_below = false;
        bool animates = true;

        static ControlLook Light(LoomColor accent);
        static ControlLook Dark(LoomColor accent);
        std::array<LoomColor, 4> Tinted(LoomColor tint) const;
    };

    struct Title
    {
        winrt::UIComposition::CompositionSurfaceBrush brush{ nullptr };
        bool colored = false;
        winrt::Windows::Foundation::Numerics::float2 at{};
        winrt::Windows::Foundation::Numerics::float2 size{};
        double width = 0;
        double height = 0;
    };

    using Titles = std::function<std::shared_ptr<Title const>(std::string const& title, bool right_to_left)>;

    LoomPoint ControlSize(LoomControl const& control, Texts& texts, double max_width);

    struct KnobShape
    {
        winrt::Windows::Foundation::Numerics::float2 size;
        winrt::Windows::Foundation::Numerics::float2 at;
        winrt::Windows::Foundation::Numerics::float2 corner;
    };

    class ControlKit
    {
    public:
        using Paths = std::function<winrt::UIComposition::CompositionPath(winrt::com_ptr<ID2D1PathGeometry> const&)>;

        ControlKit(winrt::UIComposition::Compositor const& compositor, ID2D1Factory1* factory, Paths const& paths, Titles titles);

        void Set(ControlLook const& look);
        void Rescale(double scale);
        winrt::UIComposition::CompositionColorBrush Brush(LoomColor color);
        std::shared_ptr<Title const> TitleOf(std::string const& title, bool right_to_left);
        winrt::UIComposition::CompositionPath TickMarks(double first, double gap, size_t count, double below) const;
        double Snapped(double value) const;
        double Whole(double value) const;
        KnobShape Knob(int state, bool on) const;
        void ForgetTitles();

        ControlLook look;
        double scale = 1;
        winrt::UIComposition::Compositor compositor;
        winrt::UIComposition::CompositionRoundedRectangleGeometry outline{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry body{ nullptr };
        winrt::UIComposition::CompositionEllipseGeometry thumb{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry mark{ nullptr };
        winrt::UIComposition::CompositionEllipseGeometry dot{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry box{ nullptr };
        winrt::UIComposition::CompositionEllipseGeometry circle{ nullptr };
        winrt::UIComposition::CompositionEllipseGeometry chosen{ nullptr };
        winrt::UIComposition::CompositionEllipseGeometry choosing{ nullptr };
        winrt::UIComposition::CompositionPath tick{ nullptr };
        winrt::UIComposition::CompositionPath dash{ nullptr };
        winrt::UIComposition::CompositionPath chevron{ nullptr };
        std::array<winrt::UIComposition::CompositionLinearGradientBrush, 2> dot_edge{ nullptr, nullptr };
        winrt::UIComposition::CompositionLinearGradientBrush thumb_edge{ nullptr };
        winrt::UIComposition::CompositionLinearGradientBrush tile_edge{ nullptr };
        winrt::UIComposition::CompositionEasingFunction linear{ nullptr };
        winrt::UIComposition::CompositionEasingFunction settles{ nullptr };
        winrt::UIComposition::CompositionEasingFunction slides{ nullptr };
        winrt::UIComposition::CompositionEasingFunction draws{ nullptr };
        winrt::UIComposition::CompositionEasingFunction sinks{ nullptr };
        winrt::UIComposition::CompositionEasingFunction springs{ nullptr };
        winrt::UIComposition::CompositionEasingFunction lands{ nullptr };

    private:
        winrt::UIComposition::CompositionLinearGradientBrush Edge(double top, double bottom, std::array<LoomColor, 2> const& colors, bool below);
        void EdgeThumb();

        winrt::com_ptr<ID2D1Factory1> m_factory;
        Paths m_paths;
        Titles m_draw;
        std::unordered_map<LoomColor, winrt::UIComposition::CompositionColorBrush> m_brushes;
        std::array<std::unordered_map<std::string, std::weak_ptr<Title const>>, 2> m_titles;
    };

    struct Glide
    {
        winrt::UIComposition::CompositionObject target{ nullptr };
        wchar_t const* property = nullptr;
        double by = 0;
        double from = 0;
        bool fades = false;
    };

    class ControlPicture
    {
    public:
        explicit ControlPicture(ControlKit& kit);

        ControlPicture(ControlPicture const&) = delete;
        ControlPicture& operator=(ControlPicture const&) = delete;

        winrt::UIComposition::ContainerVisual const& Root() const
        {
            return m_root;
        }

        void Take(LoomItem const& item);
        void Draw(double width, double height);
        void Restyle();
        void Redraw();
        void Rest();

        void Press(int part);
        void Hover(int part);
        void Follow(LoomItemFlags row);
        void Drag(double part);
        void Expect(double part);
        void Settle();

        LoomControlKind Kind() const
        {
            return m_kind;
        }

        bool Changes() const
        {
            return !m_disabled && m_kind != LOOM_CONTROL_PROGRESS && m_kind != LOOM_CONTROL_SPINNER;
        }

        bool Flips() const
        {
            return m_kind == LOOM_CONTROL_SWITCH || Follows();
        }

        bool Follows() const
        {
            return m_kind == LOOM_CONTROL_CHECK_BOX || m_kind == LOOM_CONTROL_RADIO_BUTTON;
        }

        bool RightToLeft() const
        {
            return m_right_to_left;
        }

        bool Steps() const
        {
            return m_step > 0 && m_min != m_max;
        }

        bool Dragged() const
        {
            return m_dragged;
        }

        void Land()
        {
            m_lands = true;
        }

        void Landed(uint64_t animation)
        {
            m_lands = false;
            m_landed = animation;
        }

        bool Lands() const
        {
            return m_lands;
        }

        bool Ignores(uint64_t animation) const
        {
            return m_dragged || m_lands || animation == m_landed;
        }

        double Value() const
        {
            return m_value;
        }

        LoomPoint Size() const
        {
            return { m_width, m_height };
        }

        Edges const& Around() const
        {
            return m_edges;
        }

        std::vector<Glide> const& Glides() const
        {
            return m_glides;
        }

        std::vector<std::string> const& Titles() const
        {
            return m_titles;
        }

        void Map(double& by, double& from) const;
        double Part() const;
        double Held(double value) const;
        double PartOf(double value) const;
        double ValueOf(double part) const;
        double Along(double x) const;
        int Titled(double x) const;

    private:
        struct Shown
        {
            winrt::UIComposition::ShapeVisual visual{ nullptr };
            std::vector<winrt::UIComposition::CompositionSpriteShape> shapes;
        };

        struct Label
        {
            std::shared_ptr<Title const> title;
            winrt::UIComposition::SpriteVisual visual{ nullptr };
            winrt::UIComposition::CompositionMaskBrush brush{ nullptr };
        };

        Shown Add(double width, double height, std::initializer_list<winrt::UIComposition::CompositionGeometry> geometries,
            winrt::UIComposition::ContainerVisual const& parent);
        winrt::UIComposition::CompositionRoundedRectangleGeometry Rounded(double width, double height, double radius) const;
        double Snapped(double value) const;
        void Build();
        void Arrange();
        void Retitle();
        void Retick();
        void Grip();
        void Tick(bool animates);
        void Place(double part);
        void Slide(double part);
        void Sink(bool pressed);
        void Put(Glide const& glide, double part);
        int State() const;
        int Mark() const;

        ControlKit& m_kit;
        winrt::UIComposition::ContainerVisual m_root{ nullptr };
        bool m_built = false;
        LoomControlKind m_kind = 0;
        bool m_right_to_left = false;
        double m_value = 0;
        bool m_mixed = false;
        bool m_remarks = false;
        double m_min = 0;
        double m_max = 0;
        double m_step = 0;
        double m_ticks = 0;
        LoomColor m_tint = 0;
        Edges m_edges;
        bool m_disabled = false;
        bool m_hovered = false;
        LoomItemFlags m_row = 0;
        int m_ticked = -1;
        std::vector<std::string> m_titles;
        double m_width = -1;
        double m_height = -1;
        double m_scale = 0;
        double m_part = 0;
        bool m_restyles = false;
        bool m_retitles = false;
        bool m_reticks = false;
        bool m_slides = false;
        bool m_dragged = false;
        bool m_lands = false;
        uint64_t m_landed = 0;
        int m_pressed = -1;
        int m_over = -1;
        int m_gripped = -1;
        std::vector<Glide> m_glides;
        std::vector<Label> m_labels;
        winrt::UIComposition::ContainerVisual m_moves{ nullptr };
        winrt::UIComposition::CompositionPathGeometry m_tick{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry m_first{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry m_second{ nullptr };
        std::vector<Shown> m_shown;
    };
}
