#pragma once

#include <d2d1_1.h>
#include <winrt/base.h>

#include "loom.h"

namespace loom
{
    struct Box
    {
        double width = 0;
        double height = 0;
        double corners[4] = {};
        double border[4] = {};
        double dash = 0;
        double gap = 0;
        double dash_start = 0;
        LoomColor background = 0;
        LoomColor line = 0;
        bool clips = false;
        bool inside = false;
        bool shaded = false;

        bool Rounded() const;
        bool Bordered() const;
        bool Inside() const;
        bool UniformCorners() const;
        bool UniformBorder() const;
        bool Dashed() const;
        bool Plain() const;
        bool Solid() const;
    };

    Box BoxOf(LoomItem const& item);
    bool SameLook(Box const& a, Box const& b);

    winrt::com_ptr<ID2D1PathGeometry> OuterPath(ID2D1Factory* factory, Box const& box, bool stable = false);
    winrt::com_ptr<ID2D1PathGeometry> InnerPath(ID2D1Factory* factory, Box const& box, bool stable = false);
    winrt::com_ptr<ID2D1PathGeometry> RingPath(ID2D1Factory* factory, Box const& box, bool stable = false);
    winrt::com_ptr<ID2D1PathGeometry> AroundPath(ID2D1Factory* factory, Box const& box, bool inner, double reach, bool stable = false);
    winrt::com_ptr<ID2D1PathGeometry> MiddlePath(ID2D1Factory* factory, Box const& box, bool stable = false);
    winrt::com_ptr<ID2D1StrokeStyle> DashStroke(ID2D1Factory* factory, Box const& box);
    void DrawBox(ID2D1RenderTarget* target, ID2D1Factory* factory, ID2D1SolidColorBrush* brush, Box const& box);
    D2D1_COLOR_F ColorOf(LoomColor color);
}
