// The thumbnail stays in the desktop compositor. No preview pixels enter IPC.
use super::*;
use windows::Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*};
unsafe extern "system" fn find(h: HWND, arg: LPARAM) -> windows::core::BOOL {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() && IsWindowVisible(h).as_bool() {
            let mut title = [0; 32];
            let n = GetWindowTextW(h, &mut title);
            if String::from_utf16_lossy(&title[..n as usize]) == "KkaepKit" {
                *(arg.0 as *mut HWND) = h;
                return false.into();
            }
        }
    }
    true.into()
}
#[derive(Default)]
struct Thumbnail {
    handle: isize,
    source: String,
}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = DwmUnregisterThumbnail(self.handle);
            }
        }
    }
}
impl Thumbnail {
    fn update(&mut self, ui: &Settings) {
        let key = if ui.get_show_preview() {
            ui.get_source_id().to_string()
        } else {
            String::new()
        };
        if key != self.source {
            *self = Self::default()
        }
        if key.is_empty() {
            return;
        }
        unsafe {
            if self.handle == 0 {
                let mut parts = key.split('-');
                let Some(raw) = parts.next().and_then(|x| x.parse::<usize>().ok()) else {
                    return;
                };
                let src = HWND(raw as _);
                let mut pid = 0;
                let tid = GetWindowThreadProcessId(src, Some(&mut pid));
                if tid == 0 || format!("{raw}-{pid}-{tid}") != key {
                    return;
                }
                let mut dest = HWND::default();
                let _ = EnumWindows(Some(find), LPARAM(&mut dest as *mut _ as isize));
                let Ok(h) = DwmRegisterThumbnail(dest, src) else {
                    return;
                };
                self.handle = h;
                self.source = key;
            }
            let Ok(size) = DwmQueryThumbnailSourceSize(self.handle) else {
                *self = Self::default();
                return;
            };
            let scale = ui.window().scale_factor();
            let width = ui.window().size().width as f32 - 206. * scale;
            let height = 220. * scale;
            if size.cx <= 0 || size.cy <= 0 || width <= 0. {
                return;
            }
            let ratio = (width / size.cx as f32).min(height / size.cy as f32);
            let w = size.cx as f32 * ratio;
            let h = size.cy as f32 * ratio;
            let x = 182. * scale + (width - w) / 2.;
            let y = 128. * scale + (height - h) / 2.;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
                rcDestination: RECT {
                    left: x as _,
                    top: y as _,
                    right: (x + w) as _,
                    bottom: (y + h) as _,
                },
                fVisible: true.into(),
                ..Default::default()
            };
            if DwmUpdateThumbnailProperties(self.handle, &props).is_err() {
                *self = Self::default()
            }
        }
    }
}
pub fn start(ui: &Settings) -> slint::Timer {
    let weak = ui.as_weak();
    let timer = slint::Timer::default();
    let mut thumb = Thumbnail::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(80),
        move || {
            if let Some(ui) = weak.upgrade() {
                thumb.update(&ui)
            }
        },
    );
    timer
}
