use crate::{
    Result,
    deck::Deck,
    platform,
    video::{Arrangement, Video},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Serialize, Deserialize)]
struct Layout {
    ratio: u8,
    video: Arrangement,
    deck: Deck,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            ratio: 42,
            video: Default::default(),
            deck: Default::default(),
        }
    }
}
impl Layout {
    fn valid(&self) -> bool {
        (25..=75).contains(&self.ratio) && self.video.valid() && self.deck.valid()
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Preset {
    id: u64,
    name: String,
    layout: Layout,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Profile {
    schema: u8,
    active: Layout,
    saved: Vec<Preset>,
    #[serde(skip)]
    undo: Option<(usize, Preset)>,
    #[serde(skip)]
    notice: String,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            schema: 1,
            active: Layout::default(),
            saved: vec![],
            undo: None,
            notice: String::new(),
        }
    }
}
const ERROR: &str = "구성을 저장하지 못했어요. 이전 설정을 유지해요.";
impl Profile {
    fn decode(path: &Path) -> Result<Self> {
        let bytes = platform::protect(&std::fs::read(path)?, false)?;
        let v: Self = serde_json::from_slice(&bytes)?;
        if v.schema != 1
            || !v.active.valid()
            || !v
                .saved
                .iter()
                .all(|p| p.layout.valid() && p.name.chars().count() <= 30)
        {
            return Err("invalid layout".into());
        }
        Ok(v)
    }
    fn store(&self, path: &Path) -> Result<()> {
        let bytes = platform::protect(&serde_json::to_vec(self)?, true)?;
        if path.exists() && Self::decode(path).is_ok() {
            platform::save(&path.with_extension("bak"), &std::fs::read(path)?)?;
        }
        platform::save(path, &bytes)
    }
    pub fn load(path: &Path) -> Self {
        let backup = path.with_extension("bak");
        let mut p = Self::default();
        if path.exists() || backup.exists() {
            if let Ok(current) = Self::decode(path) {
                return current;
            }
            if let Ok(mut last) = Self::decode(&backup) {
                last.notice = if last.store(path).is_ok() {
                    "정상 사본에서 구성을 복구했어요."
                } else {
                    ERROR
                }
                .into();
                return last;
            }
            p.notice = "구성이 손상되어 초기 배치를 사용해요. 저장한 구성을 확인해 주세요.".into();
            p.active.deck.clear_buttons();
        } else {
            match Deck::migrate(&path.with_file_name("buttons.json")) {
                Ok(deck) => p.active.deck = deck,
                Err(_) => {
                    p.active.deck.clear_buttons();
                    p.notice = "기존 버튼을 읽지 못했어요. 원본은 유지했어요.".into();
                    return p;
                }
            }
            if p.store(path).is_err() {
                p.notice = ERROR.into()
            }
        }
        p
    }
    pub fn start(&self) -> (Video, Deck) {
        let mut video = Video::default();
        video.restore(self.active.video.clone());
        (video, self.active.deck.clone())
    }
    pub fn ratio(&self) -> u8 {
        self.active.ratio
    }
    pub fn local(&self) -> Value {
        let rows:Vec<_>=self.saved.iter().map(|p|json!({"id":p.id.to_string(),"name":p.name,"count":p.layout.video.count(),"ratio":p.layout.ratio})).collect();
        json!({"ratio":self.ratio(),"saved":rows,"undo":self.undo.is_some(),"notice":self.notice})
    }
    pub fn change(&mut self, path: &Path, video: &mut Video, deck: &mut Deck, v: &Value) -> bool {
        let op = v["op"].as_str().unwrap_or_default();
        let key = v["id"].as_str().unwrap_or_default();
        if !matches!(
            op,
            "ratio"
                | "preset.save"
                | "preset.load"
                | "preset.delete"
                | "preset.undo"
                | "deck.save"
                | "deck.remove"
                | "add"
                | "remove"
                | "pick"
                | "toggle"
                | "up"
                | "full"
                | "crop"
                | "select"
        ) {
            video.command(op, key);
            return false;
        }
        let mut next = self.clone();
        let mut new_deck = deck.clone();
        let mut restore = false;
        let mut before = None;
        let mut message = "";
        match op {
            "ratio" => {
                let Some(value) = v["mask"].as_u64().filter(|v| (25..=75).contains(v)) else {
                    return false;
                };
                if value == self.ratio() as u64 {
                    return true;
                }
                next.active.ratio = value as u8;
            }
            "preset.save" => {
                let name = key.trim();
                if name.chars().count() > 30 || name.chars().any(char::is_control) {
                    self.notice = "구성 이름을 확인해 주세요.".into();
                    return false;
                }
                let last = next
                    .saved
                    .iter()
                    .map(|p| p.id)
                    .chain(next.undo.iter().map(|(_, p)| p.id))
                    .max()
                    .unwrap_or_default();
                let id = (SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64)
                    .max(last.saturating_add(1));
                let layout = Layout {
                    ratio: self.ratio(),
                    video: video.arrangement(),
                    deck: deck.detached(deck.revision()),
                };
                next.saved.insert(
                    0,
                    Preset {
                        id,
                        name: if name.is_empty() {
                            "개발자 구성"
                        } else {
                            name
                        }
                        .into(),
                        layout,
                    },
                );
                message = "구성을 저장했어요.";
            }
            "preset.load" | "preset.delete" => {
                let Some(i) = next.saved.iter().position(|p| p.id.to_string() == key) else {
                    return false;
                };
                if op == "preset.delete" {
                    next.undo = Some((i, next.saved.remove(i)));
                    message = "저장한 구성을 지웠어요.";
                } else {
                    next.active = next.saved[i].layout.clone();
                    new_deck = next.active.deck.detached(deck.revision() + 1);
                    restore = true;
                    message = "구성을 불러왔어요. 지정 단축키의 받는 창을 다시 선택해 주세요.";
                }
            }
            "preset.undo" => {
                let Some((i, preset)) = next.undo.take() else {
                    return false;
                };
                next.saved.insert(i.min(next.saved.len()), preset);
                message = "삭제를 되돌렸어요.";
            }
            "deck.save" | "deck.remove" => {
                new_deck.edit(op, v, video);
                if new_deck.revision() == deck.revision() {
                    *deck = new_deck;
                    return false;
                }
            }
            "add" | "remove" | "pick" | "toggle" | "up" | "full" | "crop" | "select" => {
                before = Some(video.arrangement());
                video.command(op, key);
            }
            _ => {
                video.command(op, key);
                return false;
            }
        }
        if !restore {
            next.active.video = video.arrangement()
        }
        next.active.deck = new_deck.detached(new_deck.revision());
        next.notice = message.into();
        if !next.active.valid() || next.store(path).is_err() {
            if let Some(old) = before {
                video.apply(old)
            }
            self.notice = ERROR.into();
            return false;
        }
        if restore {
            video.restore(next.active.video.clone())
        }
        if self.ratio() != next.ratio() && !restore {
            video.stop();
        }
        *deck = new_deck;
        *self = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshots_are_independent_and_recoverable() {
        let dir =
            std::env::temp_dir().join(format!("kk9-{}", crate::hex(&crate::random().unwrap())));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("layouts.dat");
        let legacy = dir.join("buttons.json");
        let original = serde_json::to_vec(&Deck::default()).unwrap();
        std::fs::write(&legacy, &original).unwrap();
        let mut p = Profile::load(&path);
        let (mut v, mut d) = p.start();
        assert_eq!(p.ratio(), 42);
        let mut change = |op: &str, id: &str, n: u8| {
            p.change(&path, &mut v, &mut d, &json!({"op":op,"id":id,"mask":n}))
        };
        assert!(!change("ratio", "", 24));
        assert!(!change("ratio", "", 76));
        assert!(change("ratio", "", 25));
        assert!(change("add", "", 0));
        assert!(change("toggle", "A", 0));
        assert!(change("preset.save", "  ", 0));
        assert!(change("preset.save", "개발자 구성", 0));
        assert!(change("ratio", "", 75));
        assert!(change("remove", "A", 0));
        assert!(!change("deck.remove", "", 0));
        assert_eq!(std::fs::read(&legacy).unwrap(), original);
        let mut p = Profile::load(&path);
        assert_eq!(p.ratio(), 75);
        assert_eq!(p.saved.len(), 2);
        assert_eq!(p.saved[1].name, "개발자 구성");
        let id = p.saved[0].id.to_string();
        assert!(p.change(
            &path,
            &mut v,
            &mut d,
            &json!({"op":"preset.delete","id":id})
        ));
        assert_eq!(p.saved.len(), 1);
        assert!(p.change(&path, &mut v, &mut d, &json!({"op":"preset.undo"})));
        assert_eq!(p.saved.len(), 2);
        let rev = d.revision();
        assert!(p.change(&path, &mut v, &mut d, &json!({"op":"preset.load","id":id})));
        assert_eq!(d.revision(), rev + 1);
        assert_eq!(v.local()["pieces"][0]["shown"], false);
        assert_eq!(p.ratio(), 25);
        assert!(!p.change(
            &dir.join("missing/test.dat"),
            &mut v,
            &mut d,
            &json!({"op":"remove","id":"A"})
        ));
        assert_eq!(v.local()["pieces"][0]["id"], "A");
        std::fs::write(&path, b"broken").unwrap();
        let recovered = Profile::load(&path);
        assert_eq!(recovered.ratio(), 75);
        assert!(!recovered.notice.is_empty());
        for file in [legacy, path.with_extension("bak"), path] {
            std::fs::remove_file(file).unwrap()
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
