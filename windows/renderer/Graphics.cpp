#include "Renderer.h"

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
        winrt::com_ptr<ID3D11DeviceContext> context;
        graphics.d3d->GetImmediateContext(context.put());
        D3D11_BOX area{ UINT(offset.x), UINT(offset.y), 0, UINT(offset.x) + width, UINT(offset.y) + height, 1 };
        context->UpdateSubresource(target.as<ID3D11Resource>().get(), 0, &area, pixels, stride, 0);
        HRESULT ended = interop->EndDraw();
        if (IsLoss(ended))
        {
            return false;
        }
        winrt::check_hresult(ended);
        return true;
    }

    std::shared_ptr<Graphics> Graphics::Create(Compositor const& compositor, bool removable)
    {
        auto graphics = std::make_shared<Graphics>();
        graphics->removable = removable;
        winrt::check_hresult(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, graphics->factory.put()));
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
        return graphics;
    }

    Graphics::~Graphics()
    {
        if (auto four = d3d ? d3d.try_as<ID3D11Device4>() : nullptr; four && cookie)
        {
            four->UnregisterDeviceRemoved(cookie);
        }
    }

    void Graphics::Devices()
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
        if (auto four = d3d.try_as<ID3D11Device4>())
        {
            four->RegisterDeviceRemovedEvent(removed.get(), &cookie);
        }
    }

    bool Graphics::Lost() const
    {
        return fails || !d3d || d3d->GetDeviceRemovedReason() != S_OK;
    }

    void Graphics::Lose()
    {
        if (!Lost())
        {
            fails = true;
            SetEvent(removed.get());
        }
    }

    bool Graphics::Replace()
    {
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
