use crate::{Result, deck, job::Process, platform, video};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
#[derive(Default, Clone, Serialize, Deserialize)]
struct Spec {
    #[serde(default)]
    generation: u64,
    name: String,
    dir: String,
    cmd: String,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Run {
    #[serde(default)]
    generation: u64,
    start: u64,
    ms: u64,
    state: String,
    code: Option<u32>,
    tail: String,
    name: String,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct File {
    schema: u8,
    spec: Spec,
    runs: Vec<Run>,
}
#[derive(Default)]
pub(crate) struct Task {
    path: PathBuf,
    data: File,
    live: Option<(Instant, Process)>,
    revision: u64,
    notice: String,
}
fn read(path: &Path) -> Result<File> {
    let f: File = serde_json::from_slice(&platform::protect(&std::fs::read(path)?, false)?)?;
    if f.schema != 1 || f.runs.len() > 12 {
        return Err("task schema".into());
    }
    Ok(f)
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
impl Task {
    pub fn load(path: PathBuf) -> Self {
        let mut t = Self {
            path,
            revision: now(),
            ..Default::default()
        };
        let bak = t.path.with_extension("bak");
        if t.path.exists() || bak.exists() {
            match read(&t.path) {
                Ok(data) => t.data = data,
                Err(_) => {
                    t.notice = "기록 손상으로 명령을 다시 등록해 주세요.".into();
                    if let Ok(mut data) = read(&bak) {
                        // Do not silently re-enable an older command.
                        data.spec.cmd.clear();
                        t.data = data;
                        t.notice = "기록 사본을 복원했어요. 명령을 다시 등록해 주세요.".into();
                    }
                }
            }
        }
        t.data.schema = 1;
        if let Some(r) = t.data.runs.last_mut().filter(|r| r.state == "run") {
            r.state = "unk".into();
            t.notice = "엔진 종료로 빌드 결과를 확인할 수 없어요.".into();
            t.persist();
        }
        t
    }
    fn store(&self) -> Result<()> {
        let bytes = platform::protect(&serde_json::to_vec(&self.data)?, true)?;
        if read(&self.path).is_ok() {
            platform::save(
                &self.path.with_extension("bak"),
                &std::fs::read(&self.path)?,
            )?;
        }
        platform::save(&self.path, &bytes)
    }
    fn persist(&mut self) -> bool {
        if self.store().is_err() {
            self.notice = "작업 기록을 저장하지 못했어요.".into();
            return false;
        }
        true
    }
    fn save(&mut self, v: &Value) -> &'static str {
        let field = |k: &str| v[k].as_str().unwrap_or_default().trim().to_owned();
        let mut s = Spec {
            generation: self.data.spec.generation,
            name: field("name"),
            dir: field("dir"),
            cmd: field("cmd"),
        };
        if s.cmd.is_empty() {
            return "실행할 명령을 입력해 주세요.";
        }
        if s.name.chars().count() > 60
            || s.cmd.len() > 8192
            || s.dir.len() > 4096
            || [&s.name, &s.cmd, &s.dir]
                .iter()
                .any(|s| s.chars().any(char::is_control))
        {
            return "이름과 명령, 폴더를 확인해 주세요.";
        }
        if !matches!(Path::new(&s.dir).components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
            || !Path::new(&s.dir).is_absolute()
            || !Path::new(&s.dir).is_dir()
        {
            return "존재하는 작업 폴더의 전체 경로를 입력해 주세요.";
        }
        if s.name.is_empty() {
            s.name = "빌드".into()
        }
        if s.name != self.data.spec.name
            || s.cmd != self.data.spec.cmd
            || s.dir != self.data.spec.dir
        {
            s.generation = s.generation.saturating_add(1);
        }
        let old = std::mem::replace(&mut self.data.spec, s);
        if !self.persist() {
            self.data.spec = old;
            return "명령을 저장하지 못했어요.";
        }
        self.revision += 1;
        "명령을 저장했어요."
    }
    pub fn local(&mut self, v: &Value) {
        let op = v["op"].as_str().unwrap_or_default();
        let msg = match op {
            "task.save" => self.save(v),
            "task.run" | "task.stop" => self.action(
                op,
                v["id"].as_str().and_then(|id| id.parse().ok()),
                video::unlocked(),
            ),
            _ => return,
        };
        self.notice = msg.into();
    }
    pub fn remote(
        &mut self,
        v: &Value,
        allowed: bool,
        history: &mut deck::History,
    ) -> &'static str {
        if !history.accept(v["seq"].as_u64().unwrap_or_default())
            || !allowed
            || v.as_object().is_none_or(|o| {
                o.keys()
                    .any(|k| !matches!(k.as_str(), "op" | "session" | "seq" | "revision" | "v"))
            })
        {
            return "허용되지 않은 빌드 요청이에요.";
        }
        self.action(
            v["op"].as_str().unwrap_or_default(),
            v["revision"].as_u64(),
            video::unlocked(),
        )
    }
    fn action(&mut self, op: &str, id: Option<u64>, allowed: bool) -> &'static str {
        self.poll();
        if !allowed || id != Some(self.revision) {
            return "잠금 또는 변경된 작업 상태를 확인해 주세요.";
        }
        if op == "task.stop" {
            if self.live.is_none() {
                return "실행 중인 빌드가 없어요.";
            }
            self.finish("stop", None);
            return "중지했어요.";
        }
        if op != "task.run" || self.live.is_some() {
            return "이미 빌드하고 있어요.";
        }
        let s = &self.data.spec;
        if s.cmd.is_empty() || !Path::new(&s.dir).is_dir() {
            return "PC에서 명령과 폴더를 확인해 주세요.";
        }
        if !deck::normal(std::process::id()).unwrap_or(false) {
            return "PC 앱을 일반 권한으로 실행해 주세요.";
        }
        self.notice.clear();
        let old = self.data.runs.clone();
        self.data.runs.push(Run {
            generation: s.generation,
            start: now(),
            state: "run".into(),
            name: s.name.clone(),
            ..Default::default()
        });
        if self.data.runs.len() > 12 {
            self.data.runs.remove(0);
        }
        if !self.persist() {
            self.data.runs = old;
            return "작업 기록을 저장하지 못했어요.";
        }
        self.revision += 1;
        let s = &self.data.spec;
        match Process::launch(&s.dir, &s.cmd) {
            Ok(p) => {
                self.live = Some((Instant::now(), p));
                "빌드를 시작했어요."
            }
            Err(_) => {
                self.finish("fail", None);
                "빌드를 시작하지 못했어요."
            }
        }
    }
    fn finish(&mut self, state: &str, code: Option<u32>) {
        let r = self.data.runs.last_mut().unwrap();
        r.state = state.into();
        r.code = code;
        if let Some((since, process)) = self.live.take() {
            r.ms = since.elapsed().as_millis() as u64;
            r.tail = process.finish();
        }
        self.revision += 1;
        self.persist();
    }
    pub fn poll(&mut self) {
        if let Some((_, p)) = &self.live {
            match p.code() {
                Ok(Some(code)) => self.finish(if code == 0 { "ok" } else { "fail" }, Some(code)),
                Err(_) => self.finish("unk", None),
                Ok(None) => (),
            }
        }
    }
    pub fn snapshot(&self, local: bool) -> Value {
        let mut times: Vec<_> = self
            .data
            .runs
            .iter()
            .filter(|r| r.state == "ok")
            .map(|r| r.ms)
            .collect();
        times.sort_unstable();
        let last = self
            .data
            .runs
            .last()
            .filter(|r| r.generation == self.data.spec.generation || r.state == "run");
        let s = &self.data.spec;
        let mut v = json!({"name":last.map_or(&s.name,|r|&r.name),"revision":self.revision,"ready":!s.cmd.is_empty(),
 "state":last.map_or("idle",|r|r.state.as_str()),"code":last.and_then(|r|r.code),
 "ms":self.live.as_ref().map_or_else(||last.map_or(0,|r|r.ms),|(t,_)|t.elapsed().as_millis() as u64/100*100),
 "typical":times.get(times.len()/2).copied().unwrap_or_default()});
        if local {
            v["spec"] = json!(s);
            v["runs"] = json!(self.data.runs);
            v["notice"] = json!(self.notice);
        }
        v
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Task {
        let dir = std::env::temp_dir().join(crate::hex(&crate::random().unwrap()));
        std::fs::create_dir(&dir).unwrap();
        Task::load(dir.join("tasks.dat"))
    }
    fn config(t: &mut Task, cmd: &str) {
        let v = json!({"cmd":cmd,"dir":t.path.parent().unwrap(),"name":"sample"});
        assert_eq!(t.save(&v), "명령을 저장했어요.");
    }
    fn cleanup(t: Task) {
        let dir = t.path.parent().unwrap();
        for file in ["tasks.dat", "tasks.bak", "pid.txt"] {
            let _ = std::fs::remove_file(dir.join(file));
        }
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn task_storage_and_denials() {
        let mut t = fixture();
        assert_ne!(t.save(&json!({"cmd":"  "})), "명령을 저장했어요.");
        config(&mut t, "echo private");
        let mut h = deck::History::default();
        let mut v = json!({"op":"task.run","seq":1,"revision":t.revision});
        t.remote(&v, false, &mut h);
        t.remote(&v, true, &mut h);
        v["cmd"] = json!("other");
        v["seq"] = json!(2);
        t.remote(&v, true, &mut h);
        t.action("task.run", Some(0), true);
        assert!(t.data.runs.is_empty());
        assert!(!t.snapshot(false).to_string().contains("private"));
        config(&mut t, "echo new");
        assert_eq!(Task::load(t.path.clone()).data.spec.cmd, "echo new");
        std::fs::write(&t.path, b"bad").unwrap();
        assert!(
            !Task::load(t.path.clone()).snapshot(false)["ready"]
                .as_bool()
                .unwrap()
        );
        cleanup(t);
    }
    #[test]
    fn actual_shell_exit_and_stop() {
        let mut t = fixture();
        for n in [0, 1] {
            config(&mut t, &format!("echo marker & exit /b {n}"));
            let id = t.revision;
            assert_eq!(t.action("task.run", Some(id), true), "빌드를 시작했어요.");
            for _ in 0..150 {
                t.poll();
                if t.live.is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let r = t.data.runs.last().unwrap();
            assert_eq!(r.code, Some(n));
            assert!(r.tail.contains("marker"));
            assert_eq!(r.state, if n == 0 { "ok" } else { "fail" });
            assert!(!t.snapshot(false).to_string().contains("marker"));
        }
        config(
            &mut t,
            r#"powershell.exe -NoProfile -NonInteractive -Command "[IO.File]::WriteAllText('pid.txt',[string]$PID); Start-Sleep 30""#,
        );
        let id = t.revision;
        assert_eq!(t.action("task.run", Some(id), true), "빌드를 시작했어요.");
        t.action("task.run", Some(id), true);
        assert_eq!(t.data.runs.len(), 3);
        let pid_file = t.path.with_file_name("pid.txt");
        for _ in 0..250 {
            if pid_file.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let pid = std::fs::read_to_string(pid_file).unwrap().parse().unwrap();
        use windows::Win32::{Foundation::*, System::Threading::*};
        unsafe {
            let child = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).unwrap();
            assert_eq!(WaitForSingleObject(child, 0), WAIT_TIMEOUT);
            assert_eq!(t.action("task.stop", Some(t.revision), true), "중지했어요.");
            assert_eq!(WaitForSingleObject(child, 3000), WAIT_OBJECT_0);
            let _ = CloseHandle(child);
        }
        assert_eq!(Task::load(t.path.clone()).snapshot(false)["state"], "stop");
        cleanup(t);
    }
}
