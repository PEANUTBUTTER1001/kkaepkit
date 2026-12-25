#[cfg(test)]
use crate::platform;
use crate::{
    Result,
    video::{Target, unlocked},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::VecDeque, path::Path};
use windows::Win32::{
    Foundation::*,
    Security::*,
    System::Threading::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Button {
    name: String,
    shortcut: String,
    icon: u8,
    color: u8,
    pressed: u8,
    disabled: u8,
    w: u8,
    h: u8,
    // A saved binding never silently becomes a foreground shortcut after a restart.
    bound: bool,
    #[serde(skip)]
    target: Option<Target>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Deck {
    schema: u8,
    revision: u32,
    items: Vec<Button>,
    #[serde(skip)]
    notice: String,
}
impl Default for Deck {
    fn default() -> Self {
        let items = [
            ("저장", "Ctrl+S", 0, 0, true),
            ("실행 취소", "Ctrl+Z", 1, 0, false),
            ("중단점", "F9", 4, 4, true),
            ("로그 지우기", "Ctrl+L", 5, 0, false),
            ("창 전환", "Alt+Tab", 6, 1, false),
        ]
        .into_iter()
        .map(|(n, k, icon, color, bound)| Button {
            name: n.into(),
            shortcut: k.into(),
            icon,
            color,
            pressed: color,
            disabled: 0,
            w: if icon == 6 { 2 } else { 1 },
            h: 1,
            bound,
            target: None,
        })
        .collect();
        Self {
            schema: 1,
            revision: 1,
            items,
            notice: String::new(),
        }
    }
}
fn keys(s: &str) -> Option<Vec<u16>> {
    let mut out = vec![];
    for part in s.split('+') {
        let k = match part.trim().to_ascii_uppercase().as_str() {
            "CTRL" => 17,
            "SHIFT" => 16,
            "ALT" => 18,
            "WIN" => 91,
            "TAB" => 9,
            "SPACE" => 32,
            "ENTER" => 13,
            "ESC" => 27,
            "BACKSPACE" => 8,
            "DELETE" => 46,
            "INSERT" => 45,
            "HOME" => 36,
            "END" => 35,
            "PAGEUP" => 33,
            "PAGEDOWN" => 34,
            "LEFT" => 37,
            "UP" => 38,
            "RIGHT" => 39,
            "DOWN" => 40,
            t if t.len() == 1 && t.as_bytes()[0].is_ascii_alphanumeric() => t.as_bytes()[0] as u16,
            t if t.starts_with('F') => {
                111 + t[1..]
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (1..=24).contains(n))?
            }
            _ => return None,
        };
        if out.contains(&k) || out.last().is_some_and(|v| !matches!(*v, 16..=18 | 91)) {
            return None;
        }
        out.push(k);
    }
    Some(out)
}
impl Button {
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.chars().count() <= 48
            && !self.name.chars().any(char::is_control)
            && self.shortcut.len() <= 48
            && keys(&self.shortcut).is_some()
            && self.icon < 21
            && [self.color, self.pressed, self.disabled]
                .iter()
                .all(|c| *c < 6)
            && (1..=4).contains(&self.w)
            && (1..=4).contains(&self.h)
    }
}
impl Deck {
    pub(crate) fn valid(&self) -> bool {
        self.schema == 1
            && (1..=i32::MAX as u32).contains(&self.revision)
            && self.items.len() <= 64
            && self.items.iter().all(Button::valid)
    }
    pub(crate) fn clear_buttons(&mut self) {
        self.items.clear()
    }
    pub(crate) fn revision(&self) -> u32 {
        self.revision
    }
    pub(crate) fn detached(&self, revision: u32) -> Self {
        let mut d = self.clone();
        d.revision = revision;
        d.notice.clear();
        for b in &mut d.items {
            b.target = None;
        }
        d
    }
    pub(crate) fn migrate(path: &Path) -> Result<Self> {
        if !path.exists() && !path.with_extension("bak").exists() {
            return Ok(Self::default());
        }
        Self::decode(path).or_else(|_| Self::decode(&path.with_extension("bak")))
    }
    fn decode(path: &Path) -> Result<Self> {
        let d: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        if !d.valid() {
            return Err("invalid buttons".into());
        }
        Ok(d)
    }
    #[cfg(test)]
    pub fn load(path: &Path) -> Self {
        if !path.exists() && !path.with_extension("bak").exists() {
            return Self::default();
        }
        Self::decode(path).unwrap_or_else(|_| {
            let mut d = Self::decode(&path.with_extension("bak")).unwrap_or_else(|_| Self {
                items: vec![],
                ..Default::default()
            });
            d.notice = if platform::save(path, &serde_json::to_vec(&d).unwrap()).is_ok() {
                "버튼 설정 손상 · 복구된 구성을 확인해 주세요."
            } else {
                "버튼 설정 복구 실패"
            }
            .into();
            d
        })
    }
    #[cfg(test)]
    fn store(&self, path: &Path) -> Result<()> {
        if let Ok(old) = Self::decode(path) {
            platform::save(&path.with_extension("bak"), &serde_json::to_vec(&old)?)?
        }
        platform::save(path, &serde_json::to_vec(self)?)
    }
    pub fn edit(&mut self, op: &str, v: &Value, video: &crate::video::Video) {
        let result = (|| -> Result<()> {
            if v["revision"] != self.revision {
                return Err("다른 변경이 있어요. 다시 선택해 주세요.".into());
            }
            let i = v["index"].as_u64().filter(|i| *i <= 64).ok_or("index")? as usize;
            let mut next = self.clone();
            if op == "deck.remove" && i < next.items.len() {
                next.items.remove(i);
            } else if op == "deck.save" && i <= next.items.len() && i < 64 {
                let mut b: Button = serde_json::from_value(v["button"].clone())
                    .map_err(|_| "버튼 설정을 확인해 주세요.")?;
                if !b.valid() {
                    return Err("이름·크기·단축키를 확인해 주세요.".into());
                }
                let target = v["target"].as_str().ok_or("target")?;
                b.bound = !target.is_empty();
                b.target = match target {
                    "" => None,
                    "keep" => self
                        .items
                        .get(i)
                        .filter(|b| b.bound)
                        .ok_or("받는 창을 선택해 주세요.")?
                        .target
                        .clone(),
                    id => Some(video.choice(id).ok_or("받는 창을 다시 선택해 주세요.")?),
                };
                if i == next.items.len() {
                    next.items.push(b)
                } else {
                    next.items[i] = b
                }
            } else {
                return Err("버튼을 다시 선택해 주세요.".into());
            }
            next.revision = next.revision.checked_add(1).ok_or("revision")?;
            next.notice = "저장했어요.".into();
            *self = next;
            Ok(())
        })();
        if let Err(e) = result {
            self.notice = e.to_string()
        }
    }
    pub fn snapshot(&self, local: bool) -> Value {
        let items: Vec<_> = self
            .items
            .iter()
            .map(|b| {
                let mut row = serde_json::to_value(b).unwrap();
                if local {
                    row["target"] = json!(
                        b.target
                            .as_ref()
                            .filter(|t| t.status() != "closed")
                            .map(|t| &t.title)
                    );
                } else {
                    row.as_object_mut().unwrap().remove("shortcut");
                    row["available"] =
                        json!(!b.bound || b.target.as_ref().is_some_and(|t| t.status() == "ready"))
                }
                row
            })
            .collect();
        json!({"revision":self.revision,"items":items,"notice":if local{&self.notice}else{""}})
    }
    pub fn run(
        &self,
        v: &Value,
        allowed: bool,
        history: &mut History,
    ) -> (&'static str, &'static str) {
        if !history.accept(v["seq"].as_u64().unwrap_or_default()) {
            return ("denied", "중복되거나 잘못된 명령이에요.");
        }
        if !allowed {
            return ("denied", "이 휴대폰은 조작이 꺼져 있어요.");
        }
        if v["revision"] != self.revision {
            return ("denied", "버튼 구성이 바뀌었어요.");
        }
        let Some(b) = v["index"].as_u64().and_then(|i| self.items.get(i as usize)) else {
            return ("denied", "등록되지 않은 버튼이에요.");
        };
        if b.bound && b.target.as_ref().is_none_or(|t| t.status() != "ready") {
            return ("failed", "PC에서 받는 창을 다시 선택해 주세요.");
        }
        match inject(b) {
            Ok(true) => ("sent", "창을 전환하고 보냈어요."),
            Ok(false) => ("sent", "보냈어요."),
            Err(e) => e,
        }
    }
}
#[derive(Default)]
pub struct History(VecDeque<u64>);
impl History {
    pub(crate) fn accept(&mut self, n: u64) -> bool {
        if n == 0 || self.0.back().is_some_and(|last| *last >= n) {
            return false;
        }
        if self.0.len() == 256 {
            self.0.pop_front();
        }
        self.0.push_back(n);
        true
    }
}
pub(crate) fn normal(pid: u32) -> windows::core::Result<bool> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(process);
        opened?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as _,
            &mut len,
        );
        let _ = CloseHandle(token);
        result?;
        Ok(elevation.TokenIsElevated == 0)
    }
}
fn event(k: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP
    }
    if matches!(k, 33..=40 | 45 | 46 | 91) {
        flags |= KEYEVENTF_EXTENDEDKEY
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(k),
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
fn sequence(keys: &[u16]) -> Vec<INPUT> {
    keys.iter()
        .map(|&k| event(k, false))
        .chain(keys.iter().rev().map(|&k| event(k, true)))
        .collect()
}
type Failure = (&'static str, &'static str);
// For an interrupted batch only the unpaired downs require compensation.
pub(crate) fn deliver(batch: &[INPUT], mut send: impl FnMut(&[INPUT]) -> usize) -> bool {
    let sent = send(batch);
    if sent == batch.len() {
        return true;
    }
    let mut owed = sent.min(batch.len() - sent);
    for _ in 0..3 {
        if owed == 0 {
            break;
        }
        owed -= send(&batch[batch.len() - owed..]);
    }
    false
}
fn inject(b: &Button) -> std::result::Result<bool, Failure> {
    let fail = ("failed", "받는 창을 확인할 수 없어요.");
    let locked = ("denied", "PC 잠금을 해제해 주세요.");
    if !unlocked() {
        return Err(locked);
    }
    let keys = keys(&b.shortcut).ok_or(fail)?;
    let batch = sequence(&keys);
    unsafe {
        let current = GetForegroundWindow();
        let h = b.target.as_ref().map_or(current, Target::hwnd);
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(h, Some(&mut pid));
        if thread == 0
            || !IsWindowVisible(h).as_bool()
            || IsIconic(h).as_bool()
            || pid == std::process::id()
        {
            return Err(fail);
        }
        if !normal(pid).map_err(|_| fail)? {
            return Err((
                "denied",
                "관리자 권한 창에는 단축키를 보낼 수 없어요. PC에서 다른 창을 선택해 주세요.",
            ));
        }
        if h != current && !SetForegroundWindow(h).as_bool() {
            return Err(("failed", "PC에서 받는 창을 먼저 선택해 주세요."));
        }
        if !unlocked() {
            return Err(locked);
        }
        if [16, 17, 18, 91, 92]
            .iter()
            .chain(&keys)
            .any(|&k| GetAsyncKeyState(k as i32) < 0)
        {
            return Err(("denied", "PC에서 누른 키를 먼저 놓아 주세요."));
        }
        let mut check = 0;
        if GetWindowThreadProcessId(h, Some(&mut check)) != thread
            || check != pid
            || b.target.as_ref().is_some_and(|t| t.status() != "ready")
            || GetForegroundWindow() != h
        {
            return Err(fail);
        }
        // One indivisible tap. Only release our own unmatched prefix on partial insertion.
        if !deliver(&batch, |events| {
            SendInput(events, size_of::<INPUT>() as _) as usize
        }) {
            return Err(("failed", "단축키를 보내지 못했어요."));
        }
        Ok(h != current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_tap_balances_every_modifier() {
        for (s, expected) in [
            ("Ctrl+Shift+S", vec![17, 16, 83]),
            ("Alt+Tab", vec![18, 9]),
            ("F9", vec![120]),
            ("Win+Left", vec![91, 37]),
            ("Ctrl", vec![17]),
        ] {
            let keys = keys(s).unwrap();
            assert_eq!(keys, expected);
            let events = sequence(&keys);
            let mut held = vec![];
            for (i, e) in events.iter().enumerate() {
                let k = unsafe { e.Anonymous.ki };
                if k.dwFlags.contains(KEYEVENTF_KEYUP) {
                    assert_eq!(held.pop(), Some(k.wVk.0))
                } else {
                    assert_eq!(expected[i], k.wVk.0);
                    held.push(k.wVk.0)
                }
            }
            assert!(held.is_empty())
        }
        for bad in [
            "",
            "Ctrl+",
            "F25",
            "A+B",
            "Ctrl+Ctrl+S",
            "key:abc",
            "cmd.exe",
        ] {
            assert!(keys(bad).is_none())
        }
    }
    #[test]
    fn interrupted_sequence_releases_only_inserted_keys() {
        let batch = sequence(&[17, 16, 83]);
        for limit in 0..batch.len() {
            let mut pressed = Vec::new();
            let mut first = true;
            assert!(!deliver(&batch, |events| {
                let count = if first {
                    first = false;
                    limit
                } else {
                    1
                };
                for e in &events[..count] {
                    let k = unsafe { e.Anonymous.ki };
                    if k.dwFlags.contains(KEYEVENTF_KEYUP) {
                        assert_eq!(pressed.pop(), Some(k.wVk.0))
                    } else {
                        pressed.push(k.wVk.0)
                    }
                }
                count
            }));
            assert!(pressed.is_empty());
        }
    }
    #[test]
    fn reject_untrusted_stale_and_unbound_commands() {
        let deck = Deck::default();
        let mut h = History::default();
        let cmd = |seq, revision, index| json!({"seq":seq,"revision":revision,"index":index});
        assert_eq!(deck.run(&cmd(1, 1, 1), false, &mut h).0, "denied");
        assert_eq!(deck.run(&cmd(1, 1, 1), true, &mut h).0, "denied");
        assert_eq!(deck.run(&cmd(2, 2, 1), true, &mut h).0, "denied");
        assert_eq!(deck.run(&cmd(3, 1, 99), true, &mut h).0, "denied");
        assert_eq!(deck.run(&cmd(4, 1, 0), true, &mut h).0, "failed");
        for n in 5..300 {
            assert!(h.accept(n))
        }
        assert_eq!(h.0.len(), 256);
        assert!(!h.accept(1));
        assert!(deck.snapshot(false)["items"][0].get("shortcut").is_none());
    }
    #[test]
    fn restore_last_valid_button_file() {
        let p = std::env::temp_dir().join(format!("kkaepkit-{}-buttons.json", std::process::id()));
        let mut d = Deck::default();
        d.store(&p).unwrap();
        d.items.remove(0);
        d.store(&p).unwrap();
        assert_eq!(Deck::load(&p).items.len(), 4);
        std::fs::write(&p, "{").unwrap();
        let old = Deck::load(&p);
        assert_eq!(old.items.len(), 5);
        assert!(old.items[0].bound && old.items[0].target.is_none());
        assert!(!old.notice.is_empty());
        assert_eq!(Deck::decode(&p).unwrap().items.len(), 5);
        std::fs::remove_file(&p).unwrap();
        std::fs::remove_file(p.with_extension("bak")).unwrap();
    }
}
