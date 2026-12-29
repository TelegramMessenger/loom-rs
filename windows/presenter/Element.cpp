#include "Element.h"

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
        explicit Element(std::shared_ptr<loom::WindowPart> window) : presenter(static_cast<winrt::UIControls::Panel const&>(*this), std::move(window))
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

    struct WindowHandle
    {
        std::shared_ptr<loom::WindowPart> window;
        winrt::UIDispatching::DispatcherQueue queue = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread();
        DWORD thread = GetCurrentThreadId();
    };

    loom::ContextPart& Of(LoomPresenterContext* context)
    {
        return *reinterpret_cast<loom::ContextPart*>(context);
    }

    WindowHandle& Of(LoomPresenterWindow* window)
    {
        return *reinterpret_cast<WindowHandle*>(window);
    }

    loom::Presenter& Of(LoomPresenter* presenter)
    {
        return *reinterpret_cast<loom::Presenter*>(presenter);
    }

    thread_local std::string why;

    std::string Told()
    {
        try
        {
            throw;
        }
        catch (winrt::hresult_error const& error)
        {
            return winrt::to_string(error.message());
        }
        catch (std::exception const& error)
        {
            return error.what();
        }
        catch (...)
        {
            return "the presenter failed";
        }
    }

    template <typename Body> LoomStatus Guarded(Body const& body) noexcept
    {
        why.clear();
        try
        {
            return body();
        }
        catch (...)
        {
            why = Told();
            return LOOM_FAILED;
        }
    }
}

namespace loom
{
    MadeElement MakeElement(std::shared_ptr<WindowPart> window)
    {
        auto made = winrt::make_self<Element>(std::move(window));
        made->presenter.Begin();
        return { &made->presenter, *made };
    }
}

extern "C"
{
    LoomString loom_presenter_error(void)
    {
        return { why.data(), why.size() };
    }

    LoomStatus loom_presenter_fonts(LoomString folder, LoomString const* files, size_t count)
    {
        return Guarded([&] {
            auto wide = [](LoomString text) { return std::wstring(winrt::to_hstring(std::string_view(text.data, text.size))); };
            std::vector<std::wstring> paths;
            std::transform(files, files + count, std::back_inserter(paths), wide);
            return LoomStatus(loom::Fonts::Use(wide(folder), paths) ? LOOM_OK : LOOM_BAD_CALL);
        });
    }

    LoomStatus loom_presenter_window_create(LoomPresenterContext* with, LoomPresenterOwner const* owner, LoomRootSettings const* settings,
        LoomPresenterContext** context, LoomPresenterWindow** window)
    {
        return Guarded([&] {
            auto shared = with ? Of(with).shared_from_this() : std::make_shared<loom::ContextPart>(owner ? *owner : LoomPresenterOwner{});
            LoomRootSettings plain{};
            plain.halves_up = true;
            auto made = std::make_unique<WindowHandle>();
            made->window = std::make_shared<loom::WindowPart>(shared, settings ? *settings : plain);
            if (shared->Handle() && !shared->Refuses())
            {
                if (auto status = made->window->Root(); status != LOOM_OK)
                {
                    return status;
                }
            }
            *context = reinterpret_cast<LoomPresenterContext*>(shared.get());
            *window = reinterpret_cast<LoomPresenterWindow*>(made.release());
            return LoomStatus(LOOM_OK);
        });
    }

    void loom_presenter_window_free(LoomPresenterWindow* window)
    {
        Guarded([&] {
            auto free = [handle = &Of(window)] {
                std::unique_ptr<WindowHandle> held(handle);
                loom::WindowPart::LetGo(std::move(held->window));
            };
            if (GetCurrentThreadId() == Of(window).thread)
            {
                free();
            }
            else
            {
                auto queue = Of(window).queue;
                queue.TryEnqueue(free);
            }
            return LoomStatus(LOOM_OK);
        });
    }

    LoomStatus loom_presenter_window_theme(
        LoomPresenterWindow* window, LoomEnvironment const* environment, LoomPresenterMaterial const* materials, size_t count)
    {
        return Guarded([&] {
            auto owned = loom::LooksOf(materials, count);
            return owned ? Of(window).window->Theme(*environment, std::move(*owned)) : LoomStatus(LOOM_BAD_CALL);
        });
    }

    LoomStatus loom_presenter_window_values(LoomPresenterWindow* window, LoomField const* values, size_t count)
    {
        return Guarded([&] { return Of(window).window->Values(values, count); });
    }

    LoomStatus loom_presenter_graphics(LoomPresenterContext* context, void* (*graphics)(void* context, void* compositor))
    {
        return Guarded([&] {
            Of(context).AskForGraphics(graphics);
            return LoomStatus(LOOM_OK);
        });
    }

    LoomStatus loom_presenter_begin(LoomPresenterContext* context, LoomApp const* app, LoomPresenterAssets const* assets, LoomContext** engine)
    {
        return Guarded([&] {
            auto status = Of(context).Begin(*app, assets ? *assets : LoomPresenterAssets{});
            *engine = Of(context).Handle();
            return status;
        });
    }

    LoomStatus loom_presenter_surroundings(LoomPresenterContext* context, LoomPresenterSurroundings const* surroundings)
    {
        return Guarded([&] { return Of(context).Surround(*surroundings); });
    }

    bool loom_presenter_ready(LoomPresenterContext* context, LoomPort port)
    {
        bool ready = false;
        Guarded([&] {
            ready = Of(context).Ready(port);
            return LoomStatus(LOOM_OK);
        });
        return ready;
    }

    LoomPresenterState loom_presenter_state(LoomPresenterContext* context, LoomPort port)
    {
        return (Of(context).Refuses(port) ? LOOM_PRESENTER_REFUSES : 0) | (Of(context).Draws() ? LOOM_PRESENTER_DRAWS : 0);
    }

    void loom_presenter_later(LoomPresenterContext* context, LoomPort port, void (*run)(void* state), void* state)
    {
        Guarded([&] {
            Of(context).Later(port, [run, state] { run(state); });
            return LoomStatus(LOOM_OK);
        });
    }

    LoomStatus loom_presenter_create(LoomPresenterWindow* window, LoomPresenter** presenter, void** element)
    {
        return Guarded([&] {
            auto made = loom::MakeElement(Of(window).window);
            *presenter = reinterpret_cast<LoomPresenter*>(made.presenter);
            *element = winrt::detach_abi(made.element.as<winrt::Windows::Foundation::IInspectable>());
            return LoomStatus(LOOM_OK);
        });
    }

    LoomStatus loom_presenter_open(LoomPresenter* presenter, LoomPage const* page, uint64_t tag, LoomPresenterApp const* host, LoomRoot* root,
        LoomPort* port)
    {
        return Guarded([&] {
            *root = 0;
            *port = 0;
            if (!tag)
            {
                return LoomStatus(LOOM_BAD_CALL);
            }
            auto status = Of(presenter).Open(page, tag, host ? *host : LoomPresenterApp{});
            if (status == LOOM_OK)
            {
                *root = Of(presenter).Window().Id();
                *port = Of(presenter).Shown().Id();
            }
            return status;
        });
    }

    LoomStatus loom_presenter_environment(LoomPresenter* presenter, LoomEnvironment const* environment)
    {
        return Guarded([&] { return Of(presenter).Environment(*environment); });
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

    LoomStatus loom_presenter_largest(LoomPresenter* presenter, double width, double height)
    {
        return Guarded([&] { return Of(presenter).Limit({ width, height }); });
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
