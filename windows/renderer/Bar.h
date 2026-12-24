#pragma once

#include "UIFlavor.h"
#include "loom.h"

#include <d2d1_1.h>

#include <array>
#include <functional>
#include <winrt/base.h>

namespace loom
{
    struct BarLook
    {
        LoomColor track = 0xfff9f9f9;
        LoomColor thumb = 0x72000000;
        LoomColor hovered = 0x9e000000;
        bool always = false;
        bool animates = true;

        static BarLook Dark()
        {
            return { 0xff2c2c2c, 0x8bffffff, 0xc5ffffff };
        }
    };

    struct BarFrame
    {
        bool across = false;
        bool left = false;
        double width = 0;
        double height = 0;
        double min = 0;
        double max = 0;
        double start = 0;
        double end = 0;
        double scale = 1;

        bool operator==(BarFrame const&) const = default;
    };

    enum class BarPart
    {
        None,
        Back,
        Before,
        Thumb,
        After,
        Forward,
    };

    class BarKit
    {
    public:
        using Paths = std::function<winrt::UIComposition::CompositionPath(winrt::com_ptr<ID2D1PathGeometry> const&)>;

        BarKit(winrt::UIComposition::Compositor const& compositor, ID2D1Factory1* factory, Paths const& paths);
        void Set(BarLook const& look);

        BarLook look;
        float ascent = 0;
        winrt::UIComposition::Compositor compositor;
        winrt::UIComposition::CompositionColorBrush track{ nullptr };
        winrt::UIComposition::CompositionColorBrush thumb{ nullptr };
        winrt::UIComposition::CompositionColorBrush hovered{ nullptr };
        std::array<winrt::UIComposition::CompositionPathGeometry, 4> arrows{ nullptr, nullptr, nullptr, nullptr };
        std::array<winrt::UIComposition::ScalarKeyFrameAnimation, 4> hides{ nullptr, nullptr, nullptr, nullptr };
        std::array<winrt::UIComposition::ScalarKeyFrameAnimation, 2> fades{ nullptr, nullptr };
        std::array<winrt::UIComposition::ScalarKeyFrameAnimation, 2> widens{ nullptr, nullptr };
    };

    class Bar
    {
    public:
        Bar(BarKit const& kit, winrt::UIComposition::ContainerVisual const& content);

        winrt::UIComposition::ContainerVisual const& Root() const
        {
            return m_root;
        }

        void Set(BarFrame const& frame);
        void Restyle();
        void Show(bool mouse, bool stays, bool ended = false);
        void Hover(double x, double y);
        void Leave();
        BarPart At(double x, double y, double at) const;
        void Hold(BarPart part);
        double Along(double x, double y) const;
        double Dragged(double by) const;

        static constexpr size_t Visuals = 4;

    private:
        void Widen(bool wide);
        void Lay();
        void Aim(int arrow);
        double Round(double value) const;

        BarKit const& m_kit;
        winrt::UIComposition::ContainerVisual m_content;
        winrt::UIComposition::ContainerVisual m_root{ nullptr };
        winrt::UIComposition::ShapeVisual m_wide{ nullptr };
        winrt::UIComposition::ShapeVisual m_thumb{ nullptr };
        winrt::UIComposition::SpriteVisual m_touch{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry m_track{ nullptr };
        winrt::UIComposition::CompositionRoundedRectangleGeometry m_line{ nullptr };
        std::array<winrt::UIComposition::CompositionSpriteShape, 2> m_arrows{ nullptr, nullptr };
        winrt::UIComposition::CompositionPropertySet m_values{ nullptr };
        BarFrame m_frame;
        double m_x = 0;
        double m_y = 0;
        double m_length = 0;
        double m_thumb_length = 0;
        double m_travel = 0;
        bool m_laid = false;
        bool m_fits = false;
        bool m_mouse = false;
        bool m_over = false;
        bool m_stays = false;
        int m_aimed = -1;
        BarPart m_held = BarPart::None;
        double m_started = 0;
        double m_ends = 0;
    };
}
