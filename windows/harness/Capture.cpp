#include "Shared.h"

#include <d3d11.h>
#include <dxgi.h>
#include <wincodec.h>
#include <windows.graphics.directx.direct3d11.interop.h>
#include <winrt/Windows.Graphics.Capture.h>
#include <winrt/Windows.Graphics.DirectX.Direct3D11.h>

#include <cstring>

namespace loom::harness
{
    namespace
    {
        namespace Capturing = winrt::Windows::Graphics::Capture;
        namespace Direct3D = winrt::Windows::Graphics::DirectX::Direct3D11;

        struct Device
        {
            winrt::com_ptr<ID3D11Device> d3d;
            Direct3D::IDirect3DDevice device{ nullptr };
        };

        Device CreateDevice()
        {
            Device device;
            winrt::check_hresult(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0,
                D3D11_SDK_VERSION, device.d3d.put(), nullptr, nullptr));
            winrt::com_ptr<::IInspectable> inspectable;
            winrt::check_hresult(CreateDirect3D11DeviceFromDXGIDevice(device.d3d.as<IDXGIDevice>().get(), inspectable.put()));
            device.device = inspectable.as<Direct3D::IDirect3DDevice>();
            return device;
        }

        Picture Read(Device& device, Capturing::Direct3D11CaptureFrame const& frame, uint32_t width, uint32_t height)
        {
            auto access = frame.Surface().as<::Windows::Graphics::DirectX::Direct3D11::IDirect3DDxgiInterfaceAccess>();
            winrt::com_ptr<ID3D11Texture2D> texture;
            winrt::check_hresult(access->GetInterface(IID_PPV_ARGS(texture.put())));
            D3D11_TEXTURE2D_DESC description{};
            texture->GetDesc(&description);
            description.Usage = D3D11_USAGE_STAGING;
            description.BindFlags = 0;
            description.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
            description.MiscFlags = 0;
            winrt::com_ptr<ID3D11Texture2D> staging;
            winrt::check_hresult(device.d3d->CreateTexture2D(&description, nullptr, staging.put()));
            winrt::com_ptr<ID3D11DeviceContext> context;
            device.d3d->GetImmediateContext(context.put());
            context->CopyResource(staging.get(), texture.get());
            D3D11_MAPPED_SUBRESOURCE mapped{};
            winrt::check_hresult(context->Map(staging.get(), 0, D3D11_MAP_READ, 0, &mapped));
            Picture picture{ width, height, std::vector<uint32_t>(size_t(width) * height) };
            uint32_t rows = std::min(height, description.Height);
            uint32_t columns = std::min(width, description.Width);
            for (uint32_t y = 0; y < rows; ++y)
            {
                std::memcpy(picture.pixels.data() + size_t(y) * width, static_cast<uint8_t const*>(mapped.pData) + size_t(y) * mapped.RowPitch,
                    size_t(columns) * 4);
            }
            context->Unmap(staging.get(), 0);
            return picture;
        }
    }

    Picture Capture(winrt::Windows::UI::Composition::Visual const& visual, uint32_t width, uint32_t height)
    {
        auto device = CreateDevice();
        auto item = Capturing::GraphicsCaptureItem::CreateFromVisual(visual);
        auto pool = Capturing::Direct3D11CaptureFramePool::CreateFreeThreaded(device.device,
            winrt::Windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, item.Size());
        auto session = pool.CreateCaptureSession(item);
        session.StartCapture();
        auto deadline = GetTickCount64() + 60'000;
        while (GetTickCount64() < deadline)
        {
            Pump();
            if (auto frame = pool.TryGetNextFrame())
            {
                auto picture = Read(device, frame, width, height);
                session.Close();
                pool.Close();
                return picture;
            }
            Sleep(1);
        }
        session.Close();
        pool.Close();
        throw winrt::hresult_error(HRESULT_FROM_WIN32(ERROR_TIMEOUT), L"the capture sent no frame in 60 seconds");
    }

    uint64_t Watch(winrt::Windows::UI::Composition::Visual const& visual, double seconds)
    {
        auto device = CreateDevice();
        auto item = Capturing::GraphicsCaptureItem::CreateFromVisual(visual);
        auto pool = Capturing::Direct3D11CaptureFramePool::CreateFreeThreaded(device.device,
            winrt::Windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size());
        auto session = pool.CreateCaptureSession(item);
        session.StartCapture();
        uint64_t frames = 0;
        auto until = GetTickCount64() + uint64_t(seconds * 1000);
        while (GetTickCount64() < until)
        {
            Pump();
            while (auto frame = pool.TryGetNextFrame())
            {
                frame.Close();
                ++frames;
            }
            Sleep(1);
        }
        session.Close();
        pool.Close();
        return frames;
    }

    void SavePng(Picture const& picture, std::wstring const& path)
    {
        auto imaging = winrt::create_instance<IWICImagingFactory>(CLSID_WICImagingFactory);
        winrt::com_ptr<IWICStream> stream;
        winrt::check_hresult(imaging->CreateStream(stream.put()));
        winrt::check_hresult(stream->InitializeFromFilename(path.c_str(), GENERIC_WRITE));
        winrt::com_ptr<IWICBitmapEncoder> encoder;
        winrt::check_hresult(imaging->CreateEncoder(GUID_ContainerFormatPng, nullptr, encoder.put()));
        winrt::check_hresult(encoder->Initialize(stream.get(), WICBitmapEncoderNoCache));
        winrt::com_ptr<IWICBitmapFrameEncode> frame;
        winrt::check_hresult(encoder->CreateNewFrame(frame.put(), nullptr));
        winrt::check_hresult(frame->Initialize(nullptr));
        winrt::check_hresult(frame->SetSize(picture.width, picture.height));
        WICPixelFormatGUID format = GUID_WICPixelFormat32bppPBGRA;
        winrt::check_hresult(frame->SetPixelFormat(&format));
        winrt::check_hresult(frame->WritePixels(picture.height, picture.width * 4, picture.width * picture.height * 4,
            reinterpret_cast<BYTE*>(const_cast<uint32_t*>(picture.pixels.data()))));
        winrt::check_hresult(frame->Commit());
        winrt::check_hresult(encoder->Commit());
    }
}
