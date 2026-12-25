use super::{ComponentHandle, ModelRc, Project, Settings, SharedString};
use std::{
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::*,
        UI::Shell::*,
    },
    core::{HRESULT, w},
};

type Items = Vec<(String, String)>;
struct Found {
    folder: PathBuf,
    label: String,
    items: Items,
}

fn regular(path: &Path, dir: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.file_attributes() & 0x400 == 0 && if dir { m.is_dir() } else { m.is_file() }
    })
}
fn manifest(path: &Path) -> Option<String> {
    if !regular(path, false) {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(1_048_577)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= 1_048_576).then_some(text)
}
// Names come from untrusted manifests. Never copy script bodies into shell commands.
fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
}
fn npm(dir: &Path) -> Items {
    let Some(doc) = manifest(&dir.join("package.json")).and_then(|s| {
        serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok()
    }) else {
        return vec![];
    };
    let mut tasks: Items = doc["scripts"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, v)| token(k) && v.is_string())
        .map(|(name, _)| (name.clone(), format!("npm run {name}")))
        .collect();
    tasks.sort_by_key(|(k, _)| k != "build");
    tasks
}
fn python(dir: &Path) -> Items {
    let Some(doc) =
        manifest(&dir.join("pyproject.toml")).and_then(|s| toml::from_str::<toml::Table>(&s).ok())
    else {
        return vec![];
    };
    let scripts = doc.get("project").and_then(|v| v.get("scripts"));
    let poetry = doc
        .get("tool")
        .and_then(|v| v.get("poetry"))
        .and_then(|v| v.get("scripts"));
    let mut tasks = vec![];
    for (key, v) in scripts.and_then(|v| v.as_table()).into_iter().flatten() {
        let Some((module, func)) = v.as_str().and_then(|s| s.split_once(':')) else {
            continue;
        };
        let ident = |s: &str| {
            !s.is_empty()
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && !s.as_bytes()[0].is_ascii_digit()
        };
        if token(key) && module.split('.').all(ident) && func.split('.').all(ident) {
            tasks.push((
                key.clone(),
                format!(r#"python -c "import {module}; raise SystemExit({module}.{func}())""#),
            ));
        }
    }
    for (key, _) in poetry.and_then(|v| v.as_table()).into_iter().flatten() {
        if token(key) {
            tasks.push((format!("Poetry · {key}"), format!("poetry run {key}")))
        }
    }
    tasks
}
fn detect(root: &Path) -> Vec<Found> {
    let mut out = vec![];
    let mut queue = std::collections::VecDeque::from([(root.to_owned(), 0)]);
    let mut budget = 128;
    while let Some((dir, depth)) = queue.pop_front() {
        if !regular(&dir, true) {
            continue;
        }
        let mut add = |kind: &str, items: Items| {
            if !items.is_empty() {
                let rel = dir.strip_prefix(root).unwrap_or(&dir);
                let label = if rel.as_os_str().is_empty() {
                    kind.into()
                } else {
                    format!("{kind}  ·  {}", rel.display())
                };
                out.push(Found {
                    folder: dir.clone(),
                    label,
                    items,
                });
            }
        };
        let file = |name: &str| regular(&dir.join(name), false);
        let fixed = |rows: &[(&str, &str)]| {
            rows.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        if file("Cargo.toml") {
            add(
                "Rust",
                fixed(&[
                    ("빌드", "cargo build"),
                    ("릴리스 빌드", "cargo build --release"),
                    ("실행", "cargo run"),
                    ("테스트", "cargo test"),
                ]),
            )
        }
        if file("gradlew.bat") {
            add(
                "Android / Gradle",
                fixed(&[
                    ("디버그 빌드", r".\gradlew.bat assembleDebug"),
                    ("릴리스 빌드", r".\gradlew.bat assembleRelease"),
                    ("테스트", r".\gradlew.bat test"),
                ]),
            )
        }
        add("Node.js", npm(&dir));
        add("Python", python(&dir));
        if file("CMakeLists.txt") {
            add(
                "CMake",
                fixed(&[
                    ("구성 및 빌드", "cmake -S . -B build && cmake --build build"),
                    ("빌드", "cmake --build build"),
                ]),
            )
        }
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .take(2048)
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for child in entries {
            let Some(name) = child.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with('.')
                || matches!(
                    name,
                    "node_modules" | "target" | "build" | "dist" | "venv" | "out"
                )
            {
                continue;
            }
            if depth < 2 && budget > 0 && regular(&child, true) {
                budget -= 1;
                queue.push_back((child, depth + 1));
            } else if name.ends_with(".sln") || name.ends_with(".csproj") {
                if !regular(&child, false)
                    || name.starts_with('-')
                    || name.contains(['%', '!', '"', '^', '&', '|', '<', '>'])
                {
                    continue;
                }
                let mut items = vec![("빌드".into(), format!(r#"dotnet build "{name}""#))];
                if name.ends_with(".csproj") {
                    items.push(("실행".into(), format!(r#"dotnet run --project "{name}""#)))
                }
                add(&format!(".NET · {name}"), items);
            }
        }
    }
    out
}

fn choose(owner: usize) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(
                dialog.GetOptions()?
                    | FOS_PICKFOLDERS
                    | FOS_FORCEFILESYSTEM
                    | FOS_PATHMUSTEXIST
                    | FOS_DONTADDTORECENT,
            )?;
            dialog.SetTitle(w!("프로젝트 폴더 선택"))?;
            if let Err(e) = dialog.Show((owner != 0).then_some(HWND(owner as _))) {
                if e.code() == HRESULT::from_components(1, 7, ERROR_CANCELLED.0) {
                    return Ok(None);
                }
                return Err(e);
            }
            let ptr = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = ptr.to_string();
            CoTaskMemFree(Some(ptr.0.cast()));
            Ok(Some(PathBuf::from(path?)))
        })();
        CoUninitialize();
        result
    }
}

fn model<T: 'static + Clone>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(slint::VecModel::from(v))
}
pub fn connect(ui: &Settings) {
    let weak = ui.as_weak();
    ui.on_browse(move || {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_searching() {
            return;
        }
        ui.set_searching(true);
        let weak = ui.as_weak();
        let owner =
            unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow().0 as usize };
        std::thread::spawn(move || {
            let result = choose(owner).map(|path| {
                path.map(|root| {
                    let found = detect(&root);
                    (root, found)
                })
            });
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_searching(false);
                let (root, found) = match result {
                    Ok(None) => return,
                    Ok(Some(v)) => v,
                    Err(_) => {
                        ui.set_form_message(
                            "폴더를 열 수 없어요. 경로를 직접 입력해 주세요.".into(),
                        );
                        return;
                    }
                };
                let mut labels = vec![];
                let mut projects = vec![];
                for f in found {
                    labels.push(SharedString::from(f.label));
                    let mut names = vec![];
                    let mut commands = vec![];
                    for (label, cmd) in f.items {
                        names.push(SharedString::from(label));
                        commands.push(SharedString::from(cmd));
                    }
                    names.push("직접 입력".into());
                    projects.push(Project {
                        folder: f.folder.to_string_lossy().as_ref().into(),
                        names: model(names),
                        commands: model(commands),
                    });
                }
                let empty = projects.is_empty();
                labels.push("직접 입력".into());
                projects.push(Project {
                    folder: root.to_string_lossy().as_ref().into(),
                    names: model(vec!["직접 입력".into()]),
                    commands: model(vec![]),
                });
                ui.set_project_list(model(projects));
                ui.set_project_labels(model(labels));
                ui.set_task_name(
                    root.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .chars()
                        .take(60)
                        .collect::<String>()
                        .into(),
                );
                ui.invoke_select_project(0);
                ui.set_form_message(
                    if empty {
                        "추천 작업이 없어요. 하위 폴더를 고르거나 명령을 입력해 주세요."
                    } else {
                        "추천 명령을 확인한 뒤 등록해 주세요."
                    }
                    .into(),
                );
            });
        });
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detection_is_static_and_scoped() {
        let dir = std::env::temp_dir().join(kkaepkit::hex(&kkaepkit::random().unwrap()));
        fs::create_dir(&dir).unwrap();
        for name in [
            "android",
            "pc",
            "pc/product",
            "node_modules",
            "pc/product/inner",
        ] {
            fs::create_dir(dir.join(name)).unwrap()
        }
        let files = [
            ("android/gradlew.bat", "echo unsafe > executed"),
            ("pc/product/Cargo.toml", ""),
            ("pc/product/inner/Cargo.toml", ""),
            ("node_modules/Cargo.toml", ""),
            (
                "package.json",
                r#"{"scripts":{"build":"echo unsafe","bad&calc":"x","--flag":"x","dev:test":"x"}}"#,
            ),
            (
                "pyproject.toml",
                "[project.scripts]\nhello='app.main:run'\nbad='foo:run()'\n",
            ),
            ("My App.csproj", ""),
            ("Demo.sln", ""),
            ("bad%var%.sln", ""),
            ("CMakeLists.txt", ""),
        ];
        for (file, body) in files {
            fs::write(dir.join(file), body).unwrap()
        }
        let found = detect(&dir);
        assert_eq!(found.len(), 7);
        let cmds: Vec<_> = found
            .iter()
            .flat_map(|f| f.items.iter().map(|p| p.1.as_str()))
            .collect();
        assert!(
            cmds.contains(&"npm run dev:test")
                && cmds.contains(&"cargo test")
                && cmds.contains(&r#"dotnet run --project "My App.csproj""#)
        );
        assert!(!cmds.iter().any(|s| s.contains("unsafe")
            || s.contains("bad")
            || s.contains("--flag")
            || s.contains("()()")));
        assert!(!dir.join("executed").exists());
        fs::write(dir.join("package.json"), "{").unwrap();
        assert!(npm(&dir).is_empty());
        for (file, _) in files {
            fs::remove_file(dir.join(file)).unwrap()
        }
        for name in [
            "android",
            "pc/product/inner",
            "pc/product",
            "pc",
            "node_modules",
            "",
        ] {
            fs::remove_dir(dir.join(name)).unwrap()
        }
    }
}
