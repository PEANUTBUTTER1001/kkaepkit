use crate::{
    capture,
    deck::{History, normal},
    video::unlocked,
};
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

// TLS control kind 0x0101. Session token, sequence, PC monotonic microseconds,
// operation and signed deltas, all integers in network byte order.
pub const SIZE: usize = 85;
pub struct Packet {
    pub seq: u64,
    time: u64,
    kind: u8,
    x: i32,
    y: i32,
}
impl Packet {
    pub fn decode(data: &[u8; SIZE], session: &str) -> crate::Result<Self> {
        if &data[..64] != session.as_bytes() {
            return Err("pad session".into());
        }
        let seq = u64::from_be_bytes(data[64..72].try_into()?);
        let time = u64::from_be_bytes(data[72..80].try_into()?);
        let kind = data[80];
        let x = i16::from_be_bytes([data[81], data[82]]) as i32;
        let y = i16::from_be_bytes([data[83], data[84]]) as i32;
        match kind {
            0 | 1 if (x != 0 || y != 0) && x.abs() <= 8192 && y.abs() <= 8192 => (),
            2 | 3 if x == 0 && y == 0 => (),
            _ => return Err("pad operation".into()),
        }
        Ok(Self {
            seq,
            time,
            kind,
            x,
            y,
        })
    }
    fn events(&self) -> Vec<INPUT> {
        let event = |flags, dx, dy, data| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    dx,
                    dy,
                    mouseData: data,
                    ..Default::default()
                },
            },
        };
        let button = |down, up| vec![event(down, 0, 0, 0), event(up, 0, 0, 0)];
        match self.kind {
            0 => vec![event(MOUSEEVENTF_MOVE, self.x, self.y, 0)],
            1 => {
                let mut batch = Vec::new();
                if self.y != 0 {
                    batch.push(event(MOUSEEVENTF_WHEEL, 0, 0, (-self.y) as u32))
                }
                if self.x != 0 {
                    batch.push(event(MOUSEEVENTF_HWHEEL, 0, 0, self.x as u32))
                }
                batch
            }
            2 => button(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            3 => button(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            _ => vec![],
        }
    }
    fn fresh(&self, now: u64) -> bool {
        self.time <= now.saturating_add(50_000) && now.saturating_sub(self.time) <= 250_000
    }
    pub fn apply(&self, allowed: bool, history: &mut History) -> (&'static str, &'static str) {
        if !history.accept(self.seq) || !allowed {
            return ("denied", "조작 권한과 입력 순서를 확인해 주세요.");
        }
        if !self.fresh(capture::now()) {
            return ("denied", "오래된 입력을 취소했어요.");
        }
        if !unlocked() {
            return ("denied", "PC 잠금을 해제해 주세요.");
        }
        let events = self.events();
        unsafe {
            if [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
                .iter()
                .any(|k| GetAsyncKeyState(k.0 as i32) < 0)
            {
                return ("denied", "PC 마우스 버튼을 먼저 놓아 주세요.");
            }
            if self.kind != 0 {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_err() {
                    return ("failed", "커서 위치를 확인할 수 없어요.");
                }
                let under = WindowFromPoint(pt);
                let focus = GetForegroundWindow();
                let safe = |h: HWND| {
                    let mut pid = 0;
                    GetWindowThreadProcessId(h, Some(&mut pid)) != 0 && normal(pid).unwrap_or(false)
                };
                if !safe(under)
                    || !safe(focus)
                    || WindowFromPoint(pt) != under
                    || GetForegroundWindow() != focus
                {
                    return ("denied", "관리자 권한 또는 확인할 수 없는 창이에요.");
                }
            }
            if !unlocked() || !self.fresh(capture::now()) {
                return ("denied", "입력을 취소했어요.");
            }
            if !deliver(&events, self.kind >= 2, |batch| {
                SendInput(batch, size_of::<INPUT>() as _) as usize
            }) {
                return ("failed", "마우스 입력을 보내지 못했어요.");
            }
        }
        ("pad", "")
    }
}
fn deliver(events: &[INPUT], click: bool, mut send: impl FnMut(&[INPUT]) -> usize) -> bool {
    if click {
        // Only down/up pairs can need compensation. Never replay a wheel event.
        crate::deck::deliver(events, send)
    } else {
        send(events) == events.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(kind: u8, x: i16, y: i16) -> Packet {
        let mut data = [0; SIZE];
        data[64..72].copy_from_slice(&1u64.to_be_bytes());
        data[72..80].copy_from_slice(&500000u64.to_be_bytes());
        data[80] = kind;
        data[81..83].copy_from_slice(&x.to_be_bytes());
        data[83..].copy_from_slice(&y.to_be_bytes());
        assert!(Packet::decode(&data, "wrong").is_err());
        Packet::decode(&data, &"\0".repeat(64)).unwrap()
    }
    #[test]
    fn session_age_permissions_and_order() {
        let p = packet(0, -1, 2);
        assert!(!p.fresh(750001) && p.fresh(750000) && !p.fresh(449999));
        let mut h = History::default();
        assert_eq!(p.apply(false, &mut h).0, "denied");
        assert_eq!(p.apply(true, &mut h).0, "denied");
        let mut b = Vec::new();
        crate::write(&mut b, &serde_json::json!({"op":"ping"})).unwrap();
        b[5] = 1;
        assert!(crate::read_control(&mut &b[..], "").is_err());
    }
    #[test]
    fn wire_is_session_only() {
        let session = "s".repeat(64);
        let mut wire = vec![0, 0, 0, 85, 1, 1];
        wire.extend_from_slice(session.as_bytes());
        wire.extend_from_slice(&42u64.to_be_bytes());
        wire.extend_from_slice(&99u64.to_be_bytes());
        wire.extend_from_slice(&[0, 0xff, 0xfd, 0, 5]);
        assert!(crate::read(&mut &wire[..]).is_err());
        let crate::Control::Pad(p) = crate::read_control(&mut &wire[..], &session).unwrap() else {
            panic!()
        };
        assert_eq!((p.seq, p.time, p.x, p.y), (42, 99, -3, 5));
        for kind in [2, 3, 4, 255] {
            wire[86] = kind;
            assert!(crate::read_control(&mut &wire[..], &session).is_err());
        }
    }
    #[test]
    fn relative_wheel_and_click_pairs() {
        unsafe {
            let m = packet(0, -23, 15).events()[0].Anonymous.mi;
            assert_eq!((m.dx, m.dy, m.dwFlags), (-23, 15, MOUSEEVENTF_MOVE));
            let w = packet(1, 7, 11).events();
            assert_eq!(w[0].Anonymous.mi.mouseData as i32, -11);
            assert_eq!(w[1].Anonymous.mi.mouseData, 7);
            for (kind, up) in [(2, MOUSEEVENTF_LEFTUP), (3, MOUSEEVENTF_RIGHTUP)] {
                let e = packet(kind, 0, 0).events();
                let mut calls = 0;
                assert!(!deliver(&e, true, |b| {
                    calls += 1;
                    assert_eq!(b.last().unwrap().Anonymous.mi.dwFlags, up);
                    1
                }));
                assert_eq!(calls, 2);
                let mut attempts = 0;
                assert!(!deliver(&e, true, |b| {
                    attempts += 1;
                    if attempts > 1 {
                        assert_eq!(b.len(), 1);
                    }
                    usize::from(attempts == 1 || attempts == 4)
                }));
                assert_eq!(attempts, 4);
            }
        }
    }
}
