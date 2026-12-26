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
pub(crate) struct Target {
    handle: usize,
    pid: u32,
    thread: u32,
    pub(crate) title: String,
}
impl Target {
    pub(crate) fn hwnd(&self) -> HWND {
        HWND(self.handle as _)
    }
    fn id(&self) -> String {
        format!("{}-{}-{}", self.handle, self.pid, self.thread)
    }
    pub(crate) fn status(&self) -> &'static str {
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
pub(crate) fn unlocked() -> bool {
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
use crate::layout::{Area, layout};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
struct Identity {
    executable: String,
    class: String,
    title: String,
}
impl Target {
    fn identity(&self) -> Option<Identity> {
        use windows::{Win32::System::Threading::*, core::PWSTR};
        unsafe {
            let mut text = [0u16; 200];
            let n = GetWindowTextW(self.hwnd(), &mut text) as usize;
            if n == 0 || n >= text.len() - 1 || String::from_utf16(&text[..n]).ok()? != self.title {
                return None;
            }
            let mut class = [0u16; 257];
            let len = GetClassNameW(self.hwnd(), &mut class) as usize;
            if len == 0 || len >= 256 {
                return None;
            }
            let mut path = vec![0u16; 32768];
            let mut count = path.len() as u32;
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, self.pid).ok()?;
            let result = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_FORMAT(0),
                PWSTR(path.as_mut_ptr()),
                &mut count,
            );
            let _ = CloseHandle(handle);
            result.ok()?;
            Some(Identity {
                executable: String::from_utf16(&path[..count as usize]).ok()?,
                class: String::from_utf16(&class[..len]).ok()?,
                title: self.title.clone(),
            })
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Arrangement {
    pieces: Vec<Piece>,
    selected: char,
}
impl Arrangement {
    pub fn count(&self) -> usize {
        self.pieces
            .iter()
            .filter(|p| p.identity.is_some() || p.closed)
            .count()
    }
    pub fn valid(&self) -> bool {
        self.pieces.len() <= 4
            && self.pieces.iter().enumerate().all(|(i, p)| {
                "ABCD".contains(p.id)
                    && !self.pieces[..i].iter().any(|q| q.id == p.id)
                    && p.size.0 >= 0
                    && p.size.1 >= 0
                    && p.crop
                        .is_none_or(|r| r.clip((i32::MAX, i32::MAX)) == Some(r))
            })
    }
}
fn unique<T>(mut candidates: impl Iterator<Item = T>) -> Option<T> {
    let one = candidates.next()?;
    candidates.next().is_none().then_some(one)
}
#[derive(Clone, Serialize, Deserialize)]
struct Piece {
    identity: Option<Identity>,
    id: char,
    #[serde(skip)]
    target: Option<Target>,
    shown: bool,
    closed: bool,
    size: (i32, i32),
    crop: Option<Area>,
    #[serde(skip)]
    failed: bool,
}
impl Piece {
    fn empty(id: char) -> Self {
        Self {
            id,
            identity: None,
            target: None,
            shown: true,
            closed: false,
            size: (0, 0),
            crop: None,
            failed: false,
        }
    }
    fn area(&self) -> Option<Area> {
        self.crop.unwrap_or(Area::full(self.size)).clip(self.size)
    }
    fn state(&self) -> &'static str {
        if self.closed {
            return "closed";
        }
        let Some(t) = &self.target else {
            return "empty";
        };
        let status = t.status();
        if status != "ready" {
            return status;
        }
        if self.area().is_none() {
            return "outside";
        }
        if self.failed {
            return "failed";
        }
        "ready"
    }
    fn visible(&self) -> bool {
        self.shown && (self.target.is_some() || self.closed)
    }
    fn local(&self) -> Value {
        let status = self.state();
        json!({"id":self.id,"shown":self.shown,"status":status,"title":self.target.as_ref().map(|t|&t.title),
 "source":self.target.as_ref().filter(|t|t.status()=="ready").map(Target::id),
 "size":self.size,"crop":self.area().unwrap_or(Area::full(self.size))})
    }
}
#[derive(Default)]
pub struct Video {
    choices: Vec<Target>,
    pieces: Vec<Piece>,
    selected: char,
    epoch: u64,
    pub session: String,
    pub overlay: bool,
    socket: Option<TcpStream>,
    gpu: String,
    height: u32,
    error: bool,
    report: Vec<u64>,
}
impl Video {
    pub(crate) fn arrangement(&self) -> Arrangement {
        Arrangement {
            pieces: self.pieces.clone(),
            selected: self.selected,
        }
    }
    pub(crate) fn apply(&mut self, a: Arrangement) {
        self.changed();
        self.pieces = a.pieces;
        self.selected = a.selected;
        self.choices.clear();
    }
    pub(crate) fn restore(&mut self, mut a: Arrangement) {
        let mut choices = Vec::<Target>::new();
        let complete = unlocked()
            && unsafe {
                EnumWindows(Some(collect), LPARAM(&mut choices as *mut _ as isize)).is_ok()
            }
            && choices.len() < 128;
        for p in &mut a.pieces {
            p.target = None;
            p.failed = false;
            let Some(ref key) = p.identity else {
                p.closed = p.size.0 > 0;
                continue;
            };
            p.closed = true;
            if !complete {
                continue;
            }
            // Any unreadable same-title candidate makes a match uncertain.
            let mut matches = Vec::new();
            let mut uncertain = false;
            for t in choices.iter().filter(|t| t.title == key.title) {
                match t.identity() {
                    Some(id) if &id == key => matches.push(t),
                    None => uncertain = true,
                    _ => (),
                }
            }
            if !uncertain
                && let Some(t) = unique(matches.into_iter())
                && matches!(t.status(), "ready" | "min")
                && t.identity().as_ref() == Some(key)
            {
                p.target = Some(t.clone());
                p.closed = false;
            }
        }
        self.apply(a);
        self.update();
    }
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn stop(&mut self) {
        self.epoch += 1;
        self.report.clear();
        if let Some(stream) = self.socket.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
    fn changed(&mut self) {
        self.error = false;
        self.stop();
    }
    fn selected(&self) -> Option<usize> {
        self.pieces.iter().position(|p| p.id == self.selected)
    }
    fn add(&mut self) {
        if let Some(id) = "ABCD"
            .chars()
            .find(|id| !self.pieces.iter().any(|p| p.id == *id))
        {
            self.selected = id;
            self.pieces.push(Piece::empty(id));
        }
    }
    pub(crate) fn choice(&self, id: &str) -> Option<Target> {
        self.choices
            .iter()
            .find(|t| t.id() == id && t.status() == "ready")
            .cloned()
    }
    pub fn command(&mut self, op: &str, key: &str) {
        let idx = self.pieces.iter().position(|p| p.id.to_string() == key);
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
            "add" => self.add(),
            "select" => {
                if let Some(i) = idx {
                    self.selected = self.pieces[i].id
                }
            }
            "remove" => {
                if let Some(i) = idx {
                    self.pieces.remove(i);
                    if self.selected.to_string() == key {
                        self.selected = self.pieces.first().map_or(char::default(), |p| p.id)
                    }
                    self.changed()
                }
            }
            "up" => {
                if let Some(i) = idx.filter(|i| *i > 0) {
                    self.pieces.swap(i - 1, i);
                    self.changed()
                }
            }
            "toggle" => {
                if let Some(i) = idx {
                    self.pieces[i].shown = !self.pieces[i].shown;
                    self.changed()
                }
            }
            "full" => {
                if let Some(i) = idx {
                    self.pieces[i].crop = None;
                    self.changed()
                }
            }
            "crop" => {
                if let Ok((id, source, size, area)) =
                    serde_json::from_str::<(char, String, (i32, i32), Area)>(key)
                    && let Some(piece) = self.pieces.iter_mut().find(|p| p.id == id)
                    && piece.size == size
                    && area.clip(size) == Some(area)
                    && piece
                        .target
                        .as_ref()
                        .is_some_and(|t| t.id() == source && t.status() == "ready")
                {
                    piece.crop = Some(area);
                    self.changed()
                }
            }
            "pick" if unlocked() => {
                if let Some(t) = self
                    .choices
                    .iter()
                    .find(|t| t.id() == key && t.status() == "ready")
                    .cloned()
                    && let Ok(size) = crate::capture::dimensions(t.hwnd())
                {
                    if self.pieces.is_empty() {
                        self.add()
                    }
                    if let Some(i) = self.selected() {
                        let id = self.selected;
                        self.pieces[i] = Piece {
                            identity: t.identity(),
                            target: Some(t),
                            size,
                            ..Piece::empty(id)
                        };
                        self.changed();
                    }
                }
                self.choices.clear();
            }
            "overlay" => self.overlay = key == "on",
            "dismiss" => self.choices.clear(),
            _ => (),
        }
    }
    fn active(&self) -> Vec<Piece> {
        self.pieces
            .iter()
            .filter(|p| p.visible())
            .cloned()
            .collect()
    }
    fn status(&self) -> &'static str {
        if !unlocked() {
            return "locked";
        }
        if self.error {
            return "unsupported";
        }
        let mut fallback = "empty";
        for p in self.pieces.iter().filter(|p| p.visible()) {
            let status = p.state();
            if matches!(status, "ready" | "failed") {
                return "ready";
            }
            fallback = status
        }
        fallback
    }
    fn update(&mut self) {
        let mut resize = false;
        for p in &mut self.pieces {
            if let Some(t) = &p.target {
                match t.status() {
                    "closed" => {
                        p.target = None;
                        p.closed = true;
                    }
                    "ready" => {
                        if let Ok(size) = crate::capture::dimensions(t.hwnd())
                            && size != p.size
                        {
                            p.size = size;
                            resize = true
                        }
                    }
                    _ => (),
                }
            }
        }
        if resize {
            self.changed()
        }
    }
    pub fn local(&mut self) -> Value {
        self.update();
        let choices: Vec<_> = self
            .choices
            .iter()
            .map(|t| json!({"id":t.id(),"title":t.title,"ready":t.status()=="ready"}))
            .collect();
        let parts: Vec<_> = self.pieces.iter().map(Piece::local).collect();
        json!({"pieces":parts,"selected":self.selected.to_string(),"height":self.height,"choices":choices,"status":self.status(),"gpu":self.gpu,"overlay":self.overlay,"report":self.report})
    }
    pub fn remote(&mut self, mask: u8) -> Value {
        self.update();
        let status = if mask & 1 == 0 {
            "denied"
        } else {
            self.status()
        };
        if status != "ready" && self.socket.is_some() {
            self.stop()
        }
        let states: Vec<_> = if mask & 1 == 0 || status == "locked" {
            vec![]
        } else {
            self.active()
                .iter()
                .map(|p| json!({"id":p.id,"state":p.state()}))
                .collect()
        };
        json!({"status":status,"epoch":self.epoch,"overlay":self.overlay,"pieces":states})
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
    let pieces = {
        let mut st = s.lock().unwrap();
        if !permitted(&st, fp, session, epoch)
            || st.video.status() != "ready"
            || st.video.socket.is_some()
        {
            return Err("video denied".into());
        }
        st.video.socket = Some(socket.try_clone()?);
        st.video.active()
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
        let ratio = hello["aspect"]
            .as_f64()
            .unwrap_or(1.)
            .clamp(0.5625, 1.77778);
        let side = if hello["low"] == true { 360u32 } else { 720u32 };
        let (w, h) = if ratio >= 1. {
            (((side as f64 * ratio) as u32) & !1, side)
        } else {
            (side, ((side as f64 / ratio) as u32) & !1)
        };
        let areas: Vec<_> = pieces
            .iter()
            .map(|p| p.area().unwrap_or(Area::full(p.size)))
            .collect();
        let slots = layout(&areas, w as _, h as _, 4);
        let tiles: Vec<_> = pieces
            .iter()
            .zip(&slots)
            .map(|(p, rect)| json!({"id":p.id,"rect":rect}))
            .collect();
        let mut initialized = false;
        let result = with_encoder(|activation| {
            let mut cap = Capture::start(w, h)?;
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

            write(
                c,
                &json!({"op":"start","w":w,"h":h,"sw":w,"sh":h,"tiles":tiles,"epoch":epoch}),
            )?;
            encode(c, &mut cap, &enc, epoch, valid, &pieces, &slots, s)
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
    cap: &mut Capture,
    enc: &Encoder,
    epoch: u64,
    valid: impl Fn() -> bool,
    pieces: &[Piece],
    slots: &[Area],
    shared: &Shared,
) -> Result<()> {
    // Local lab opt-in only. No window names, identifiers, pixels or wire changes.
    let mut trace = (std::env::var_os("KKAEP_FRAME_TRACE").as_deref() == Some("1".as_ref()))
        .then(|| std::fs::File::create_new(root().join(format!("frames-{}.csv", now()))).ok())
        .flatten()
        .map(std::io::BufWriter::new);
    let mut index = 0u32;
    let mut due = Instant::now();
    let mut times = std::collections::BTreeMap::new();
    while valid() {
        let ev = enc.next()?;
        if ev == METransformNeedInput {
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            due = (due + Duration::from_micros(33333)).max(Instant::now());
            if !valid() {
                break;
            }
            let closed: Vec<_> = shared
                .lock()
                .unwrap()
                .video
                .pieces
                .iter()
                .filter(|p| p.closed)
                .map(|p| p.id)
                .collect();
            let mut handles = Vec::new();
            for piece in pieces {
                if closed.contains(&piece.id) {
                    continue;
                }
                if let Some(t) = &piece.target
                    && t.status() == "ready"
                    && !handles.contains(&t.handle)
                {
                    handles.push(t.handle)
                }
            }
            let source = cap.refresh(&handles);
            let start = now();
            cap.clear();
            let mut stamps = [0u64; 4];
            let mut failures = Vec::new();
            for (piece, dst) in pieces.iter().zip(slots) {
                if closed.contains(&piece.id) {
                    continue;
                }
                let Some(t) = &piece.target else { continue };
                if t.status() != "ready" {
                    continue;
                }
                if let Some(src) = piece.area() {
                    if cap.draw(t.handle, src, *dst).is_err() {
                        failures.push(piece.id)
                    } else if trace.is_some()
                        && let Some(slot) =
                            stamps.get_mut((piece.id as usize).wrapping_sub('A' as usize))
                    {
                        *slot = cap.frame_time(t.handle).unwrap_or(0);
                    }
                }
            }
            {
                let mut st = shared.lock().unwrap();
                if st.video.epoch != epoch {
                    break;
                }
                for p in &mut st.video.pieces {
                    p.failed = failures.contains(&p.id);
                }
            }
            let texture = cap.convert()?;
            let converted = now();
            enc.input(&texture, index)?;
            if let Some(file) = trace.as_mut() {
                let [a, b, c, d] = stamps;
                let result = writeln!(file, "{converted},{index},{source},{start},{a},{b},{c},{d}");
                if result.is_err() || (index % 30 == 0 && file.flush().is_err()) {
                    trace = None;
                }
            }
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
    fn ambiguous_or_missing_target_stays_unbound() {
        assert_eq!(unique([1, 2].into_iter()), None);
        assert_eq!(unique([1].into_iter()), Some(1));
        assert_eq!(unique(std::iter::empty::<i32>()), None);
        let mut p = Piece::empty('A');
        p.target = Some(Target {
            handle: 555,
            pid: 42,
            thread: 3,
            title: "hidden title".into(),
        });
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("hidden title") && !json.contains("555"));
    }
    #[test]
    fn remote_snapshot_never_includes_local_titles_or_handles() {
        let mut v = Video::default();
        v.choices.push(Target {
            title: "local only".into(),
            ..Default::default()
        });
        assert_eq!(
            v.remote(0),
            json!({"epoch":0,"status":"denied","overlay":false,"pieces":[]})
        );
        v.command("pick", "unlisted");
        assert!(v.pieces.is_empty());
        v.command("dismiss", "");
        assert!(v.choices.is_empty());
    }
    #[test]
    fn closed_target_requires_new_selection() {
        let mut v = Video::default();
        for _ in 0..5 {
            v.add()
        }
        assert_eq!(v.pieces.len(), 4);
        v.pieces[0].target = Some(Target {
            handle: 0,
            thread: 1,
            pid: 1,
            title: "test".into(),
        });
        v.update();
        assert!(v.pieces[0].closed && v.pieces[0].target.is_none());
        v.command("up", "B");
        assert_eq!(v.pieces[0].id, 'B');
        v.command("remove", "A");
        v.add();
        assert_eq!(v.selected, 'A');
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
