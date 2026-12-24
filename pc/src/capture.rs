use std::{
    mem::ManuallyDrop,
    time::{Duration, Instant},
};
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
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

pub struct Capture {
    hwnd: HWND,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    pub device: ID3D11Device,
    context: ID3D11DeviceContext,
    enumeration: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}
impl Capture {
    pub fn start() -> Result<Self> {
        unsafe {
            // No HWND supplied from outside the process. Only our clock window is visible on the wire.
            let hwnd = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("KkaepKit R0-A"),
                WS_POPUP | WS_VISIBLE,
                16,
                16,
                1280,
                720,
                None,
                None,
                None,
                None,
            )?;
            let factory: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
            let item: GraphicsCaptureItem = factory.CreateForWindow(hwnd)?;
            let size = item.Size()?;
            println!("source={}x{}", size.Width, size.Height);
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
                    OutputWidth: 1280,
                    OutputHeight: 720,
                    ..Default::default()
                })?;
            let processor = video.CreateVideoProcessor(&enumeration, 0)?;
            session.StartCapture()?;
            Ok(Self {
                hwnd,
                device,
                context,
                pool,
                session,
                enumeration,
                processor,
            })
        }
    }
    pub fn frame(&self, index: u32) -> Result<Direct3D11CaptureFrame> {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            if !IsWindow(Some(self.hwnd)).as_bool() {
                return Err(Error::new(E_ABORT, "Clock closed"));
            }
            // A queued frame from before the test pattern update would understate latency.
            let (mut ticks, mut frequency) = (0, 0);
            QueryPerformanceFrequency(&mut frequency)?;
            QueryPerformanceCounter(&mut ticks)?;
            let threshold = (ticks as i128 * 10_000_000 / frequency as i128) as i64;
            let stamp = super::now();
            let line = format!("KkaepKit R0-A | frame {index} | {stamp} us          ");
            SetWindowTextW(self.hwnd, &HSTRING::from(line.repeat(12)))?;
            let start = Instant::now();
            loop {
                match self.pool.TryGetNextFrame() {
                    Ok(f) if f.SystemRelativeTime()?.duration >= threshold => return Ok(f),
                    Ok(_) if start.elapsed() < Duration::from_secs(3) => continue,
                    Ok(_) => return Err(Error::new(E_FAIL, "Stale capture timestamps")),
                    Err(e)
                        if e.code() == HRESULT(0) && start.elapsed() < Duration::from_secs(3) =>
                    {
                        std::thread::sleep(Duration::from_millis(1))
                    }
                    Err(e) => {
                        return Err(Error::new(
                            E_FAIL,
                            format!("Capture timeout or failure: {e}"),
                        ));
                    }
                }
            }
        }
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
                    Width: 1280,
                    Height: 720,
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
    pub fn snapshot(&self, frame: &Direct3D11CaptureFrame, path: &std::path::Path) -> Result<()> {
        unsafe {
            let texture: ID3D11Texture2D = frame
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()?;
            let mut desc = Default::default();
            texture.GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as _;
            let mut staging = None;
            self.device
                .CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging = staging.unwrap();
            self.context.CopyResource(&staging, &texture);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let mut data = format!("P6\n{} {}\n255\n", desc.Width, desc.Height).into_bytes();
            for y in 0..desc.Height {
                let row = std::slice::from_raw_parts(
                    map.pData.cast::<u8>().add((y * map.RowPitch) as usize),
                    desc.Width as usize * 4,
                );
                for pixel in row.as_chunks::<4>().0 {
                    data.extend([pixel[2], pixel[1], pixel[0]]);
                }
            }
            self.context.Unmap(&staging, 0);
            std::fs::write(path, data)?;
            Ok(())
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
