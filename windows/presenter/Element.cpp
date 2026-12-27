#include "Presenter.h"

#include <algorithm>
#include <iterator>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

namespace
{
    struct Element : winrt::UIControls::PanelT<Element, winrt::non_agile>
    {
        Element() : presenter(static_cast<winrt::UIControls::Panel const&>(*this))
        {
        }

        winrt::hstring GetRuntimeClassName() const
        {
            return winrt::hstring(winrt::name_of<winrt::UIControls::Panel>());
        }

        winrt::Windows::Foundation::Size MeasureOverride(winrt::Windows::Foundation::Size const& available)
        {
            return presenter.Measure(available);
        }

        winrt::Windows::Foundation::Size ArrangeOverride(winrt::Windows::Foundation::Size const& size)
        {
            return presenter.Arrange(size);
        }

        winrt::UIPeers::AutomationPeer OnCreateAutomationPeer()
        {
            return presenter.Peer();
        }

        static void final_release(std::unique_ptr<Element>&& self)
        {
            self->AddRef();
            if (GetCurrentThreadId() == self->thread)
            {
                return;
            }
            auto queue = self->queue;
            queue.TryEnqueue([made = self.release()] { delete made; });
        }

        winrt::UIDispatching::DispatcherQueue queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread();
        DWORD thread = GetCurrentThreadId();
        loom::Presenter presenter;
    };

    loom::Presenter& Of(LoomPresenter* presenter)
    {
        return *reinterpret_cast<loom::Presenter*>(presenter);
    }

    template <typename Body> LoomStatus Guarded(Body const& body) noexcept
    {
        try
        {
            return body();
        }
        catch (...)
        {
            return LOOM_FAILED;
        }
    }
}

extern "C"
{
    LoomStatus loom_presenter_fonts(LoomString folder, LoomString const* files, size_t count)
    {
        return Guarded([&] {
            auto wide = [](LoomString text) { return std::wstring(winrt::to_hstring(std::string_view(text.data, text.size))); };
            std::vector<std::wstring> paths;
            std::transform(files, files + count, std::back_inserter(paths), wide);
            return LoomStatus(loom::Fonts::Use(wide(folder), paths) ? LOOM_OK : LOOM_BAD_CALL);
        });
    }

    LoomStatus loom_presenter_create(LoomPresenter** presenter, void** element)
    {
        return Guarded([&] {
            auto made = winrt::make_self<Element>();
            made->presenter.Begin();
            *presenter = reinterpret_cast<LoomPresenter*>(&made->presenter);
            *element = winrt::detach_abi(made.as<winrt::Windows::Foundation::IInspectable>());
            return LoomStatus(LOOM_OK);
        });
    }

    LoomStatus loom_presenter_open(LoomPresenter* presenter, LoomPage const* page, LoomApp const* app, LoomPresenterApp const* host,
        LoomContext** context, LoomRoot* root, LoomPort* port)
    {
        return Guarded([&] {
            auto const& engine = Of(presenter).Shown();
            auto status = Of(presenter).Open(page, *app, host ? *host : LoomPresenterApp{});
            *context = engine ? engine.Context() : nullptr;
            *root = engine ? engine.Root() : 0;
            *port = engine.PortId();
            return status;
        });
    }

    LoomStatus loom_presenter_environment(LoomPresenter* presenter, LoomEnvironment const* environment, LoomRootSettings const* settings)
    {
        return Guarded([&] { return Of(presenter).Environment(*environment, *settings); });
    }

    LoomStatus loom_presenter_materials(LoomPresenter* presenter, LoomPresenterMaterial const* materials, size_t count)
    {
        return Guarded([&] { return Of(presenter).Materials(materials, count); });
    }

    void loom_presenter_refresh(LoomPresenter* presenter)
    {
        Guarded([&] {
            Of(presenter).Refresh();
            return LoomStatus(LOOM_OK);
        });
    }

    LoomStatus loom_presenter_scroll(LoomPresenter* presenter, void** properties)
    {
        return Guarded([&] {
            *properties = winrt::detach_abi(Of(presenter).Scroll().as<winrt::Windows::Foundation::IInspectable>());
            return LoomStatus(LOOM_OK);
        });
    }

    double loom_presenter_scrolled(LoomPresenter* presenter)
    {
        return Of(presenter).Scrolled();
    }

    void loom_presenter_scroll_to(LoomPresenter* presenter, double position)
    {
        Guarded([&] {
            Of(presenter).ScrollTo(position);
            return LoomStatus(LOOM_OK);
        });
    }

    void loom_presenter_close(LoomPresenter* presenter)
    {
        Guarded([&] {
            Of(presenter).Close();
            return LoomStatus(LOOM_OK);
        });
    }

    size_t loom_presenter_spoken(LoomPresenter* presenter, LoomSpoken const** spoken, LoomId* focused, uint32_t* focused_part)
    {
        return Of(presenter).Spoken(*spoken, *focused, *focused_part);
    }

    LoomPointerFlags loom_presenter_pretend_pointer(LoomPresenter* presenter, LoomPointerKind kind, LoomPointerAction action, LoomButton button,
        LoomModifiers modifiers, LoomPoint at, LoomPoint wheel, bool handled)
    {
        return Of(presenter).Pretend(kind, action, button, modifiers, at, wheel, handled);
    }

    LoomPresenter* loom_presenter_choosing(LoomPresenter* presenter)
    {
        return Of(presenter).Choosing();
    }
}
