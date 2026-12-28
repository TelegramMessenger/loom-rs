#include "Renderer.h"

#include <utility>

namespace loom
{
    using namespace winrt::UIComposition;

    WindowRenderer::WindowRenderer(Compositor const& compositor, double scale, std::shared_ptr<Graphics> graphics, Images images) :
        m_compositor(compositor),
        m_scale(scale), m_graphics(std::move(graphics)), m_factory(m_graphics->factory.get()), m_images(std::move(images)), m_clock(compositor)
    {
        m_linear = m_compositor.CreateLinearEasingFunction();
        m_step = m_compositor.CreateStepEasingFunction();
        try
        {
            m_compositor.CreateAnimationController();
            m_controls = true;
        }
        catch (winrt::hresult_error const&)
        {
        }
        m_replaced = m_graphics->composition.RenderingDeviceReplaced([this](auto&&, auto&&) {
            m_lost = false;
            Repaint();
        });
    }

    void WindowRenderer::Repaint()
    {
        auto wiped = Renderer::Wipe(m_pages);
        m_glyph_names.clear();
        for (size_t i = 0; i < m_pages.size(); ++i)
        {
            m_pages[i]->Replaced(wiped[i]);
        }
    }

    WindowRenderer::~WindowRenderer()
    {
        try
        {
            m_graphics->composition.RenderingDeviceReplaced(m_replaced);
        }
        catch (...)
        {
        }
    }

    void WindowRenderer::Rescale(double scale)
    {
        if (scale == m_scale)
        {
            return;
        }
        m_scale = scale;
        m_blurs.clear();
        auto wiped = Renderer::Wipe(m_pages);
        for (size_t i = 0; i < m_pages.size(); ++i)
        {
            m_pages[i]->Rescaled(wiped[i]);
        }
    }

    void WindowRenderer::Rebind()
    {
        std::vector<std::vector<Renderer::Node*>> playing;
        for (auto* page : m_pages)
        {
            playing.push_back(page->UnbindAll());
        }
        for (size_t i = 0; i < m_pages.size(); ++i)
        {
            m_pages[i]->BindAll(playing[i]);
        }
    }

    void WindowRenderer::Paths(PathWay way)
    {
        m_paths = way;
    }

    size_t WindowRenderer::BrushCount() const
    {
        return m_colors.size() + m_shared.size();
    }

    size_t WindowRenderer::SurfaceCount() const
    {
        return m_surfaces;
    }

    size_t WindowRenderer::PathAnimationCount() const
    {
        return m_path_animations;
    }

    size_t WindowRenderer::CreatedCount() const
    {
        return m_created;
    }
}
