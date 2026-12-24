use std::{
    mem::ManuallyDrop,
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::E_FAIL, Graphics::Direct3D11::*, Media::MediaFoundation::*},
    core::*,
};

pub struct Encoder {
    transform: IMFTransform,
    events: IMFMediaEventGenerator,
    _manager: IMFDXGIDeviceManager,
}

fn media_type(output: bool) -> Result<IMFMediaType> {
    unsafe {
        let ty = MFCreateMediaType()?;
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        ty.SetGUID(
            &MF_MT_SUBTYPE,
            if output {
                &MFVideoFormat_H264
            } else {
                &MFVideoFormat_NV12
            },
        )?;
        ty.SetUINT64(&MF_MT_FRAME_SIZE, (1280 << 32) | 720)?;
        ty.SetUINT64(&MF_MT_FRAME_RATE, (30 << 32) | 1)?;
        ty.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        ty.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as _)?;
        if output {
            ty.SetUINT32(&MF_MT_AVG_BITRATE, 4_000_000)?;
            ty.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as _)?;
        }
        Ok(ty)
    }
}
impl Encoder {
    pub fn new(activation: &IMFActivate, device: &ID3D11Device) -> Result<Self> {
        unsafe {
            let transform: IMFTransform = activation.ActivateObject()?;
            let attr = transform.GetAttributes()?;
            attr.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            attr.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let mut token = 0;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.unwrap();
            manager.ResetDevice(device, token)?;
            transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            transform.SetOutputType(0, &media_type(true)?, 0)?;
            transform.SetInputType(0, &media_type(false)?, 0)?;
            if transform.GetOutputStreamInfo(0)?.dwFlags
                & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
                == 0
            {
                return Err(Error::new(E_FAIL, "Encoder requires caller buffers"));
            }
            let events = transform.cast()?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                transform,
                events,
                _manager: manager,
            })
        }
    }
    pub fn next(&self) -> Result<MF_EVENT_TYPE> {
        unsafe {
            let start = Instant::now();
            loop {
                match self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
                    Ok(event) => {
                        event.GetStatus()?.ok()?;
                        return Ok(MF_EVENT_TYPE(event.GetType()? as _));
                    }
                    Err(e)
                        if e.code() == MF_E_NO_EVENTS_AVAILABLE
                            && start.elapsed() < Duration::from_secs(5) =>
                    {
                        std::thread::sleep(Duration::from_millis(1))
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
    pub fn input(&self, texture: &ID3D11Texture2D, index: u32) -> Result<()> {
        unsafe {
            let sample = MFCreateSample()?;
            let b = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
            b.SetCurrentLength(b.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
            sample.AddBuffer(&b)?;
            sample.SetSampleTime(index as i64 * 10_000_000 / 30)?;
            sample.SetSampleDuration(10_000_000 / 30)?;
            self.transform.ProcessInput(0, &sample, 0)
        }
    }
    pub fn drain(&self) -> Result<()> {
        unsafe {
            self.transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
            self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
        }
    }
    pub fn output(&self) -> Result<(usize, Vec<u8>)> {
        unsafe {
            let mut buf = MFT_OUTPUT_DATA_BUFFER::default();
            let result = self
                .transform
                .ProcessOutput(0, std::slice::from_mut(&mut buf), &mut 0);
            ManuallyDrop::drop(&mut buf.pEvents);
            let sample = ManuallyDrop::take(&mut buf.pSample);
            result?;
            let sample = sample.ok_or_else(|| Error::new(E_FAIL, "No output sample"))?;
            let index = (sample.GetSampleTime()? * 30 + 5_000_000) / 10_000_000;
            let data = sample.ConvertToContiguousBuffer()?;
            let mut ptr = std::ptr::null_mut();
            let mut length = 0;
            data.Lock(&mut ptr, None, Some(&mut length))?;
            if length == 0 || ptr.is_null() {
                data.Unlock()?;
                return Err(Error::new(E_FAIL, "Empty H.264 frame"));
            }
            let packet = std::slice::from_raw_parts(ptr, length as usize).to_vec();
            data.Unlock()?;
            Ok((index as usize, packet))
        }
    }
}
