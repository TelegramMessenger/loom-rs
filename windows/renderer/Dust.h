#pragma once

#include <d2d1_1.h>
#include <winrt/base.h>

#include "UIFlavor.h"
#include "loom.h"

#include <cstdint>
#include <vector>

namespace loom
{
    class DustField
    {
    public:
        DustField(int32_t width, int32_t height, double scale, LoomColor color);

        void Render(uint32_t* pixels);

        int32_t Width() const
        {
            return m_width;
        }

        int32_t Height() const
        {
            return m_height;
        }

    private:
        struct Speck
        {
            float mx = 0, my = 0, md = 0, cnt = 0, fps = 0, lsec = 0, t = 0, x = 0, y = 0, dx = 0, dy = 0;
            float X = 0, Y = 0;
            float radius = 0;
            double opacity = 0;
        };

        void Reset(Speck& speck);
        static void Move(Speck& speck);
        static float Random(float from, float to);

        int32_t m_width;
        int32_t m_height;
        int m_percent;
        LoomColor m_color;
        std::vector<Speck> m_specks;
    };

    struct Dust
    {
        Dust(winrt::UIComposition::Compositor const& compositor, winrt::UIComposition::CompositionGraphicsDevice const& graphics,
            LoomRect const& at, double scale, LoomColor color);

        bool Draw();

        winrt::UIComposition::SpriteVisual visual{ nullptr };
        winrt::UIComposition::CompositionDrawingSurface surface{ nullptr };
        LoomRect at{};
        DustField field;
        std::vector<uint32_t> pixels;
        winrt::com_ptr<ID2D1Bitmap> bitmap;
        winrt::com_ptr<ID2D1Device> device;
    };
}
