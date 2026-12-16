#pragma once

#include "Text.h"
#include "UIFlavor.h"
#include "loom.h"

#include <array>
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
        LoomColor thumb = 0;
        LoomColor line = 0;
        LoomColor frame = 0;
        LoomColor frame_line = 0;
        LoomColor tile = 0;
        LoomColor hovered = 0;
        LoomColor pressed = 0;
        bool edge_below = false;
        bool animates = true;
        bool right_to_left = false;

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

    using Titles = std::function<std::shared_ptr<Title const>(std::string const& title)>;

    LoomPoint ControlSize(LoomControl const& control, Texts& texts, double max_width);

    class ControlKit
    {
    public:
        ControlKit(winrt::UIComposition::Compositor const& compositor, Titles titles);

        void Set(ControlLook const& look);
        winrt::UIComposition::CompositionColorBrush Brush(LoomColor color);
        std::shared_ptr<Title const> TitleOf(std::string const& title);
        void ForgetTitles();

        ControlLook look;
        double scale = 1;
        winrt::UIComposition::Compositor compositor;
        winrt::UIComposition::CompositionRoundedRectangleGeometry outline{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry body{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry thumb{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry mark{ nullptr };
        winrt::UIComposition::CompositionEllipseGeometry dot{ nullptr };
        winrt::UIComposition::CompositionLinearGradientBrush thumb_edge{ nullptr };
        winrt::UIComposition::CompositionLinearGradientBrush tile_edge{ nullptr };
        winrt::UIComposition::CompositionEasingFunction linear{ nullptr };
        winrt::UIComposition::CompositionEasingFunction settles{ nullptr };
        winrt::UIComposition::CompositionEasingFunction slides{ nullptr };

    private:
        winrt::UIComposition::CompositionLinearGradientBrush Edge(double top, double bottom);

        Titles m_draw;
        std::unordered_map<LoomColor, winrt::UIComposition::CompositionColorBrush> m_brushes;
        std::unordered_map<std::string, std::weak_ptr<Title const>> m_titles;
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

        void Map(double& by, double& from) const;
        double Part() const;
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
        void Grip();
        void Place(double part);
        void Slide(double part);
        void Put(Glide const& glide, double part);
        int State() const;

        ControlKit& m_kit;
        winrt::UIComposition::ContainerVisual m_root{ nullptr };
        bool m_built = false;
        LoomControlKind m_kind = 0;
        double m_value = 0;
        double m_min = 0;
        double m_max = 0;
        double m_step = 0;
        LoomColor m_tint = 0;
        Edges m_edges;
        bool m_disabled = false;
        bool m_hovered = false;
        std::vector<std::string> m_titles;
        double m_width = -1;
        double m_height = -1;
        double m_scale = 0;
        double m_part = 0;
        bool m_restyles = false;
        bool m_retitles = false;
        bool m_slides = false;
        bool m_dragged = false;
        int m_pressed = -1;
        int m_over = -1;
        int m_gripped = -1;
        std::vector<Glide> m_glides;
        std::vector<Label> m_labels;
        winrt::UIComposition::ContainerVisual m_moves{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry m_first{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry m_second{ nullptr };
        std::vector<Shown> m_shown;
    };
}
