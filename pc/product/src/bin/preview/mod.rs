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
    fn update(&mut self, p: &Part, src: Area, dst: [f32; 4], opacity: u8, scale: f32) {
        let key = p.source.to_string();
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
            if p.sw < 1 || p.sh < 1 {
                return;
            }
            let sx = size.cx as f32 / p.sw as f32;
            let sy = size.cy as f32 / p.sh as f32;
            let [x, y, w, h] = dst;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION
                    | DWM_TNP_VISIBLE
                    | DWM_TNP_RECTSOURCE
                    | DWM_TNP_OPACITY,
                opacity,
                rcSource: RECT {
                    left: (src.x as f32 * sx) as _,
                    top: (src.y as f32 * sy) as _,
                    right: ((src.x + src.w) as f32 * sx) as _,
                    bottom: ((src.y + src.h) as f32 * sy) as _,
                },
                rcDestination: RECT {
                    left: (x * scale).round() as _,
                    top: (y * scale).round() as _,
                    right: ((x + w) * scale).round() as _,
                    bottom: ((y + h) * scale).round() as _,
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
    let mut thumbs: [Thumbnail; 6] = Default::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(80),
        move || {
            if let Some(ui) = weak.upgrade() {
                use slint::Model;
                if !ui.get_show_preview() {
                    thumbs = Default::default();
                    return;
                }
                let scale = ui.window().scale_factor();
                let p = ui.get_crop();
                let f = ui.get_factor();
                let width = ui.window().size().width as f32 / scale - 406.;
                let w = p.sw as f32 * f;
                let h = p.sh as f32 * f;
                let x = 382. + (width - w) / 2.;
                let y = 124. + (220. - h) / 2.;
                thumbs[0].update(&p, Area::full((p.sw, p.sh)), [x, y, w, h], 98, scale);
                let a = p.area();
                thumbs[1].update(
                    &p,
                    a,
                    [
                        x + a.x as f32 * f,
                        y + a.y as f32 * f,
                        a.w as f32 * f,
                        a.h as f32 * f,
                    ],
                    155,
                    scale,
                );
                let parts: Vec<_> = ui
                    .get_parts()
                    .iter()
                    .filter(|q| q.shown && q.sw > 0)
                    .collect();
                let areas: Vec<_> = parts.iter().map(Part::area).collect();
                let slots = kkaepkit::layout::layout(&areas, 172, 190, 4);
                for (i, thumb) in thumbs[2..].iter_mut().enumerate() {
                    if i < parts.len() {
                        let slot = slots[i];
                        thumb.update(
                            &parts[i],
                            areas[i],
                            [
                                172. + slot.x as f32,
                                64. + slot.y as f32,
                                slot.w as f32,
                                slot.h as f32,
                            ],
                            255,
                            scale,
                        );
                    } else {
                        *thumb = Thumbnail::default();
                    }
                }
            }
        },
    );
    timer
}
