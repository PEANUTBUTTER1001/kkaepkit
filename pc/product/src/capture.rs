use std::mem::ManuallyDrop;
use windows::{
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGIDevice},
        },
        System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        System::WinRT::{Direct3D11::*, Graphics::Capture::*},
    },
    core::*,
};

pub struct Capture {
    w: u32,
    h: u32,
    source: (i32, i32),
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    pub device: ID3D11Device,
    context: ID3D11DeviceContext,
    enumeration: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}
impl Capture {
    pub fn gpu(&self) -> Result<String> {
        unsafe {
            let d = self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()?;
            Ok(String::from_utf16_lossy(&d.Description)
                .trim_end_matches(char::from(0))
                .to_string())
        }
    }

    pub fn start(hwnd: HWND, w: u32, h: u32) -> Result<Self> {
        unsafe {
            let factory: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
            let item: GraphicsCaptureItem = factory.CreateForWindow(hwnd)?;
            let size = item.Size()?;
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )?;
            let device = dev.unwrap();
            let context = ctx.unwrap();
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let dx: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &dx,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                size,
            )?;
            let session = pool.CreateCaptureSession(&item)?;
            session.SetIsCursorCaptureEnabled(false)?;
            let video: ID3D11VideoDevice = device.cast()?;
            let rate = DXGI_RATIONAL {
                Numerator: 30,
                Denominator: 1,
            };
            let enumeration =
                video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameRate: rate,
                    OutputFrameRate: rate,
                    InputWidth: size.Width as _,
                    InputHeight: size.Height as _,
                    OutputWidth: w,
                    OutputHeight: h,
                    ..Default::default()
                })?;
            let processor = video.CreateVideoProcessor(&enumeration, 0)?;
            session.StartCapture()?;
            Ok(Self {
                w,
                h,
                source: (size.Width, size.Height),
                device,
                context,
                pool,
                session,
                enumeration,
                processor,
            })
        }
    }
    pub fn frame(&self) -> Result<Option<Direct3D11CaptureFrame>> {
        let mut latest = None;
        for _ in 0..3 {
            match self.pool.TryGetNextFrame() {
                Ok(f) => {
                    let size = f.ContentSize()?;
                    if (size.Width, size.Height) != self.source {
                        return Err(Error::new(E_ABORT, "size changed"));
                    }
                    latest = Some(f)
                }
                Err(e) if e.code() == HRESULT(0) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(latest)
    }
    pub fn aspect(&self) -> (i32, i32) {
        self.source
    }
    pub fn convert(&self, frame: &Direct3D11CaptureFrame) -> Result<ID3D11Texture2D> {
        unsafe {
            let texture: ID3D11Texture2D = frame
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()?;
            let video: ID3D11VideoDevice = self.device.cast()?;
            let ctx: ID3D11VideoContext = self.context.cast()?;
            let mut output = None;
            self.device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: self.w,
                    Height: self.h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_NV12,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as _,
                    ..Default::default()
                },
                None,
                Some(&mut output),
            )?;
            let output = output.unwrap();
            let (mut input_view, mut output_view) = (None, None);
            video.CreateVideoProcessorInputView(
                &texture,
                &self.enumeration,
                &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut input_view),
            )?;
            video.CreateVideoProcessorOutputView(
                &output,
                &self.enumeration,
                &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut output_view),
            )?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(input_view),
                ..Default::default()
            };
            let result = ctx.VideoProcessorBlt(
                &self.processor,
                &output_view.unwrap(),
                0,
                std::slice::from_ref(&stream),
            );
            ManuallyDrop::drop(&mut stream.pInputSurface);
            result?;
            Ok(output)
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
pub fn now() -> u64 {
    unsafe {
        let (mut ticks, mut freq) = (0, 0);
        let _ = QueryPerformanceCounter(&mut ticks);
        let _ = QueryPerformanceFrequency(&mut freq);
        (ticks as u128 * 1000000 / freq.max(1) as u128) as u64
    }
}
