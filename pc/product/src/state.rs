use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    net::{Shutdown, TcpStream},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub type Shared = Arc<Mutex<State>>;
#[derive(Clone, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    pub mask: u8,
}
impl Device {
    pub fn check_operation(&self, op: &str) -> &'static str {
        let permission = match op {
            "video" | "video.report" | "layout" => "view",
            "move" | "wheel" | "button" | "key" | "touch" | "pen" | "text" | "command" => "input",
            "clip" => "clip",
            "file" => "file",
            "camera" => "cam",
            _ => return "denied",
        };
        // Fallback for operations without a dedicated handler.
        if self.permits(permission) {
            "unsupported"
        } else {
            "denied"
        }
    }
    pub fn permits(&self, permission: &str) -> bool {
        PERMISSIONS
            .iter()
            .position(|&p| p == permission)
            .is_some_and(|i| self.mask & (1 << i) != 0)
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Registry {
    schema: u8,
    #[serde(default)]
    manual_only: bool,
    devices: BTreeMap<String, Device>,
}
pub struct Pending {
    pub id: String,
    pub fingerprint: String,
    pub name: String,
    pub code: String,
    pub confirmed: bool,
    pub approved: Option<u8>,
}
pub struct State {
    registry_path: std::path::PathBuf,
    pub(crate) task: task::Task,
    pub video: video::Video,
    pub deck: deck::Deck,
    pub(crate) profile: profile::Profile,
    registry: Registry,
    pub pending: Option<Pending>,
    until: Option<Instant>,
    blocked: Option<Instant>,
    failures: u8,
    pub online: Option<(String, TcpStream)>,
    pub address: String,
    pub error: String,
}
impl State {
    pub fn load(address: String) -> Result<Self> {
        let path = root().join("devices.json");
        let registry = if path.try_exists()? {
            let envelope: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
            if envelope["schema"] != 1 {
                return Err("unsupported registry".into());
            }
            let sealed: Vec<u8> = serde_json::from_value(envelope["protected"].clone())?;
            let db: Registry = serde_json::from_slice(&platform::protect(&sealed, false)?)?;
            if db.schema != 1 || db.devices.values().any(|d| d.mask > 31) {
                return Err("invalid registry".into());
            }
            db
        } else {
            Registry {
                schema: 1,
                ..Default::default()
            }
        };
        let profile = profile::Profile::load(&root().join("layouts.dat"));
        let (video, deck) = profile.start();
        Ok(Self {
            registry_path: path,
            registry,
            task: task::Task::load(root().join("tasks.dat")),
            profile,
            video,
            deck,
            pending: None,
            until: None,
            blocked: None,
            failures: 0,
            online: None,
            address,
            error: String::new(),
        })
    }
    fn update(&mut self, id: &str, device: Option<Device>) -> Result<()> {
        let mut db = self.registry.clone();
        if let Some(d) = device {
            db.devices.insert(id.into(), d);
        } else {
            db.devices.remove(id);
        }
        self.store_registry(db)
    }
    fn store_registry(&mut self, db: Registry) -> Result<()> {
        let sealed = platform::protect(&serde_json::to_vec(&db)?, true)?;
        platform::save(
            &self.registry_path,
            &serde_json::to_vec(&json!({"schema":1,"protected":sealed}))?,
        )?;
        self.registry = db;
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn test_device(&mut self, path: std::path::PathBuf, id: &str) -> Result<()> {
        self.registry_path = path;
        self.update(
            id,
            Some(Device {
                name: "probe".into(),
                mask: 3,
            }),
        )
    }
    pub fn reconnect(&self) -> bool {
        !self.registry.manual_only
    }
    pub fn device(&self, id: &str) -> Option<&Device> {
        self.registry.devices.get(id)
    }
    pub fn open(&self) -> bool {
        self.until.is_some_and(|end| Instant::now() < end) && !self.cooldown()
    }
    fn cooldown(&self) -> bool {
        self.blocked.is_some_and(|end| Instant::now() < end)
    }
    pub fn fail(&mut self) {
        if !self.open() {
            return;
        }
        self.failures += 1;
        if self.failures >= 5 {
            self.failures = 0;
            self.until = None;
            self.pending = None;
            self.blocked = Some(Instant::now() + Duration::from_secs(60));
        }
    }
    pub fn finish(&mut self, id: &str) -> Result<()> {
        let p = self
            .pending
            .as_ref()
            .filter(|p| p.id == id && p.confirmed && self.open())
            .ok_or("expired")?;
        let mask = p
            .approved
            .filter(|m| *m > 0 && *m <= 3)
            .ok_or("permission")?;
        let fp = p.fingerprint.clone();
        let name = p.name.clone();
        self.update(&fp, Some(Device { name, mask }))?;
        self.pending = None;
        self.until = None;
        self.failures = 0;
        Ok(())
    }
    pub fn poll_task(&mut self) {
        self.task.poll()
    }
    pub fn command(&mut self, v: &Value) -> Value {
        if v["v"] != VERSION {
            return json!({"error":"설정 앱과 엔진 버전이 달라요."});
        }
        if !self.open() {
            self.pending = None;
        }
        let key = v["id"].as_str().unwrap_or_default();
        let mask = v["mask"].as_u64().filter(|&x| x <= 3).map(|x| x as u8);
        self.task.local(v);
        self.profile.change(
            &root().join("layouts.dat"),
            &mut self.video,
            &mut self.deck,
            v,
        );
        match v["op"].as_str() {
            Some("reconnect") if matches!(key, "on" | "off") => {
                let mut db = self.registry.clone();
                db.manual_only = key == "off";
                if self.store_registry(db).is_err() {
                    self.error = "자동 연결 설정을 저장하지 못했어요.".into();
                }
            }
            Some("open") if !self.cooldown() && self.pending.is_none() => {
                self.until = Some(Instant::now() + Duration::from_secs(600));
                self.error.clear();
            }
            Some("cancel") => {
                self.until = None;
                self.pending = None;
            }
            Some("deny") if self.pending.as_ref().is_some_and(|p| p.id == key) => {
                self.pending = None;
            }
            Some("allow") if self.open() => {
                if let Some(p) = self
                    .pending
                    .as_mut()
                    .filter(|p| p.id == key && p.confirmed && p.approved.is_none())
                {
                    p.approved = mask.filter(|m| *m != 0);
                }
            }
            Some(op @ ("set" | "revoke")) if self.device(key).is_some() => {
                let value = if op == "revoke" {
                    None
                } else if let Some(mask) = mask {
                    Some(Device {
                        name: self.device(key).unwrap().name.clone(),
                        mask,
                    })
                } else {
                    return json!({"error":"권한 오류"});
                };
                if self.update(key, value).is_err() {
                    self.error = "등록 정보를 저장하지 못했어요.".into();
                } else if self.online.as_ref().is_some_and(|(fp, _)| fp == key) {
                    if op == "revoke" || mask.unwrap_or(0) & 1 == 0 {
                        self.video.stop();
                    }
                    if op == "revoke"
                        && let Some((_, s)) = self.online.take()
                    {
                        let _ = s.shutdown(Shutdown::Both);
                    }
                }
            }
            _ => (),
        }
        let devices:Vec<_>=self.registry.devices.iter().map(|(id,d)|json!({"id":id,"name":d.name,"mask":d.mask,"online":self.online.as_ref().is_some_and(|(fp,_)|fp==id)})).collect();
        let pending = self
            .pending
            .as_ref()
            .map(|p| json!({"id":p.id,"code":p.code,"name":p.name,"confirmed":p.confirmed}));
        json!({"reconnect":self.reconnect(),"task":self.task.snapshot(true),"profile":self.profile.local(),"deck":self.deck.snapshot(true),"video":self.video.local(),"v":1,"address":self.address,"open":self.open(),"blocked":self.cooldown(),"devices":devices,"pending":pending,"error":self.error})
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn empty() -> State {
        State {
            registry_path: std::path::PathBuf::new(),
            registry: Registry::default(),
            deck: Default::default(),
            task: Default::default(),
            profile: Default::default(),
            video: Default::default(),
            pending: None,
            until: None,
            blocked: None,
            failures: 0,
            online: None,
            address: String::new(),
            error: String::new(),
        }
    }
    #[test]
    fn video_session_is_bound_to_live_control_and_permission() {
        let mut s = empty();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        s.online = Some(("phone".into(), socket));
        s.video.session = "session".into();
        assert!(!video::permitted(&s, "phone", "session", 0));
        s.registry.devices.insert(
            "phone".into(),
            Device {
                name: "Q51".into(),
                mask: 2,
            },
        );
        assert!(!video::permitted(&s, "phone", "session", 0));
        s.registry.devices.get_mut("phone").unwrap().mask = 1;
        assert!(video::permitted(&s, "phone", "session", 0));
        assert!(!video::permitted(&s, "phone", "old", 0));
        assert!(!video::permitted(&s, "other", "session", 0));
        s.video.stop();
        assert!(!video::permitted(&s, "phone", "session", 0));
        s.online = None;
        assert!(!video::permitted(&s, "phone", "session", 1));
    }
    #[test]
    fn all_masks() {
        for mask in 0..32 {
            let d = Device {
                name: String::new(),
                mask,
            };
            for (i, p) in PERMISSIONS.iter().enumerate() {
                assert_eq!(d.permits(p), mask & (1 << i) != 0)
            }
            assert!(!d.permits("unknown"));
            for (i, op) in ["video", "key", "clip", "file", "camera"]
                .iter()
                .enumerate()
            {
                assert_eq!(
                    d.check_operation(op),
                    if mask & (1 << i) != 0 {
                        "unsupported"
                    } else {
                        "denied"
                    }
                );
            }
            assert_eq!(d.check_operation("unknown"), "denied");
        }
    }
    #[test]
    fn recovery_permissions_and_revocation() {
        let mut s = empty();
        s.registry = serde_json::from_str(r#"{"schema":1,"devices":{}}"#).unwrap();
        assert!(s.reconnect());
        let path = std::env::temp_dir().join(format!("kkaep-{}.json", hex(&random().unwrap())));
        s.registry_path = path.clone();
        s.command(&json!({"v":1,"op":"reconnect","id":"off"}));
        assert!(!s.reconnect());
        s.update(
            "probe",
            Some(Device {
                name: "probe".into(),
                mask: 3,
            }),
        )
        .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut other, _) = listener.accept().unwrap();
        other
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        s.online = Some(("probe".into(), socket));
        for mask in [1, 2, 0, 3] {
            s.command(&json!({"v":1,"op":"set","id":"probe","mask":mask}));
            assert_eq!(s.device("probe").unwrap().mask, mask);
            assert!(s.online.is_some());
        }
        s.command(&json!({"v":1,"op":"revoke","id":"probe"}));
        assert!(s.online.is_none() && s.device("probe").is_none());
        assert_eq!(std::io::Read::read(&mut other, &mut [0]).unwrap(), 0);
        let envelope: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let data: Vec<u8> = serde_json::from_value(envelope["protected"].clone()).unwrap();
        let saved: Registry =
            serde_json::from_slice(&platform::protect(&data, false).unwrap()).unwrap();
        assert!(saved.manual_only && saved.devices.is_empty());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn throttle() {
        let mut s = empty();
        s.command(&json!({"op":"open","v":1}));
        for _ in 0..5 {
            s.fail()
        }
        assert!(s.cooldown());
        assert!(!s.open());
        s.command(&json!({"op":"open","v":1}));
        assert!(!s.open());
    }
    #[test]
    fn one_sided_and_stale() {
        let mut s = empty();
        s.command(&json!({"op":"open","v":1}));
        s.pending = Some(Pending {
            id: "a".into(),
            fingerprint: String::new(),
            name: String::new(),
            code: String::new(),
            confirmed: false,
            approved: None,
        });
        for (id, mask) in [("a", 1), ("b", 1), ("a", 0), ("a", 4)] {
            s.command(&json!({"op":"allow","v":1,"id":id,"mask":mask}));
            assert!(s.finish("a").is_err());
            s.pending.as_mut().unwrap().confirmed = true;
        }
        s.until = Some(Instant::now());
        assert!(s.finish("a").is_err());
    }
}
