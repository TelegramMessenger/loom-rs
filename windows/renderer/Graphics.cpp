#include "Renderer.h"

#include <d2d1_3.h>
#include <d3d11_4.h>
#include <d3d11on12.h>
#include <d3d12.h>

namespace loom
{
    using namespace winrt::UIComposition;

    bool IsLoss(HRESULT result)
    {
        return result == DXGI_ERROR_DEVICE_REMOVED || result == DXGI_ERROR_DEVICE_RESET || result == D2DERR_RECREATE_TARGET;
    }

    bool EndDraw(winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop& surface)
    {
        constexpr auto device_replaced_while_drawing = HRESULT(0x80131509);
        HRESULT ended = surface.EndDraw();
        if (IsLoss(ended) || ended == device_replaced_while_drawing)
        {
            return false;
        }
        winrt::check_hresult(ended);
        return true;
    }

    CompositionDrawingSurface MakeSurface(
        CompositionGraphicsDevice const& device, uint32_t width, uint32_t height, winrt::GraphicsDirectX::DirectXPixelFormat format)
    {
        try
        {
            return device.CreateDrawingSurface({ float(width), float(height) }, format, winrt::GraphicsDirectX::DirectXAlphaMode::Premultiplied);
        }
        catch (winrt::hresult_error const& failed)
        {
            if (IsLoss(failed.code()))
            {
                return nullptr;
            }
            throw;
        }
    }

    bool Fill(Graphics const& graphics, CompositionDrawingSurface const& surface, uint32_t width, uint32_t height, void const* pixels,
        uint32_t stride)
    {
        if (!graphics.d3d)
        {
            return false;
        }
        auto interop = surface.as<winrt::UICompositionInterop::ICompositionDrawingSurfaceInterop>();
        winrt::com_ptr<IDXGISurface> target;
        POINT offset{};
        HRESULT began = interop->BeginDraw(nullptr, __uuidof(IDXGISurface), target.put_void(), &offset);
        if (IsLoss(began))
        {
            return false;
        }
        winrt::check_hresult(began);
        winrt::com_ptr<ID3D11Device> drawn;
        winrt::check_hresult(target->GetDevice(IID_PPV_ARGS(drawn.put())));
        bool same = drawn.as<::IUnknown>() == graphics.d3d.as<::IUnknown>();
        if (same)
        {
            winrt::com_ptr<ID2D1Factory> factory;
            graphics.device->GetFactory(factory.put());
            auto turns = factory.as<ID2D1Multithread>();
            winrt::com_ptr<ID3D11DeviceContext> context;
            graphics.d3d->GetImmediateContext(context.put());
            D3D11_BOX area{ UINT(offset.x), UINT(offset.y), 0, UINT(offset.x) + width, UINT(offset.y) + height, 1 };
            turns->Enter();
            context->UpdateSubresource(target.as<ID3D11Resource>().get(), 0, &area, pixels, stride, 0);
            turns->Leave();
        }
        return EndDraw(*interop) && same;
    }

    std::shared_ptr<Graphics> Graphics::Create(Compositor const& compositor, bool removable, D2D1_FACTORY_TYPE threads)
    {
        auto graphics = std::make_shared<Graphics>();
        graphics->removable = removable;
        winrt::check_hresult(D2D1CreateFactory(threads, graphics->factory.put()));
        graphics->imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
        graphics->Devices();
        auto interop = compositor.as<winrt::UICompositionInterop::ICompositorInterop>();
#ifdef WINUI3
        ICompositionGraphicsDevice device{ nullptr };
        winrt::check_hresult(interop->CreateGraphicsDevice(graphics->device.get(), &device));
        graphics->composition = device.as<CompositionGraphicsDevice>();
#else
        winrt::check_hresult(interop->CreateGraphicsDevice(graphics->device.get(),
            reinterpret_cast<winrt::UICompositionInterop::ICompositionGraphicsDevice**>(winrt::put_abi(graphics->composition))));
#endif
        graphics->Listen();
        return graphics;
    }

    std::shared_ptr<Graphics> Graphics::On(CompositionGraphicsDevice const& given, Compositor const& compositor)
    {
        if (given.Compositor() != compositor)
        {
            throw winrt::hresult_invalid_argument(L"The app's graphics device belongs to another compositor.");
        }
        auto graphics = std::make_shared<Graphics>();
        graphics->given = true;
        graphics->composition = given;
        winrt::check_hresult(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, graphics->factory.put()));
        graphics->imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
        graphics->Take();
        if (!graphics->d3d)
        {
            throw winrt::hresult_invalid_argument(L"The app's graphics device draws with something else than Direct2D on Direct3D 11.");
        }
        graphics->Listen();
        return graphics;
    }

    Graphics::~Graphics()
    {
        Forget();
        if (swaps)
        {
            composition.RenderingDeviceReplaced(swaps);
        }
    }

    void Graphics::Forget()
    {
        if (auto four = d3d ? d3d.try_as<ID3D11Device4>() : nullptr; four && cookie)
        {
            four->UnregisterDeviceRemoved(cookie);
        }
        cookie = 0;
        device = nullptr;
        d3d = nullptr;
        queue = nullptr;
        d3d12 = nullptr;
        fails = false;
    }

    void Graphics::Watch()
    {
        if (auto four = d3d.try_as<ID3D11Device4>())
        {
            four->RegisterDeviceRemovedEvent(removed.get(), &cookie);
        }
        if (Lost())
        {
            SetEvent(removed.get());
        }
    }

    void Graphics::Listen()
    {
        auto thread = winrt::UIDispatching::DispatcherQueue::GetForCurrentThread();
        swaps = composition.RenderingDeviceReplaced([graphics = weak_from_this(), thread](auto&&, auto&&) {
            thread.TryEnqueue([graphics] {
                if (auto here = graphics.lock())
                {
                    here->Swapped();
                }
            });
        });
    }

    void Graphics::Swapped()
    {
        if (given)
        {
            Take();
            if (!d3d)
            {
                SetEvent(removed.get());
            }
        }
        if (!Lost())
        {
            replaced();
        }
    }

    void Graphics::Take()
    {
        Forget();
        try
        {
            winrt::com_ptr<::IUnknown> drawn;
            auto interop = composition.as<winrt::UICompositionInterop::ICompositionGraphicsDeviceInterop>();
            winrt::check_hresult(interop->GetRenderingDevice(drawn.put()));
            device = drawn.as<ID2D1Device>();
            winrt::com_ptr<IDXGIDevice> lower;
            winrt::check_hresult(device.as<ID2D1Device2>()->GetDxgiDevice(lower.put()));
            d3d = lower.as<ID3D11Device>();
            Watch();
        }
        catch (...)
        {
            Forget();
        }
    }

    void Graphics::Devices()
    {
        Forget();
        if (removable)
        {
            winrt::com_ptr<ID3D12Device> twelve;
            winrt::check_hresult(D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(twelve.put())));
            D3D12_COMMAND_QUEUE_DESC description{};
            description.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
            winrt::com_ptr<ID3D12CommandQueue> commands;
            winrt::check_hresult(twelve->CreateCommandQueue(&description, IID_PPV_ARGS(commands.put())));
            IUnknown* queues[] = { commands.get() };
            winrt::check_hresult(
                D3D11On12CreateDevice(twelve.get(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, queues, 1, 0, d3d.put(), nullptr, nullptr));
            d3d12 = twelve;
            queue = commands;
            removable = false;
        }
        else
        {
            auto create = [&](D3D_DRIVER_TYPE type) {
                return D3D11CreateDevice(
                    nullptr, type, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, d3d.put(), nullptr, nullptr);
            };
            bool first = !composition;
            auto created = create(D3D_DRIVER_TYPE_HARDWARE);
            if (FAILED(created) && first)
            {
                created = create(D3D_DRIVER_TYPE_WARP);
            }
            winrt::check_hresult(created);
        }
        winrt::check_hresult(factory->CreateDevice(d3d.as<IDXGIDevice>().get(), device.put()));
        Watch();
    }

    bool Graphics::Lost() const
    {
        return fails || Removed();
    }

    bool Graphics::Removed() const
    {
        return !d3d || d3d->GetDeviceRemovedReason() != S_OK;
    }

    void Graphics::Lose()
    {
        if (!fails)
        {
            fails = true;
            SetEvent(removed.get());
        }
    }

    bool Graphics::Replace()
    {
        if (given)
        {
            if (!d3d)
            {
                Take();
            }
            if (Removed())
            {
                return false;
            }
            fails = false;
            replaced();
            return true;
        }
        try
        {
            Devices();
            auto interop = composition.as<winrt::UICompositionInterop::ICompositionGraphicsDeviceInterop>();
            winrt::check_hresult(interop->SetRenderingDevice(device.get()));
            return true;
        }
        catch (...)
        {
            d3d = nullptr;
            return false;
        }
    }

    void Graphics::Remove()
    {
        if (auto twelve = d3d12.try_as<ID3D12Device5>())
        {
            twelve->RemoveDevice();
        }
    }
}
