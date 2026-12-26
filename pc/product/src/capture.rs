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

// Never instantiate a WGC session or activation factory on the control path.
pub fn dimensions(hwnd: HWND) -> Result<(i32, i32)> {
    use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut r as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as _,
        )?;
    }
    let size = (r.right - r.left, r.bottom - r.top);
    if size.0 <= 0 || size.1 <= 0 {
        return Err(Error::new(E_FAIL, "empty"));
    }
    Ok(size)
}
struct Source {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    frame: Option<Direct3D11CaptureFrame>,
}
impl Drop for Source {
    fn drop(&mut self) {
        self.frame = None;
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
impl Source {
    fn start(hwnd: HWND, device: &ID3D11Device) -> Result<Self> {
        unsafe {
            let f: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
            let item: GraphicsCaptureItem = f.CreateForWindow(hwnd)?;
            let dx: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &dx,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                // One held static frame plus two newer frames for the next tick.
                3,
                item.Size()?,
            )?;
            let session = pool.CreateCaptureSession(&item)?;
            session.SetIsCursorCaptureEnabled(false)?;
            session.StartCapture()?;
            Ok(Self {
                session,
                pool,
                frame: None,
            })
        }
    }
    fn update(&mut self) -> Result<Option<u64>> {
        let mut stamp = None;
        for _ in 0..3 {
            match self.pool.TryGetNextFrame() {
                Ok(f) => {
                    stamp = Some((f.SystemRelativeTime()?.duration / 10).max(0) as u64);
                    self.frame = Some(f)
                }
                Err(e) if e.code() == HRESULT(0) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(stamp)
    }
}
use crate::layout::Area;
use std::collections::BTreeMap;
pub struct Capture {
    w: u32,
    h: u32,
    pub device: ID3D11Device,
    context: ID3D11DeviceContext,
    enumeration: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    sources: BTreeMap<usize, Source>,
    crops: BTreeMap<(i32, i32), ID3D11Texture2D>,
    canvas: ID3D11Texture2D,
    scratch: ID3D11Texture2D,
    clear: ID3D11RenderTargetView,
}
fn texture(device: &ID3D11Device, w: u32, h: u32, format: DXGI_FORMAT) -> Result<ID3D11Texture2D> {
    let mut result = None;
    unsafe {
        device.CreateTexture2D(
            &D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as _,
                ..Default::default()
            },
            None,
            Some(&mut result),
        )?;
    }
    result.ok_or_else(|| Error::new(E_FAIL, "texture"))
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
    pub fn start(w: u32, h: u32) -> Result<Self> {
        unsafe {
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
            let video: ID3D11VideoDevice = device.cast()?;
            let rate = DXGI_RATIONAL {
                Numerator: 30,
                Denominator: 1,
            };
            let enumeration =
                video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameRate: rate,
                    OutputFrameRate: rate,
                    InputWidth: w,
                    InputHeight: h,
                    OutputWidth: w,
                    OutputHeight: h,
                    ..Default::default()
                })?;
            let processor = video.CreateVideoProcessor(&enumeration, 0)?;
            let canvas = texture(&device, w, h, DXGI_FORMAT_B8G8R8A8_UNORM)?;
            let scratch = texture(&device, w, h, DXGI_FORMAT_B8G8R8A8_UNORM)?;
            let mut clear = None;
            device.CreateRenderTargetView(&canvas, None, Some(&mut clear))?;
            Ok(Self {
                device,
                context,
                processor,
                enumeration,
                w,
                h,
                canvas,
                scratch,
                clear: clear.unwrap(),
                sources: BTreeMap::new(),
                crops: BTreeMap::new(),
            })
        }
    }
    pub fn refresh(&mut self, handles: &[usize]) -> u64 {
        self.sources.retain(|h, _| handles.contains(h));
        let mut time = now();
        for &h in handles {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.sources.entry(h) {
                if let Ok(s) = Source::start(HWND(h as _), &self.device) {
                    entry.insert(s);
                }
            }
            if let Some(source) = self.sources.get_mut(&h) {
                match source.update() {
                    Ok(Some(t)) => time = time.min(t),
                    Ok(None) => (),
                    Err(_) => {
                        self.sources.remove(&h);
                    }
                }
            }
        }
        time
    }
    // Reused frames retain their original timestamp, including across encoder ticks.
    pub fn frame_time(&self, handle: usize) -> Option<u64> {
        let frame = self.sources.get(&handle)?.frame.as_ref()?;
        Some((frame.SystemRelativeTime().ok()?.duration / 10).max(0) as u64)
    }

    pub fn draw(&mut self, handle: usize, src: Area, dst: Area) -> Result<()> {
        let f = self
            .sources
            .get(&handle)
            .and_then(|s| s.frame.as_ref())
            .ok_or_else(|| Error::new(E_FAIL, "frame"))?;
        let size = f.ContentSize()?;
        if src.clip((size.Width, size.Height)) != Some(src)
            || dst.clip((self.w as i32, self.h as i32)) != Some(dst)
        {
            return Err(Error::new(E_ABORT, "outside source"));
        }
        unsafe {
            let input: ID3D11Texture2D = f
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            input.GetDesc(&mut desc);
            if src.clip((desc.Width as i32, desc.Height as i32)) != Some(src) {
                return Err(Error::new(E_ABORT, "window resized"));
            }
            // Isolate the crop before filtering, so sampling cannot cross a selected edge.
            // Reuse only an exact-size, fully overwritten crop on the ordered
            // immediate context. NV12 surfaces still belong to the encoder.
            let key = (src.w, src.h);
            if self.crops.len() >= 4 && !self.crops.contains_key(&key) {
                self.crops.clear();
            }
            if let std::collections::btree_map::Entry::Vacant(entry) = self.crops.entry(key) {
                entry.insert(texture(
                    &self.device,
                    src.w as _,
                    src.h as _,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                )?);
            }
            let crop = &self.crops[&key];
            let bounds = D3D11_BOX {
                left: src.x as _,
                top: src.y as _,
                right: (src.x + src.w) as _,
                bottom: (src.y + src.h) as _,
                front: 0,
                back: 1,
            };
            self.context
                .CopySubresourceRegion(crop, 0, 0, 0, 0, &input, 0, Some(&bounds));
            self.blit(crop, &self.scratch, src.w, src.h, dst.w, dst.h)?;
            let output = D3D11_BOX {
                left: 0,
                top: 0,
                right: dst.w as _,
                bottom: dst.h as _,
                front: 0,
                back: 1,
            };
            self.context.CopySubresourceRegion(
                &self.canvas,
                0,
                dst.x as _,
                dst.y as _,
                0,
                &self.scratch,
                0,
                Some(&output),
            );
            Ok(())
        }
    }
    pub fn clear(&self) {
        unsafe {
            self.context
                .ClearRenderTargetView(&self.clear, &[0., 0., 0., 1.]);
        }
    }
    pub fn convert(&self) -> Result<ID3D11Texture2D> {
        let out = texture(&self.device, self.w, self.h, DXGI_FORMAT_NV12)?;
        self.blit(
            &self.canvas,
            &out,
            self.w as _,
            self.h as _,
            self.w as _,
            self.h as _,
        )?;
        Ok(out)
    }
    fn blit(
        &self,
        texture: &ID3D11Texture2D,
        output: &ID3D11Texture2D,
        sw: i32,
        sh: i32,
        dw: i32,
        dh: i32,
    ) -> Result<()> {
        unsafe {
            let video: ID3D11VideoDevice = self.device.cast()?;
            let ctx: ID3D11VideoContext = self.context.cast()?;
            let rect = |right, bottom| RECT {
                left: 0,
                top: 0,
                right,
                bottom,
            };
            ctx.VideoProcessorSetStreamSourceRect(&self.processor, 0, true, Some(&rect(sw, sh)));
            ctx.VideoProcessorSetStreamDestRect(&self.processor, 0, true, Some(&rect(dw, dh)));
            let (mut input_view, mut output_view) = (None, None);
            video.CreateVideoProcessorInputView(
                texture,
                &self.enumeration,
                &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut input_view),
            )?;
            video.CreateVideoProcessorOutputView(
                output,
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
            Ok(())
        }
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
