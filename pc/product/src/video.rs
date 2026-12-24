use crate::{
    capture::{Capture, now},
    encoder::Encoder,
    state::{Shared, State},
    *,
};
use serde_json::json;
use std::{
    net::{Shutdown, TcpStream},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Media::MediaFoundation::*,
    System::{Com::CoTaskMemFree, StationsAndDesktops::*, WinRT::*},
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Default)]
struct Target {
    handle: usize,
    pid: u32,
    thread: u32,
    title: String,
}
impl Target {
    fn hwnd(&self) -> HWND {
        HWND(self.handle as _)
    }
    fn id(&self) -> String {
        format!("{}-{}-{}", self.handle, self.pid, self.thread)
    }
    fn status(&self) -> &'static str {
        unsafe {
            let h = self.hwnd();
            let mut pid = 0;
            if GetWindowThreadProcessId(h, Some(&mut pid)) != self.thread
                || pid != self.pid
                || !IsWindowVisible(h).as_bool()
            {
                return "closed";
            }
            if IsIconic(h).as_bool() {
                return "min";
            }
            let mut affinity = 0;
            if GetWindowDisplayAffinity(h, &mut affinity).is_ok() && affinity != 0 {
                return "hidden";
            }
            "ready"
        }
    }
}
unsafe extern "system" fn collect(h: HWND, arg: LPARAM) -> windows::core::BOOL {
    unsafe {
        let list = &mut *(arg.0 as *mut Vec<Target>);
        if list.len() < 128 && IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_err() {
            let mut text = [0; 200];
            let n = GetWindowTextW(h, &mut text);
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(h, Some(&mut pid));
            if n > 0 && thread != 0 && pid != std::process::id() {
                let title = String::from_utf16_lossy(&text[..n as usize]);
                if title != "Program Manager" && title != "KkaepKit" {
                    list.push(Target {
                        handle: h.0 as _,
                        pid,
                        thread,
                        title,
                    })
                }
            }
        }
        true.into()
    }
}
fn unlocked() -> bool {
    unsafe {
        let Ok(d) = OpenInputDesktop(Default::default(), false, DESKTOP_READOBJECTS) else {
            return false;
        };
        let mut name = [0u16; 64];
        let ok = GetUserObjectInformationW(
            HANDLE(d.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            128,
            None,
        )
        .is_ok();
        let _ = CloseDesktop(d);
        ok && String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(64)])
            .eq_ignore_ascii_case("default")
    }
}
#[derive(Default)]
pub struct Video {
    choices: Vec<Target>,
    target: Option<Target>,
    epoch: u64,
    pub session: String,
    pub overlay: bool,
    socket: Option<TcpStream>,
    gpu: String,
    height: u32,
    error: bool,
    closed: bool,
    report: Vec<u64>,
}
impl Video {
    pub fn stop(&mut self) {
        self.epoch += 1;
        self.report.clear();
        if let Some(stream) = self.socket.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
    pub fn command(&mut self, op: &str, key: &str) {
        match op {
            "windows" => {
                self.choices.clear();
                if unlocked() {
                    unsafe {
                        let _ = EnumWindows(
                            Some(collect),
                            LPARAM(&mut self.choices as *mut _ as isize),
                        );
                    }
                }
            }
            "pick" if unlocked() || key.is_empty() => {
                let target = self
                    .choices
                    .iter()
                    .find(|t| t.id() == key && t.status() == "ready")
                    .cloned();
                if target.is_some() || key.is_empty() {
                    self.stop();
                    self.target = target;
                    self.closed = false;
                    self.error = false;
                    self.choices.clear();
                }
            }
            "overlay" => self.overlay = key == "on",
            "dismiss" => self.choices.clear(),
            _ => (),
        }
    }
    fn status(&self) -> &'static str {
        if !unlocked() {
            return "locked";
        }
        if self.closed {
            return "closed";
        }
        if self.error {
            return "unsupported";
        }
        self.target.as_ref().map(Target::status).unwrap_or("empty")
    }
    // Never resume a closed source if Windows later reuses its HWND.
    fn invalidate_closed(&mut self) {
        if self.target.as_ref().is_some_and(|t| t.status() == "closed") {
            self.stop();
            self.target = None;
            self.closed = true;
            self.error = false;
        }
    }
    pub fn local(&mut self) -> Value {
        self.invalidate_closed();
        let choices: Vec<_> = self
            .choices
            .iter()
            .map(|t| json!({"id":t.id(),"title":t.title,"ready":t.status()=="ready"}))
            .collect();
        let status = self.status();
        let source = self
            .target
            .as_ref()
            .filter(|_| status == "ready")
            .map(Target::id);
        json!({"source":source,"height":self.height,"choices":choices,"title":self.target.as_ref().map(|t|&t.title),"status":status,"gpu":self.gpu,"overlay":self.overlay,"report":self.report})
    }
    pub fn remote(&mut self, mask: u8) -> Value {
        self.invalidate_closed();
        let status = if mask & 1 == 0 {
            "denied"
        } else {
            self.status()
        };
        if status != "ready" && self.socket.is_some() {
            self.stop()
        }

        json!({"status":status,"epoch":self.epoch,"overlay":self.overlay})
    }
    pub fn report(&mut self, ping: &Value) {
        if self.socket.is_some()
            && ping["epoch"] == self.epoch
            && let Some(values) = ping["report"].as_array().filter(|a| {
                a.len() == 10 && a.iter().all(|v| v.as_u64().is_some_and(|n| n < 100000000))
            })
        {
            self.report = values.iter().filter_map(Value::as_u64).collect();
        }
    }
}
pub(crate) fn permitted(s: &State, fp: &str, session: &str, epoch: u64) -> bool {
    !session.is_empty()
        && s.video.session == session
        && s.video.epoch == epoch
        && s.online.as_ref().is_some_and(|(id, _)| id == fp)
        && s.device(fp).is_some_and(|d| d.permits("view"))
}
pub fn stream(
    c: &mut (impl Read + Write),
    socket: &TcpStream,
    s: &Shared,
    fp: &str,
    hello: &Value,
) -> Result<()> {
    let session = hello["session"].as_str().ok_or("session")?;
    let epoch = hello["epoch"].as_u64().ok_or("epoch")?;
    let target = {
        let mut st = s.lock().unwrap();
        if !permitted(&st, fp, session, epoch)
            || st.video.status() != "ready"
            || st.video.socket.is_some()
        {
            return Err("video denied".into());
        }
        st.video.socket = Some(socket.try_clone()?);
        st.video.target.clone().ok_or("target")?
    };
    let valid = || {
        let st = s.lock().unwrap();
        permitted(&st, fp, session, epoch) && st.video.status() == "ready"
    };
    let result = (|| -> Result<()> {
        for _ in 0..5 {
            let mut req = [0];
            c.read_exact(&mut req)?;
            if req != [1] {
                return Err("sync".into());
            }
            c.write_all(&now().to_be_bytes())?;
            c.flush()?;
        }
        if !valid() {
            return Ok(());
        }
        let (w, h) = if hello["low"] == true {
            (640, 360)
        } else {
            (1280, 720)
        };
        let mut initialized = false;
        let result = with_encoder(|activation| {
            let cap = Capture::start(target.hwnd(), w, h)?;
            let enc = Encoder::new(activation, &cap.device, w, h)?;
            let gpu = cap.gpu().unwrap_or_else(|_| "GPU".into());
            {
                let mut st = s.lock().unwrap();
                if st.video.epoch != epoch {
                    return Ok(());
                }
                st.video.gpu = gpu;
                st.video.height = h;
            }
            initialized = true;
            let (sw, sh) = cap.aspect();
            write(
                c,
                &json!({"op":"start","w":w,"h":h,"sw":sw,"sh":sh,"epoch":epoch}),
            )?;
            encode(c, &cap, &enc, epoch, valid)
        });
        if !initialized && result.is_err() && valid() {
            let mut st = s.lock().unwrap();
            if st.video.epoch == epoch {
                st.video.error = true;
            }
        }
        result
    })();
    let mut st = s.lock().unwrap();
    if st.video.epoch == epoch {
        st.video.socket = None;
        st.video.report.clear();
    }
    result
}
fn with_encoder(run: impl FnOnce(&IMFActivate) -> Result<()>) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let result = (|| -> Result<()> {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let result = (|| -> Result<()> {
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
                let mut enc = None;
                if n > 0 {
                    for item in std::slice::from_raw_parts_mut(list, n as usize) {
                        let e = item.take();
                        if enc.is_none() {
                            enc = e;
                        }
                    }
                }
                CoTaskMemFree(Some(list.cast()));
                let e = enc.ok_or("hardware H264 unavailable")?;
                let result = run(&e);
                let _ = e.ShutdownObject();
                result
            })();
            let _ = MFShutdown();
            result
        })();
        RoUninitialize();
        result
    }
}
fn encode(
    out: &mut impl Write,
    cap: &Capture,
    enc: &Encoder,
    epoch: u64,
    valid: impl Fn() -> bool,
) -> Result<()> {
    let mut index = 0u32;
    let mut due = Instant::now();
    let mut times = std::collections::BTreeMap::new();
    let mut last = None;
    let mut last_capture = Instant::now();
    while valid() {
        let ev = enc.next()?;
        if ev == METransformNeedInput {
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            due = (due + Duration::from_micros(33333)).max(Instant::now());
            if !valid() {
                break;
            }
            let mut source = now();
            if let Some(frame) = cap.frame()? {
                source = (frame.SystemRelativeTime()?.duration / 10).max(0) as u64;
                last_capture = Instant::now();
                last = Some(frame);
            }
            if last_capture.elapsed() > Duration::from_secs(2) {
                return Err("capture timeout".into());
            }
            while last.is_none() {
                if !valid() {
                    return Ok(());
                }
                if last_capture.elapsed() > Duration::from_secs(2) {
                    return Err("no first frame".into());
                }
                std::thread::sleep(Duration::from_millis(3));
                last = cap.frame()?;
                if let Some(frame) = &last {
                    source = (frame.SystemRelativeTime()?.duration / 10).max(0) as u64;
                }
            }
            let frame = last.as_ref().unwrap();
            let start = now();
            let texture = cap.convert(frame)?;
            let converted = now();
            enc.input(&texture, index)?;
            times.insert(index as usize, [source, start, converted]);
            index += 1;
            if times.len() > 60 {
                return Err("encoder stalled".into());
            }
        } else if ev == METransformHaveOutput {
            let (id, data) = enc.output()?;
            let [source, start, converted] = times.remove(&id).ok_or("unknown frame")?;
            if !valid() {
                break;
            }
            let len = data.len() + 48;
            if len > MAX_VIDEO {
                return Err("video length".into());
            }
            let key = data
                .windows(4)
                .any(|p| p[..3] == [0, 0, 1] && p[3] & 31 == 5);
            let mut packet = Vec::with_capacity(len + 6);
            packet.extend((len as u32).to_be_bytes());
            packet.extend([2, key as u8]);
            for v in [epoch, id as u64, source, start, converted, now()] {
                packet.extend(v.to_be_bytes())
            }
            packet.extend(data);
            out.write_all(&packet)?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_snapshot_never_includes_local_titles_or_handles() {
        let mut v = Video::default();
        v.choices.push(Target {
            title: "local only".into(),
            ..Default::default()
        });
        assert_eq!(
            v.remote(0),
            json!({"epoch":0,"status":"denied","overlay":false})
        );
        v.command("pick", "unlisted");
        assert!(v.target.is_none());
        v.command("dismiss", "");
        assert!(v.choices.is_empty());
    }
    #[test]
    fn closed_target_requires_new_selection() {
        let mut v = Video {
            target: Some(Target {
                handle: 0,
                thread: 1,
                pid: 1,
                title: "test".into(),
            }),
            ..Default::default()
        };
        v.invalidate_closed();
        assert!(v.target.is_none() && v.closed);
        assert_eq!(v.epoch, 1);
        v.command("pick", "");
        assert!(!v.closed);
    }
    #[test]
    fn stop_shuts_down_video_and_discards_stale_reports() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut reader, _) = listener.accept().unwrap();
        reader
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut v = Video {
            socket: Some(stream),
            ..Default::default()
        };
        let sample = json!({"epoch":0,"report":[10,20,30,40,50,60,210,230,30,1200]});
        v.report(&sample);
        assert_eq!(v.report.len(), 10);
        v.stop();
        v.report(&sample);
        assert!(v.report.is_empty());
        assert_eq!(reader.read(&mut [0]).unwrap(), 0);
    }
}
