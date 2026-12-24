mod capture;
mod encoder;
mod run;
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_micros() as u64
}
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::{Com::CoTaskMemFree, WinRT::*},
    },
    core::*,
};

fn main() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let result = probe();
        MFShutdown()?;
        RoUninitialize();
        result
    }
}
fn probe() -> Result<()> {
    unsafe {
        let mut list = std::ptr::null_mut();
        let mut n = 0;
        let info = |subtype| MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: subtype,
        };
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&info(MFVideoFormat_NV12)),
            Some(&info(MFVideoFormat_H264)),
            &mut list,
            &mut n,
        )?;
        if n == 0 {
            return Err(Error::new(
                windows::Win32::Foundation::E_FAIL,
                "No NV12 to H.264 hardware encoder",
            ));
        }
        let encoders: Vec<_> = std::slice::from_raw_parts_mut(list, n as usize)
            .iter_mut()
            .filter_map(Option::take)
            .collect();
        CoTaskMemFree(Some(list.cast()));
        for e in &encoders {
            let key = &MFT_FRIENDLY_NAME_Attribute;
            let mut name = vec![0; e.GetStringLength(key)? as usize + 1];
            e.GetString(key, &mut name, None)?;
            println!(
                "encoder={}",
                String::from_utf16_lossy(&name[..name.len() - 1])
            );
        }
        let result = run::run(&encoders[0]);
        let _ = encoders[0].ShutdownObject();
        result
    }
}
