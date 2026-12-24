#![windows_subsystem = "windows"]
mod preview;
use kkaepkit::platform::request;
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, SharedString};
use std::{process::Command, time::Duration};
slint::slint! {
    #[edition = "1.19"]
    import { ScrollView, Palette } from "std-widgets.slint";
    export struct Device { id:string, name:string, online:bool, view:bool, input:bool }
    export struct Choice {id:string,title:string,ready:bool}
    component Action inherits FocusScope {
        in property<string> label;
        in property<bool> primary;
        in property<bool> danger;
        callback activate();
        accessible-role: button;
        accessible-label: label;
        accessible-action-default => { if self.enabled { self.activate(); } }
        key-pressed(e) => {
            if self.enabled && (e.text == Key.Return || e.text == " ") { self.activate(); return accept; }
            return reject;
        }
        min-height: 31px;
        min-width: 106px;
        Rectangle {
            border-width: parent.has-focus ? 2px : 1px;
            border-color: parent.has-focus ? #4488dd : parent.primary ? Palette.foreground : #7a8791;
            border-radius: 7px;
            background: parent.primary ? Palette.foreground : Palette.background;
            opacity: !parent.enabled ? 0.4 : tap.pressed ? 0.65 : 1;
            Text {
                width:parent.width - 12px;overflow:elide;text: root.label; color: root.danger ? #cf4338 : root.primary ? Palette.background : Palette.foreground;
                horizontal-alignment:center; vertical-alignment:center; font-size:13px; font-weight:600;
            }
            tap := TouchArea { enabled: root.enabled; clicked => {root.focus();root.activate();} }
        }
    }
    component CheckBox inherits FocusScope {
        in property<string> text;
        in-out property<bool> checked;
        callback toggled();
        accessible-role: checkbox;
        accessible-checked: checked;
        accessible-label: text;
        function toggle() {
            if root.enabled {root.checked = !root.checked; root.toggled();}
        }
        accessible-action-default => {self.toggle();}
        key-pressed(e) => {
            if e.text==" " || e.text==Key.Return {self.toggle();return accept;}
            return reject;
        }
        width:132px;height:28px;
        Rectangle {
            x:0px;y:1px;width:44px;height:26px;border-radius:13px;
            border-color:root.has-focus ? #4488dd : root.checked ? Palette.foreground : #7a8791;
            border-width:2px;background:root.checked ? Palette.foreground : Palette.background;
            Rectangle {x:root.checked?21px:5px;y:4px;width:18px;height:18px;border-radius:9px;
                background:root.checked ? Palette.background : #7a8791;}
        }
        Text {x:52px;text:root.text;color:Palette.foreground;}
        TouchArea {enabled:root.enabled;clicked=>{root.focus();root.toggle();}}
    }
    export component Settings inherits Window {
        title:"KkaepKit";
        preferred-width:880px; preferred-height:600px; min-width:710px; min-height:520px;
        default-font-size:14.5px;
        in property<[Device]> devices;
        in property<string> address;
        in property<string> status;
        in property<bool> opened;
        in property<bool> blocked;
        in property<bool> online;
        in property<string> code;
        in property<string> peer;
        in property<string> token;
        in property<bool> confirmed;
        in-out property<bool> view;
        in-out property<bool> control;
        in-out property<string> removing;
        property<int> page:1;
        property<bool> network:page==2;
        property<bool> choosing;
        in property<[Choice]> choices;
        in property<string> target;
        in property<string> message;
        in property<string> gpu;
        in property<string> stats;
        in property<string> source-id;
        out property<bool> show-preview: page==0 && !choosing && !modal && source-id!="";
        in property<string> delay;
        in property<string> quality;
        in property<float> capture-ms;
        in property<float> encode-ms;
        in property<float> send-ms;
        in property<float> display-ms;
        in-out property<bool> overlay;
        property<bool> modal: root.code!="" || root.removing!="";
        property<bool> dark: Palette.color-scheme == ColorScheme.dark;
        property<color> ink: dark ? #eaf0f3 : #131a1f;
        property<color> muted: dark ? #b4c0c7 : #46535c;
        property<color> surface: dark ? #151c20 : #fbfcfd;
        property<color> inset: dark ? #202a2f : #eef2f4;
        property<color> ground: dark ? #0a0e10 : #e4eaed;
        background:surface;
        callback command(string,string,int);
        Rectangle {
            x:0px;y:0px;width:parent.width;height:48px;background:root.ground;
            Rectangle {x:16px;y:14px;width:8px;height:3px;background:rgb(11,95,191);}
            Rectangle {x:16px;y:14px;width:3px;height:8px;background:rgb(11,95,191);}
            Rectangle {x:28px;y:31px;width:8px;height:3px;background:#a3226b;}
            Rectangle {x:33px;y:26px;width:3px;height:8px;background:#a3226b;}
            Text {x:44px;text:"KkaepKit";font-size:14.5px;font-weight:700;color:root.ink;}
            Text {x:parent.width - 290px;width:270px;horizontal-alignment:right;
                text:root.online?"휴대폰 연결됨":root.devices.length==0?"등록된 휴대폰 없음":"휴대폰 연결 안 됨";
                color:root.online?root.muted:root.dark?#ff948a:#ae231b;font-size:13px;}
        }
        Rectangle {
            x:0px; y:48px; width:158px; height:parent.height - 77px; background:root.ground;
            Text {x:16px;y:10px;text:"만들기";font-size:12px;color:root.muted;}
            Text {x:16px;y:76px;text:"휴대폰";font-size:12px;color:root.muted;}
            for label[i] in ["화면 조각","기기와 권한","연결과 화질"]: Action {
                x:8px;y:32px + i * 33px + (i>0 ? 33px : 0px);width:142px;height:31px;
                label:label; primary: root.page==i;
                enabled: !root.modal;
                activate=>{ if root.choosing{root.command("dismiss","",0);}root.page=i;root.choosing=false; }
            }
            Text {x:20px;y:parent.height - 34px;color:root.muted;font-size:12px;text:"Built with Slint";}
        }
        VerticalLayout {
            x:182px;y:68px;width:parent.width - 206px;height:parent.height - 117px;spacing:24px;
            HorizontalLayout {
                height:36px;
                Text {text:root.page==0?"화면 조각":root.network?"연결과 화질":"기기와 권한";color:root.ink;font-size:21px;font-weight:700;}
                if root.page==0: Action {
                    width:114px;label:root.choosing?"취소":"창 고르기";primary:!root.choosing;enabled:!root.modal;
                    activate=>{root.choosing=!root.choosing;root.command(root.choosing?"windows":"dismiss","",0);}
                }
                if root.page==1: Action {
                    width:114px;label:root.opened?"취소":"＋ 휴대폰 추가";primary:!root.opened && root.devices.length==0;
                    enabled: !root.blocked && !root.modal && root.address!="";
                    activate=>{root.command(root.opened?"cancel":"open","",0);}
                }
            }
            if root.page==0 && !root.choosing: VerticalLayout {
                alignment:start;spacing:16px;
                if root.target!="": Rectangle {height:220px;background:#0a0e10;border-radius:7px;
                    Text{text:root.show-preview?"":root.message;color:#eaf0f3;horizontal-alignment:center;vertical-alignment:center;}}
                Rectangle {height:126px;border-radius:9px;background:root.inset;
                    Text{x:18px;y:20px;width:parent.width - 36px;overflow:elide;text:root.target==""?"A · 창을 골라 주세요.":"A · "+root.target;color:root.ink;font-size:18px;font-weight:600;}
                    Text{x:18px;y:62px;color:root.muted;text:root.message;}
                    if root.target!="": Action {x:parent.width - 128px;y:76px;width:110px;height:34px;label:"조각 지우기";enabled:!root.modal;activate=>{root.command("pick","",0);}}
                }
            }
            if root.page==0 && root.choosing: ScrollView {
                VerticalLayout {spacing:9px;
                    if root.choices.length==0:Text{text:"고를 수 있는 창이 없어요.";color:root.muted;}
                    for item in root.choices:Action {height:42px;label:item.title;enabled:item.ready && !root.modal;
                        activate=>{root.command("pick",item.id,0);root.choosing=false;}}
            }}
            if root.opened && root.page==1: Rectangle {
                height:104px; border-radius:9px;background:root.inset;
                Text {x:16px;y:16px;color:root.muted;font-size:13px;text:root.network?"Wi-Fi · TLS 1.3":"같은 Wi-Fi의 휴대폰에서 아래 PC 주소를 입력하세요.";}
                Text {x:16px;y:44px;color:root.ink;font-size:28px;font-weight:600;text:root.address;}
                Action {x:parent.width - 128px;y:39px;width:110px;height:38px;label:"주소 복사";enabled:!root.modal && root.address!="";activate=>{root.command("copy",root.address,0);}}
            }
            if root.network: ScrollView {
                VerticalLayout {
                    spacing:12px; alignment:start;
                    Text { text:"화면이 휴대폰에 보이기까지";font-size:14px;font-weight:700;color:root.ink; }
                    if root.delay!="": Text {text:root.delay;font-size:28px;font-weight:700;color:root.ink;}
                    if root.delay!="": HorizontalLayout {
                        spacing:2px;height:34px;
                        Rectangle {background:#586670;horizontal-stretch:root.capture-ms;}
                        Rectangle {background:#d2dade;horizontal-stretch:root.encode-ms;}
                        Rectangle {background:root.ink;horizontal-stretch:root.send-ms;}
                        Rectangle {background:#7a8791;horizontal-stretch:root.display-ms;}
                    }
                    Text {text:root.stats;color:root.muted;wrap:word-wrap;horizontal-alignment:left;font-size:13px;}
                    Rectangle {height:1px;background:#cbd3d8;}
                    HorizontalLayout {
                        Text {text:"지금 화질";font-weight:600;color:root.ink;}
                        Text {text:root.quality;color:root.ink;horizontal-alignment:right;}
                    }
                    Rectangle {height:1px;background:#cbd3d8;}
                    HorizontalLayout {
                        VerticalLayout {
                            Text {text:"휴대폰 화면 위에 표시";font-weight:600;color:root.ink;}
                            Text {text:"걸린 시간, 초당 화면 수, 전송량을 함께 보여 줘요";font-size:13px;color:root.muted;}
                        }
                        CheckBox {width:44px;text:"";accessible-label:"휴대폰 화면 위에 표시";
                            checked<=>root.overlay;enabled:!root.modal;
                            toggled=>{root.command("overlay",self.checked?"on":"off",0);}}
                    }
                    Text {text:"연결";font-weight:700;color:root.ink;}
                    HorizontalLayout {
                        Text {text:"Wi-Fi · TLS 1.3   "+root.address;color:root.ink;}
                        Action {label:"주소 복사";width:110px;enabled:!root.modal && root.address!="";activate=>{root.command("copy",root.address,0);}}
                    }
                    Text {text:"화면 처리";font-weight:700;color:root.ink;}
                    Text {text:root.gpu;color:root.muted;wrap:word-wrap;}
                }
            }
            if root.devices.length==0 && root.page==1: VerticalLayout {
                alignment:start;spacing:12px;padding-top:20px;
                Text {text:"등록된 휴대폰이 없어요.";horizontal-alignment:left;font-weight:600;color:root.ink;}
                Text {text:"휴대폰 추가를 눌러 시작하세요.";horizontal-alignment:left;color:root.muted;font-size:13px;}
            }
            if root.page==1 && root.devices.length>0: ScrollView {
                VerticalLayout {
                    spacing:14px;
                    for d in root.devices: Rectangle {
                        height:138px;border-radius:9px;background:root.inset;
                        Text {x:18px;y:20px;text:d.name;width:parent.width - 168px;overflow:elide;color:root.ink;font-weight:600;font-size:18px;}
                        Text {x:18px;y:52px;text:d.online?"연결됨":"연결 끊김";color:root.muted;}
                        CheckBox {x:18px;y:90px;text:"화면 보기";enabled:!root.modal;checked:d.view;
                            toggled=>{root.command("set",d.id,(self.checked?1:0)+(d.input?2:0));}}
                        CheckBox {x:168px;y:90px;text:"조작";enabled:!root.modal;checked:d.input;
                            toggled=>{root.command("set",d.id,(d.view?1:0)+(self.checked?2:0));}}
                        Action {x:parent.width - 126px;y:16px;width:110px;height:36px;label:"등록 해제";danger:true;enabled:!root.modal;
                            activate=>{root.removing=d.id;}}
                    }
                }
            }

        }
        Rectangle {
            y:parent.height - 29px; height:29px;background:root.ground;
            Text {x:16px;color:root.muted;font-size:12px;text:root.blocked?"등록 시도가 너무 많아요. 1분 후 다시 시도하세요.":root.status;}
        }
        if root.modal: Rectangle {
            background:#070b0d88;
            TouchArea {}
            Rectangle {
                width:446px; height:root.code!=""?370px:174px;
                x:(parent.width - self.width)/2;y:(parent.height - self.height)/2;
                border-radius:12px;background:root.surface;
                Text {x:24px;y:22px;text:root.code!=""?"새 휴대폰을 연결할까요?":"등록을 해제할까요?";color:root.ink;font-weight:700;font-size:21px;}
                if root.code!="": Rectangle {
                    x:24px;y:61px;width:parent.width - 48px;height:228px;
                    Text {text:root.code;y:0px;color:root.ink;font-size:38px;letter-spacing:2.28px;font-weight:700;}
                    Text {y:55px;width:parent.width;text:root.peer+"에 보이는 숫자와 같을 때만 허용하세요.";overflow:elide;color:root.muted;font-size:13px;}
                    CheckBox {x:0px;y:96px;text:"화면 보기";checked<=>root.view;}
                    Text {x:0px;y:126px;text:"고른 화면만 보여요";color:root.muted;font-size:13px;}
                    CheckBox {x:0px;y:160px;text:"조작";checked<=>root.control;}
                    Text {x:0px;y:190px;text:"버튼, 커서를 보낼 수 있어요";color:root.muted;font-size:13px;}
                }
                Action {x:186px;y:parent.height - 60px;width:108px;height:38px;label:root.code!=""?"거절":"취소";
                    activate=>{if root.code!=""{root.command("deny",root.token,0);}root.removing="";}}
                Action {x:304px;y:parent.height - 60px;width:118px;height:38px;primary:true;
                    enabled:root.code=="" || (root.confirmed && (root.view||root.control));
                    label:root.code!=""?"연결 허용":"등록 해제";
                    activate=>{if root.code!=""{root.command("allow",root.token,(root.view?1:0)+(root.control?2:0));}else{root.command("revoke",root.removing,0);root.removing="";}}}
            }
        }
    }
}
fn text(v: &Value) -> SharedString {
    v.as_str().unwrap_or_default().into()
}
fn refresh(ui: &Settings, v: &Value) {
    let video = &v["video"];
    ui.set_online(
        v["devices"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|d| d["online"] == true)),
    );
    ui.set_target(text(&video["title"]));
    ui.set_source_id(text(&video["source"]));
    ui.set_message(
        match video["status"].as_str() {
            Some("ready") => "고른 창만 휴대폰에 보여요.",
            Some("min") => "창이 최소화됐어요",
            Some("closed") => "창이 닫혔어요",
            Some("locked" | "hidden") => "화면을 가렸어요.",
            Some("unsupported") => "화면 압축을 시작하지 못했어요.",
            _ => "창 고르기를 눌러 시작하세요.",
        }
        .into(),
    );
    ui.set_overlay(video["overlay"] == true);
    let choices: Vec<Choice> = video["choices"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| Choice {
            id: text(&c["id"]),
            title: text(&c["title"]),
            ready: c["ready"] == true,
        })
        .collect();
    ui.set_choices(ModelRc::new(slint::VecModel::from(choices)));
    ui.set_gpu(if video["status"] == "unsupported" {
        "하드웨어 H.264 미지원 또는 시작 실패".into()
    } else if video["gpu"].as_str().unwrap_or_default().is_empty() {
        "영상 시작 시 그래픽 카드 지원 여부를 확인해요.".into()
    } else {
        format!("{} · H.264 지원", text(&video["gpu"])).into()
    });
    if let Some(r) = video["report"].as_array().filter(|r| r.len() == 10) {
        let ms = |i: usize| r[i].as_u64().unwrap_or_default() as f32 / 1000.;
        ui.set_capture_ms((ms(0) + ms(1)).max(0.1));
        ui.set_encode_ms(ms(2).max(0.1));
        ui.set_send_ms(ms(3).max(0.1));
        ui.set_display_ms((ms(4) + ms(5)).max(0.1));
        ui.set_delay(format!("{:.3}초", ms(6) / 1000.).into());
        ui.set_stats(format!("화면 가져오기 {:.1}ms · 압축 {:.1}ms · 전송 {:.1}ms · 휴대폰 표시 {:.1}ms\n캡처 {:.1} · 합성 {:.1} · 디코딩 {:.1} · 표시 {:.1} ms · p95 {:.1} ms",ms(0)+ms(1),ms(2),ms(3),ms(4)+ms(5),ms(0),ms(1),ms(4),ms(5),ms(7)).into());
        ui.set_quality(
            format!(
                "{}초당 {}장   {:.2} Mbps",
                video["height"]
                    .as_u64()
                    .map(|h| format!("{h}p · "))
                    .unwrap_or_default(),
                r[8],
                ms(9)
            )
            .into(),
        );
    } else {
        ui.set_delay("".into());
        ui.set_stats(
            if ui.get_online() {
                "지금은 화면을 보내지 않고 있어요."
            } else {
                "휴대폰이 연결되면 보여 줘요."
            }
            .into(),
        );
        ui.set_quality("—".into());
    }
    let p = &v["pending"];
    if ui.get_token() != text(&p["id"]) {
        ui.set_view(false);
        ui.set_control(false);
        ui.set_removing("".into());
    }
    ui.set_token(text(&p["id"]));
    ui.set_code(text(&p["code"]));
    ui.set_peer(text(&p["name"]));
    ui.set_confirmed(p["confirmed"] == true);
    ui.set_address(text(&v["address"]));
    ui.set_opened(v["open"] == true);
    ui.set_blocked(v["blocked"] == true);
    let rows: Vec<Device> = v["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let mask = d["mask"].as_u64().unwrap_or(0);
            Device {
                id: text(&d["id"]),
                name: text(&d["name"]),
                online: d["online"] == true,
                view: mask & 1 != 0,
                input: mask & 2 != 0,
            }
        })
        .collect();
    let online = ui.get_online();

    ui.set_devices(ModelRc::new(slint::VecModel::from(rows)));
    let error = text(&v["error"]);
    ui.set_status(if !error.is_empty() {
        error
    } else if online {
        "연결됨 · TLS 1.3".into()
    } else if ui.get_opened() {
        "등록 대기 중 · 10분 후 자동 종료".into()
    } else {
        "연결 대기 중".into()
    });
}
fn main() -> Result<(), slint::PlatformError> {
    let ui = Settings::new()?;
    ui.set_status("엔진에 연결하는 중".into());
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    ui.on_command(move |op, id, mask| {
        if op == "copy" {
            if let Ok(ip) = id.parse::<std::net::Ipv4Addr>() {
                use std::os::windows::process::CommandExt;
                let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                    .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
                let _ = Command::new(shell)
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!("Set-Clipboard -Value '{ip}'"),
                    ])
                    .creation_flags(0x08000000)
                    .spawn();
            }
        } else {
            let _ = tx.send(json!({"op":op.as_str(),"id":id.as_str(),"mask":mask,"v":1}));
        }
    });
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let poll = json!({"op":"status","v":1});
        if request(&poll).is_err() {
            let mut path = std::env::current_exe().unwrap();
            path.set_file_name("kkaepkit-engine.exe");
            let _ = Command::new(path).spawn();
        }
        let mut last = Value::Null;
        loop {
            let cmd = match rx.recv_timeout(Duration::from_millis(240)) {
                Ok(c) => c,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => poll.clone(),
                Err(_) => break,
            };
            let v=request(&cmd).unwrap_or_else(|_|json!({"error":"엔진에 연결할 수 없어요. 개인 네트워크와 엔진 실행 상태를 확인하세요."}));
            if v != last || cmd != poll {
                last = v.clone();
                if weak
                    .upgrade_in_event_loop(move |ui| refresh(&ui, &v))
                    .is_err()
                {
                    break;
                }
            }
        }
    });
    let _preview = preview::start(&ui);
    ui.run()
}
