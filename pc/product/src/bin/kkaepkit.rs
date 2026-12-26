#![windows_subsystem = "windows"]
mod preview;
mod project;
use kkaepkit::{layout::Area, platform::request};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, SharedString};
use std::{process::Command, time::Duration};
slint::slint! {
    #[edition = "1.19"]
    import { ScrollView, ComboBox, Palette, LineEdit, Slider } from "std-widgets.slint";
    export struct ButtonSpec {col:int,row:int,name:string,shortcut:string,receiver:string,target:string,icon:int,tone:int,pressed:int,disabled:int,w:int,h:int}
    export struct Project {folder:string,names:[string],commands:[string]}
    export struct RunRow {id:string, tone:int, fraction:float, symbol:int, info:string, tail:string}
    export struct Preset { id:string, name:string, detail:string }
    export struct Device { id:string, name:string, online:bool, view:bool, input:bool }
    export struct Part {id:string,title:string,source:string,shown:bool,sw:int,sh:int,cx:int,cy:int,cw:int,ch:int}
    export struct Choice {id:string,title:string,ready:bool}
    component Action inherits FocusScope {
        in property<string> label;
        in property<bool> primary;
        in property<bool> danger;
        in property<int> nav-icon: -1;
        property<bool> nav: nav-icon>=0;
        property<color> nav-text: primary ? (Palette.color-scheme == ColorScheme.dark ? #151c20 : #fbfcfd)
            : (Palette.color-scheme == ColorScheme.dark ? #b4c0c7 : #46535c);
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
            border-width: parent.has-focus ? 2px : root.nav ? 0px : 1px;
            border-color: parent.has-focus ? #4488dd : parent.primary ? Palette.foreground : #7a8791;
            border-radius: root.nav ? 6px : 7px;
            background: root.nav ? (root.primary ? (Palette.color-scheme == ColorScheme.dark ? #eaf0f3 : #131a1f) : transparent)
                : parent.primary ? Palette.foreground : Palette.background;
            opacity: !parent.enabled ? 0.4 : tap.pressed ? 0.65 : 1;
            if root.nav-icon==0: Path {
                x:8px;y:7px;width:17px;height:17px;viewbox-width:24;viewbox-height:24;
                stroke:root.nav-text;stroke-width:1.4px;commands:"M4 5h11v9H4zM9 18h11V9";
            }
            if root.nav-icon==1: Path {
                x:8px;y:7px;width:17px;height:17px;viewbox-width:24;viewbox-height:24;
                stroke:root.nav-text;stroke-width:1.4px;commands:"M7 3h10v18H7zM11 18h2";
            }
            if root.nav-icon==2: Path {
                x:8px;y:7px;width:17px;height:17px;viewbox-width:24;viewbox-height:24;
                stroke:root.nav-text;stroke-width:1.4px;commands:"M3 9.5a13 13 0 0 1 18 0M6.3 13a8.2 8.2 0 0 1 11.4 0M9.6 16.4a3.6 3.6 0 0 1 4.8 0M12 19.6v.1";
            }
            if root.nav-icon==3: Path {
                x:8px;y:7px;width:17px;height:17px;viewbox-width:24;viewbox-height:24;
                stroke:root.nav-text;stroke-width:1.4px;commands:"M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z";
            }
            if root.nav-icon==4: Path {
                x:8px;y:7px;width:17px;height:17px;viewbox-width:24;viewbox-height:24;
                stroke:root.nav-text;stroke-width:1.4px;commands:"M7 4.5v15l12-7.5z";
            }
            Text {
                x:root.nav ? 34px : 6px;width:parent.width - self.x - 6px;overflow:elide;text: root.label;
                color: root.nav ? root.nav-text : root.danger ? #cf4338 : root.primary ? Palette.background : Palette.foreground;
                horizontal-alignment:root.nav ? left : center; vertical-alignment:center; font-size:13px; font-weight:600;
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
        in property<string> connected-name;
        in property<string> code;
        in property<string> peer;
        in property<string> token;
        in property<bool> confirmed;
        in-out property<bool> view;
        in-out property<bool> control;
        in-out property<string> removing;
        in property<[ButtonSpec]> buttons;
        in-out property<ButtonSpec> draft;
        in-out property<int> index:-1;
        in property<int> revision;
        in property<int> grid-rows;
        in property<string> notice;
        in-out property<bool> recording;
        in-out property<bool> pick-target;
        property<[string]> colors:["회색","파랑","초록","노랑","빨강","분홍"];
        property<[color]> tones:root.dark?[#b4c0c7,#74b7ff,#62d491,#f3c04f,#ff948a,#ff92cb]:[#46535c,rgb(11,95,191),#13693f,#7f5200,#ae231b,#a3226b];
        property<[image]> icons:[@image-url("src/bin/icons/0.svg"),@image-url("src/bin/icons/1.svg"),@image-url("src/bin/icons/2.svg"),@image-url("src/bin/icons/3.svg"),@image-url("src/bin/icons/4.svg"),@image-url("src/bin/icons/5.svg"),@image-url("src/bin/icons/6.svg"),@image-url("src/bin/icons/7.svg"),@image-url("src/bin/icons/8.svg"),@image-url("src/bin/icons/9.svg"),@image-url("src/bin/icons/10.svg"),@image-url("src/bin/icons/11.svg"),@image-url("src/bin/icons/12.svg"),@image-url("src/bin/icons/13.svg"),@image-url("src/bin/icons/14.svg"),@image-url("src/bin/icons/15.svg"),@image-url("src/bin/icons/16.svg"),@image-url("src/bin/icons/17.svg"),@image-url("src/bin/icons/18.svg"),@image-url("src/bin/icons/19.svg"),@image-url("src/bin/icons/20.svg")];
        callback choose(int);
        callback capture(string,bool,bool,bool,bool);
        callback commit-button(bool);
        function close-picker(){root.pick-target=false;root.command("dismiss","",0);}
        property<int> page:1;
        in property<[RunRow]> runs;
        in-out property<string> run-id;
        in-out property<string> task-version;
        in-out property<string> task-name;
        in-out property<string> task-dir;
        in-out property<string> task-cmd;
        in property<int> task-icon;
        property<[image]> task-icons:[root.icons[2],root.icons[3],@image-url("src/bin/icons/task-check.svg"),@image-url("src/bin/icons/task-x.svg"),@image-url("src/bin/icons/task-load.svg"),@image-url("src/bin/icons/task-warn.svg")];
        in property<string> task-title;
        in property<string> task-description;
        in property<string> task-notice;
        in property<bool> task-ready;
        in property<bool> task-idle;
        in property<bool> task-running;
        in property<int> task-tone;
        in property<float> task-progress;
        in property<float> typical-line;
        in property<string> typical-label;
        in-out property<bool> searching;
        in-out property<bool> saving;
        in-out property<string> form-message;
        in-out property<[string]> project-labels;
        in-out property<[Project]> project-list;
        property<int> project-index;
        property<int> job-index;
        property<Project> active-project: project-index>=0 && project-index<project-list.length?project-list[project-index]:{folder:"",names:[],commands:[]};
        property<bool> form-enabled: !root.modal && !root.searching && !root.saving;
        in property<string> saved-name;
        in property<string> saved-dir;
        in property<string> saved-cmd;
        callback browse();
        public function select-project(i:int){
            root.project-index=i;
            root.job-index=0;
            root.task-dir=root.active-project.folder;
            root.task-cmd=root.active-project.commands.length>0?root.active-project.commands[0]:"";
        }
        function setup-project(){
            root.project-list=[];root.project-labels=[];root.project-index=0;root.job-index=0;
            root.task-name=root.saved-name;root.task-dir=root.saved-dir;root.task-cmd=root.saved-cmd;
            root.form-message="폴더를 선택하면 실행할 작업을 추천해 드려요.";
            root.page=6;
            if !root.task-ready {root.browse();}
        }
        public function saved-project(ok:bool,msg:string){
            root.saving=false;
            root.form-message=msg;
            if ok && root.page==6 {root.page=5;}
        }
        callback save-task(string,string,string);
        property<int> origin-page;
        in property<[Preset]> presets;
        in property<string> layout-notice;
        in property<bool> can-undo;
        in-out property<float> ratio:42;
        in-out property<bool> adjusting;
        property<string> preset-name;
        function open-presets(){
            root.origin-page=root.page;
            root.page=4;
            root.recording=false;
            root.choosing=false;
            root.pick-target=false;
        }
        property<bool> network:page==2;
        property<bool> choosing;
        in property<[Choice]> choices;
        in property<[Part]> parts;
        in property<Part> current;
        in-out property<Part> crop;
        out property<float> factor:min((root.width - 406px) / 1px / max(1,current.sw),220 / max(1,current.sh));
        callback edit(int,int,int,bool);
        in property<string> message;
        in property<string> gpu;
        in property<string> stats;

        out property<bool> show-preview: page==0 && !choosing && !modal;
        in property<string> delay;
        in property<string> quality;
        in property<float> capture-ms;
        in property<float> encode-ms;
        in property<float> send-ms;
        in property<float> display-ms;
        in-out property<bool> overlay;
        in-out property<bool> reconnect;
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
            if root.page==0 || root.page==3: Action {
                x:168px;y:7px;width:132px;height:34px;label:"저장한 구성";enabled:!root.modal;
                activate=>{root.open-presets();}
            }
            Text {x:parent.width - 290px;width:270px;horizontal-alignment:right;
                overflow:elide;text:root.online?root.connected-name+" 연결됨":root.devices.length==0?"등록된 휴대폰 없음":"휴대폰 연결 안 됨";
                color:root.online?(root.dark?#62d491:#13693f):root.dark?#ff948a:#ae231b;font-size:13px;}
        }
        Rectangle {
            x:0px; y:48px; width:158px; height:parent.height - 77px; background:root.ground;
            Text {x:16px;y:10px;text:"만들기";font-size:12px;color:root.muted;}
            Text {x:16px;y:102px;text:"작업 공간";font-size:12px;color:root.muted;}
            Text {x:16px;y:163px;text:"휴대폰";font-size:12px;color:root.muted;}
            for label[i] in ["화면 조각","기기와 권한","연결과 화질"]: Action {
                x:8px;y:32px + i * 33px + (i>0 ? 120px : 0px);width:142px;height:31px;
                label:label;nav-icon:i;primary:root.page==i || (root.page==4 && root.origin-page==i);
                enabled: !root.modal;
                activate=>{ if root.choosing{root.command("dismiss","",0);}root.page=i;root.choosing=false;root.index=-1;root.recording=false;root.close-picker(); }
            }
            Action {x:8px;y:124px;width:142px;height:31px;nav-icon:4;label:"작업 기록";enabled:!root.modal;primary:root.page==5 || root.page==6;
                activate=>{root.page=5;root.recording=false;root.choosing=false;root.close-picker();}}
            Action {x:8px;y:65px;width:142px;height:31px;nav-icon:3;label:"배치 편집";enabled:!root.modal;primary:root.page==3 || (root.page==4 && root.origin-page==3);
                activate=>{root.page=3;root.choosing=false;root.close-picker();}}
            Text {x:20px;y:parent.height - 34px;color:root.muted;font-size:12px;text:"Built with Slint";}
        }
        if root.page==0: Rectangle {
            x:158px;y:48px;width:parent.width - 158px;height:parent.height - 77px;
            Rectangle {
                x:0px;y:0px;width:200px;background:root.inset;
                Rectangle {x:14px;y:16px;width:172px;height:190px;background:#0a0e10;border-radius:7px;
                    if root.parts.length==0: Text {text:"미리보기";color:#b4c0c7;horizontal-alignment:center;}
                }
                for part[i] in root.parts: Rectangle {
                    x:12px;y:218px + 39px * i;width:176px;height:34px;
                    Action {x:0px;width:91px;min-width:0px;height:34px;label:part.id+"  "+(part.title==""?"빈 조각":part.title);
                        primary:part.id==root.current.id;enabled:!root.modal;
                        activate=>{root.command("select",part.id,0);root.choosing=false;}}
                    Action {x:96px;width:46px;min-width:0px;height:34px;label:part.shown?"숨김":"표시";enabled:!root.modal;
                        activate=>{root.command("toggle",part.id,0);}}
                    Action {x:146px;width:30px;min-width:0px;height:34px;label:"↑";accessible-label:part.id+" 위로";enabled:!root.modal && i>0;
                        activate=>{root.command("up",part.id,0);}}
                }
                Action {x:14px;y:220px + 39px * root.parts.length;width:172px;height:34px;
                    label:root.parts.length==0?"＋ 첫 조각 추가":"＋ 조각 추가";
                    enabled:!root.modal && root.parts.length<4;activate=>{root.command("add","",0);root.choosing=false;}}
                if root.parts.length==4:Text{x:14px;y:416px;font-size:12px;color:root.muted;text:"최대 4개까지 둘 수 있어요.";}
            }
            Rectangle {
                x:224px;y:16px;width:parent.width - 248px;height:parent.height - 28px;
                Text {x:0px;y:6px;width:parent.width - 183px;overflow:elide;font-size:17px;font-weight:700;color:root.ink;
                    text:root.current.id==""?"화면 조각":root.current.id+" · "+(root.current.title==""?"빈 조각":root.current.title);}
                Action {x:parent.width - 178px;y:0px;width:80px;min-width:0px;height:32px;label:"창 전체";enabled:root.current.source!="" && !root.modal;
                    activate=>{root.command("full",root.current.id,0);}}
                Action {x:parent.width - 92px;y:0px;width:92px;min-width:0px;height:32px;label:"조각 지우기";enabled:root.current.id!="" && !root.modal;
                    activate=>{root.command("remove",root.current.id,0);root.choosing=false;}}
                Text {x:0px;y:37px;color:root.muted;font-size:12px;text:root.message;}
                if !root.choosing:Rectangle {
                    x:0px;y:60px;width:parent.width;height:220px;background:#10171b;clip:true;border-radius:7px;
                    if root.current.source=="":Text{text:root.message;color:#eaf0f3;horizontal-alignment:center;wrap:word-wrap;}
                    if root.current.source!="":Rectangle{
                        x:(parent.width - self.width)/2;y:(parent.height - self.height)/2;
                        width:root.current.sw * root.factor * 1px;height:root.current.sh * root.factor * 1px;
                        Rectangle {x:root.crop.cx * root.factor * 1px;y:root.crop.cy * root.factor * 1px;
                            width:root.crop.cw * root.factor * 1px;height:root.crop.ch * root.factor * 1px;
                            border-width:3px;border-color:area-focus.has-focus?#ffffff:#74b7ff;
                            for i in 4: Rectangle {width:12px;height:12px;background:#74b7ff;
                                x:Math.mod(i,2)==0?0px:parent.width - self.width;y:i<2?0px:parent.height - self.height;}
                        }
                        area-focus:=FocusScope {
                            enabled:!root.modal;accessible-role:groupbox;
                            accessible-label:"휴대폰에 보낼 영역. 방향키로 이동, Shift와 방향키로 크기 조절";
                            key-pressed(e)=>{
                                if e.text==Key.LeftArrow {root.edit(3,-12,0,e.modifiers.shift);return accept;}
                                if e.text==Key.RightArrow {root.edit(3,12,0,e.modifiers.shift);return accept;}
                                if e.text==Key.UpArrow {root.edit(3,0,-12,e.modifiers.shift);return accept;}
                                if e.text==Key.DownArrow {root.edit(3,0,12,e.modifiers.shift);return accept;}
                                return reject;
                            }
                        }
                        TouchArea {
                            enabled:!root.modal;mouse-cursor:crosshair;
                            pointer-event(e)=>{
                                if e.kind==PointerEventKind.down && e.button==PointerEventButton.left{
                                    area-focus.focus();root.edit(0,round(self.mouse-x / 1px / root.factor),round(self.mouse-y / 1px / root.factor),false);}
                                if e.kind==PointerEventKind.up && e.button==PointerEventButton.left{root.edit(2,0,0,false);}
                            }
                            moved=>{if self.pressed {root.edit(1,round(self.mouse-x / 1px / root.factor),round(self.mouse-y / 1px / root.factor),false);}}
                        }
                    }
                }
                if root.choosing:ScrollView {
                    x:0px;y:60px;width:parent.width;height:parent.height - 118px;
                    VerticalLayout {spacing:7px;
                        if root.choices.length==0:Text{text:"고를 수 있는 창이 없어요.";color:root.muted;}
                        for item in root.choices: Action {height:40px;label:item.title;enabled:item.ready && !root.modal;
                            activate=>{root.command("pick",item.id,0);root.choosing=false;}}
                    }
                }
                if !root.choosing && root.current.source!="": Text{x:0px;y:296px;color:root.muted;font-size:13px;
                    text:"위치 "+root.crop.cx+", "+root.crop.cy+"    크기 "+root.crop.cw+" × "+root.crop.ch;}
                if !root.choosing: Rectangle{
                    x:124px;y:parent.height - 42px;width:parent.width - 124px;height:38px;
                    Text{x:0px;width:97px;text:"화면 크기 "+round(root.ratio)+"%";font-size:12px;color:root.ink;}
                    Slider{x:99px;width:parent.width - 99px;minimum:25;maximum:75;step:2;value<=>root.ratio;
                        enabled:!root.modal;accessible-label:"화면 크기";
                        changed(v)=>{root.adjusting=true;}
                        released(v)=>{root.adjusting=false;root.command("ratio","",round(v));}}
                }
                Action {x:0px;y:parent.height - 42px;width:114px;height:38px;primary:!root.choosing;enabled:!root.modal;
                    label:root.choosing?"취소":"창 고르기";
                    activate=>{root.choosing=!root.choosing;root.command(root.choosing?"windows":"dismiss","",0);}}
            }
        }

        if root.page==6: Rectangle {
            x:158px;y:48px;width:parent.width - 158px;height:parent.height - 77px;background:root.surface;
            Text{x:20px;y:13px;text:root.task-ready?"프로젝트 변경":"프로젝트 추가";color:root.ink;font-size:21px;font-weight:700;}
            Text{x:20px;y:57px;text:"프로젝트 폴더";color:root.muted;}
            LineEdit{x:20px;y:79px;width:parent.width - 159px;height:37px;text<=>root.task-dir;accessible-label:"프로젝트 폴더";enabled:root.form-enabled;
                edited(v)=>{root.project-labels=[];root.project-list=[];root.task-cmd="";root.form-message="직접 입력하거나 찾아보기로 프로젝트를 선택해 주세요.";}}
            Action{x:parent.width - 128px;y:79px;width:108px;height:37px;label:root.searching?"찾는 중…":"찾아보기";enabled:root.form-enabled;primary:root.task-dir=="";activate=>{root.browse();}}
            Text{x:20px;y:131px;text:"프로젝트 이름";color:root.muted;}
            LineEdit{x:20px;y:153px;width:parent.width * 0.4 - 28px;height:37px;text<=>root.task-name;enabled:root.form-enabled;accessible-label:"프로젝트 이름";}
            Text{x:parent.width * 0.4 + 8px;y:131px;text:"감지된 프로젝트";color:root.muted;}
            ComboBox{x:parent.width * 0.4 + 8px;y:153px;width:parent.width * 0.6 - 28px;height:37px;accessible-label:"감지된 프로젝트";
                model:root.project-labels.length>0?root.project-labels:["직접 입력"];current-index<=>root.project-index;
                enabled:root.form-enabled && root.project-labels.length>1;selected(v)=>{root.select-project(self.current-index);}}
            Text{x:20px;y:206px;text:"실행할 작업";color:root.muted;}
            Text{x:parent.width * 0.4 + 8px;y:206px;text:"명령";color:root.muted;}
            ComboBox{x:20px;y:228px;width:parent.width * 0.4 - 28px;height:37px;accessible-label:"실행할 작업";
                model:root.project-list.length>0?root.active-project.names:["직접 입력"];current-index<=>root.job-index;
                enabled:root.form-enabled && root.active-project.commands.length>0;
                selected(v)=>{root.task-cmd=self.current-index<root.active-project.commands.length?root.active-project.commands[self.current-index]:"";}}
            LineEdit{x:parent.width * 0.4 + 8px;y:228px;width:parent.width * 0.6 - 28px;height:37px;text<=>root.task-cmd;enabled:root.form-enabled;accessible-label:"명령";
                edited(v)=>{root.job-index=root.active-project.commands.length;}}
            Rectangle{x:20px;y:283px;width:parent.width - 40px;height:71px;background:root.inset;border-radius:8px;
                Text{x:12px;y:10px;width:parent.width - 24px;text:"조작이 허용된 휴대폰에서 실행할 수 있어요. 신뢰하는 프로젝트만 등록하세요.";color:root.ink;font-size:13px;wrap:word-wrap;}
                Text{x:12px;y:42px;width:parent.width - 24px;text:root.form-message;color:root.muted;font-size:13px;overflow:elide;}
            }
            Action{x:parent.width - 244px;y:374px;width:106px;height:38px;label:"취소";enabled:root.form-enabled;activate=>{root.page=5;}}
            Action{x:parent.width - 128px;y:374px;width:108px;height:38px;label:root.task-ready?"변경 저장":"등록";primary:true;
                enabled:root.form-enabled && root.task-dir!="" && root.task-cmd!="";
                activate=>{root.saving=true;root.save-task(root.task-name,root.task-dir,root.task-cmd);}}
        }
        if root.page==5: Rectangle {
            x:158px;y:48px;width:parent.width - 158px;height:parent.height - 77px;
            Text{x:20px;y:12px;text:"작업 기록";color:root.ink;font-size:21px;font-weight:700;}
            Action{x:parent.width - 172px;y:8px;width:152px;height:36px;primary:true;label:root.task-ready?"프로젝트 변경":"＋ 프로젝트 추가";enabled:root.form-enabled;activate=>{root.setup-project();}}
            ScrollView{x:18px;y:50px;width:parent.width - 30px;height:parent.height - 54px;content-height:510px;
                Rectangle{
                    x:0px;y:0px;width:parent.width - 14px;height:510px;
                    Rectangle{x:0px;y:0px;width:parent.width;height:70px;background:root.inset;border-radius:10px;
                        Image{x:12px;y:22px;width:25px;height:25px;source:root.task-icons[root.task-icon];colorize:root.task-tone==0?root.ink:root.tones[root.task-tone];}
                        Text{x:48px;y:10px;width:parent.width - 180px;text:root.task-title;color:root.task-tone==0?root.ink:root.tones[root.task-tone];font-size:17px;font-weight:700;overflow:elide;}
                        Text{x:48px;y:39px;width:parent.width - 180px;text:root.task-description;color:root.muted;overflow:elide;}
                        Action{x:parent.width - 120px;y:15px;width:106px;height:40px;label:root.task-running?"■ 중지":root.task-idle?"▷ 실행":"▷ 다시";
                            primary:!root.task-running;enabled:root.task-ready && !root.modal;
                            activate=>{root.command(root.task-running?"task.stop":"task.run",root.task-version,0);}}
                        Rectangle{x:0px;y:65px;height:5px;width:parent.width * root.task-progress;background:root.tones[3];}
                    }
                    Text{x:2px;y:86px;text:"최근 실행 시간";font-weight:700;color:root.ink;}
                    if root.runs.length==0: Text{x:4px;y:146px;text:"아직 실행한 기록이 없어요." + (root.task-ready?" 위의 실행 버튼을 눌러 보세요.":" 프로젝트 추가에서 폴더를 선택해 주세요.");color:root.muted;}
                    Rectangle{y:115px;height:190px;width:parent.width;
                        for run[i] in root.runs: FocusScope{
                            width:parent.width / 12;x:i * self.width;height:parent.height;
                            accessible-role:button;accessible-label:run.info;
                            accessible-action-default=>{root.run-id=run.id;}
                            key-pressed(e)=>{if e.text==Key.Return || e.text==" "{root.run-id=run.id;return accept;}return reject;}
                            Rectangle{background:parent.has-focus || root.run-id==run.id?root.inset:transparent;border-radius:5px;
                                Rectangle{x:parent.width * 0.22;width:parent.width * 0.56;y:parent.height - self.height;
                                    height:max(4px,parent.height * run.fraction);background:root.tones[run.tone];border-radius:3px;}
                                Image{y:parent.height - max(4px,parent.height * run.fraction) - 20px;width:16px;height:16px;source:root.task-icons[run.symbol];colorize:root.tones[run.tone];}
                            }
                            TouchArea{clicked=>{root.run-id=run.id;parent.focus();}}
                        }
                        if root.typical-line>0: Rectangle{y:parent.height * (1 - root.typical-line);height:1px;for dot[i] in 60: Rectangle{x:i * parent.width / 60;width:parent.width / 100;height:1px;background:root.muted;}}
                    }
                    Text{x:2px;y:312px;text:root.typical-label;color:root.muted;font-size:12px;}
                    for run in root.runs: Rectangle{
                        visible:root.run-id==run.id;y:337px;height:112px;width:parent.width;background:root.inset;border-radius:8px;
                        Text{x:10px;y:8px;width:parent.width - 20px;text:run.info;color:root.tones[run.tone];overflow:elide;}
                        ScrollView{x:10px;y:32px;width:parent.width - 20px;height:72px;content-height:max(72px,log-text.preferred-height);
                            log-text:=Text{width:parent.width - 12px;text:run.tail;color:root.ink;wrap:word-wrap;font-size:12px;}
                        }
                    }
                    Text{x:2px;y:460px;width:parent.width - 12px;text:root.task-notice;color:root.muted;wrap:word-wrap;}
                }
            }
        }
        if root.page==4: Rectangle {
            x:158px;y:48px;width:parent.width - 158px;height:parent.height - 77px;
            Text{x:20px;y:18px;text:"저장한 구성";color:root.ink;font-size:21px;font-weight:700;}
            Action{x:parent.width - 126px;y:14px;width:106px;height:34px;label:"돌아가기";enabled:!root.modal;
                activate=>{root.page=root.origin-page;}}
            if root.presets.length==0: Text{x:20px;y:88px;text:"저장한 구성이 없어요.";color:root.muted;}
            ScrollView{x:20px;y:66px;width:parent.width - 40px;height:parent.height - 188px;
                content-height:root.presets.length * 76px;
                for item[i] in root.presets:Rectangle{
                    x:0px;y:i * 76px;height:68px;width:parent.width - 14px;
                    background:root.inset;border-radius:9px;
                    Text{x:14px;y:10px;width:parent.width - 222px;text:item.name;color:root.ink;font-weight:700;overflow:elide;}
                    Text{x:14px;y:38px;width:parent.width - 222px;text:item.detail;color:root.muted;font-size:12px;overflow:elide;}
                    Action{x:parent.width - 202px;y:16px;width:106px;height:36px;label:"불러오기";enabled:!root.modal;
                        activate=>{root.command("preset.load",item.id,0);}}
                    Action{x:parent.width - 86px;y:16px;min-width:0px;width:74px;height:36px;label:"삭제";danger:true;enabled:!root.modal;
                        activate=>{root.command("preset.delete",item.id,0);}}
                }
            }
            LineEdit{x:20px;y:parent.height - 110px;width:parent.width - 194px;height:38px;text<=>root.preset-name;
                placeholder-text:"예: 쇼핑몰 웹";accessible-label:"구성 이름";enabled:!root.modal;}
            Action{x:parent.width - 162px;y:parent.height - 110px;width:142px;height:38px;label:"지금 구성 저장";
                primary:true;enabled:!root.modal;activate=>{root.command("preset.save",root.preset-name,0);}}
            Text{x:20px;y:parent.height - 62px;width:parent.width - 170px;height:54px;wrap:word-wrap;
                text:root.layout-notice;color:root.muted;font-size:13px;}
            if root.can-undo: Action{x:parent.width - 140px;y:parent.height - 56px;width:120px;height:36px;
                label:"되돌리기";enabled:!root.modal;activate=>{root.command("preset.undo","",0);}}
        }
        if root.page==3: Rectangle {
            x:158px;y:48px;width:parent.width - 158px;height:parent.height - 77px;
            background:root.inset;
            Text{x:16px;y:14px;text:"배치 편집";color:root.ink;font-size:21px;font-weight:700;}
            Text{x:16px;y:55px;text:"개발자 · 작업";color:root.muted;}
            ScrollView {
                x:12px;y:84px;width:parent.width - 346px;height:parent.height - 146px;
                content-height:root.grid-rows * 78px;
                for b[i] in root.buttons: FocusScope {
                    property<length> cell:(parent.width - 12px) / 4;
                    x:b.col * self.cell;y:b.row * 78px;
                    width:b.w * self.cell - 8px;height:b.h * 78px - 8px;
                    enabled:!root.modal;
                    accessible-role:button;accessible-label:b.name+" "+b.shortcut;
                    accessible-action-default=>{if self.enabled {root.choose(i);}}
                    key-pressed(e)=>{if self.enabled && (e.text==Key.Return || e.text==" "){root.choose(i);return accept;}return reject;}
                    Rectangle{
                        border-radius:9px;
                        border-width:parent.has-focus || root.index==i?2px:1px;
                        border-color:root.index==i?root.ink:root.tones[b.tone].with-alpha(0.6);
                        background:press.pressed?root.tones[b.pressed]:root.tones[b.tone].with-alpha(0.15);
                        Image{x:(parent.width - 20px)/2;y:parent.height/2 - 23px;width:20px;height:20px;source:root.icons[b.icon];colorize:press.pressed?root.surface:root.tones[b.tone];}
                        Text{x:4px;y:parent.height/2 + 1px;width:parent.width - 8px;height:26px;
                            horizontal-alignment:center;vertical-alignment:center;overflow:elide;
                            text:b.name;color:press.pressed?root.surface:root.ink;font-size:13px;font-weight:700;}
                        press:=TouchArea{enabled:!root.modal;clicked=>{root.choose(i);}}
                    }
                }
            }
            Action {width:parent.width - 354px;height:34px;x:14px;y:parent.height - 52px;label:"+ 버튼 추가";enabled:!root.modal && root.buttons.length<64;
                activate=>{root.choose(root.buttons.length);}}


            Rectangle{
                x:parent.width - 322px;width:322px;height:parent.height;background:root.surface;
                if root.index<0: Text{x:14px;y:14px;width:286px;text:root.notice;wrap:word-wrap;color:root.muted;}
                if root.index<0: Text{text:"버튼을 고르거나 추가하세요.";horizontal-alignment:center;color:root.muted;}
                if root.index>=0: ScrollView{
                    x:14px;y:10px;width:294px;height:parent.height - 20px;
                    content-height:516px;
                    Rectangle{
                        x:0px;y:0px;width:274px;height:516px;
                        Text{x:0px;text:"이름";y:8px;color:root.muted;}
                        LineEdit{x:78px;y:0px;height:34px;width:196px;text<=>root.draft.name;enabled:!root.modal;}
                        Text{x:0px;y:48px;text:"누르면";color:root.muted;}
                        LineEdit{x:78px;y:40px;height:34px;width:196px;text<=>root.draft.shortcut;enabled:!root.modal;}
                        record:=FocusScope{
                            x:0px;y:81px;width:274px;height:34px;
                            key-pressed(e)=>{
                                if !root.recording || root.modal || root.pick-target {return reject;}
                                if e.text==Key.Escape {root.recording=false;return accept;}
                                root.capture(e.text,e.modifiers.control,e.modifiers.alt,e.modifiers.shift,e.modifiers.meta);
                                return accept;
                            }
                            Action{width:274px;height:34px;enabled:!root.modal;
                                label:root.recording?"단축키를 눌러 주세요 · Esc 취소":"단축키 직접 입력";
                                activate=>{root.recording=true;record.focus();}}
                        }
                        Text{x:0px;y:133px;text:"받는 창";color:root.muted;}
                        Action {height:34px;x:78px;y:124px;width:196px;enabled:!root.modal;label:root.draft.receiver;
                            activate=>{root.recording=false;root.command("windows","",0);root.pick-target=true;}}
                        Text{x:0px;y:177px;text:"색";color:root.muted;}
                        for tone[i] in root.tones: Rectangle{
                            x:78px+i * 33px;y:169px;width:28px;height:28px;background:tone;border-radius:14px;
                            border-width:root.draft.tone==i?3px:0px;border-color:root.ink;
                            accessible-role:button;accessible-label:root.colors[i];
                            accessible-action-default=>{if !root.modal{root.draft.tone=i;root.draft.pressed=i;}}
                            TouchArea{enabled:!root.modal;clicked=>{root.draft.tone=i;root.draft.pressed=i;}}
                        }
                        Text{x:0px;y:213px;text:"아이콘";color:root.muted;}
                        for icon[i] in root.icons: Rectangle{
                            x:78px+mod(i,7) * 28px;y:209px+floor(i / 7) * 29px;width:26px;height:27px;
                            background:root.draft.icon==i?root.inset:root.surface;border-radius:4px;
                            border-width:root.draft.icon==i?1px:0px;border-color:root.ink;
                            Image{x:3px;y:3px;width:20px;height:20px;source:icon;colorize:root.ink;}
                            accessible-role:button;accessible-label:"아이콘 "+(i+1);
                            accessible-action-default=>{if !root.modal{root.draft.icon=i;}}
                            TouchArea{enabled:!root.modal;clicked=>{root.draft.icon=i;}}
                        }
                        Text{x:0px;y:312px;text:"크기";color:root.muted;}
                        Action {height:34px;x:78px;y:304px;min-width:0px;width:94px;label:"너비 "+root.draft.w;enabled:!root.modal;
                            activate=>{root.draft.w=mod(root.draft.w,4)+1;}}
                        Action {height:34px;x:180px;y:304px;min-width:0px;width:94px;label:"높이 "+root.draft.h;enabled:!root.modal;
                            activate=>{root.draft.h=mod(root.draft.h,4)+1;}}
                        Text{x:0px;y:353px;text:"누름";color:root.muted;}
                        Action {height:34px;x:78px;y:345px;width:196px;enabled:!root.modal;label:root.colors[root.draft.pressed];
                            activate=>{root.draft.pressed=mod(root.draft.pressed+1,6);}}
                        Text{x:0px;y:394px;text:"비활성";color:root.muted;}
                        Action {height:34px;x:78px;y:386px;width:196px;enabled:!root.modal;label:root.colors[root.draft.disabled];
                            activate=>{root.draft.disabled=mod(root.draft.disabled+1,6);}}
                        for label[i] in ["저장","취소","지우기"]: Action{
                            x:i * 93px;y:435px;min-width:0px;width:87px;height:38px;label:label;primary:i==0;danger:i==2;
                            enabled:!root.modal && (i!=2 || root.index<root.buttons.length);
                            activate=>{root.recording=false;if i==1{root.index=-1;}else{root.commit-button(i==2);}}
                        }
                        Text{x:0px;y:480px;width:274px;text:root.notice;color:root.muted;wrap:word-wrap;font-size:12px;}
                    }
                }
                if root.pick-target: Rectangle{
                    background:root.surface;
                    TouchArea{}
                    Action {height:34px;x:14px;y:12px;width:160px;label:"지금 쓰는 창";enabled:!root.modal;
                        activate=>{root.draft.target="";root.draft.receiver="지금 쓰는 창";root.close-picker();}}
                    Action {height:34px;x:192px;y:12px;width:110px;label:"취소";enabled:!root.modal;activate=>{root.close-picker();}}
                    ScrollView{x:12px;y:58px;width:298px;height:parent.height - 72px;content-height:root.choices.length * 40px;
                        for c[i] in root.choices: Action {height:34px;x:0px;width:274px;y:i * 40px;label:c.title;enabled:!root.modal && c.ready;
                            activate=>{root.draft.target=c.id;root.draft.receiver=c.title;root.pick-target=false;}}
                    }
                }
            }
        }
        if root.page==1 || root.page==2: VerticalLayout {
            x:182px;y:68px;width:parent.width - 206px;height:parent.height - 117px;spacing:24px;
            HorizontalLayout {
                height:36px;
                Text {text:root.page==0?"화면 조각":root.network?"연결과 화질":"기기와 권한";color:root.ink;font-size:21px;font-weight:700;}
                if root.page==1: Action {
                    width:114px;label:root.opened?"취소":"＋ 휴대폰 추가";primary:!root.opened && root.devices.length==0;
                    enabled: !root.blocked && !root.modal && root.address!="";
                    activate=>{root.command(root.opened?"cancel":"open","",0);}
                }
            }
            if root.opened && root.page==1: Rectangle {
                height:104px; border-radius:9px;background:root.inset;
                Text {x:16px;y:16px;color:root.muted;font-size:13px;text:root.network?"Wi-Fi · TLS 1.3":"같은 Wi-Fi의 휴대폰에서 아래 PC 주소를 입력하세요.";}
                Text {x:16px;y:44px;color:root.ink;font-size:28px;font-weight:600;text:root.address;}
                Action {x:parent.width - 128px;y:39px;width:110px;height:38px;label:"주소 복사";enabled:!root.modal && root.address!="";activate=>{root.command("copy",root.address,0);}}
            }
            if root.network: ScrollView {
                VerticalLayout {
                    spacing:12px; alignment:start;
                    Text {text:"화면이 밀려도 버튼을 먼저 전달해요.";color:root.muted;font-size:13px;}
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
                        VerticalLayout {
                            Text {text:"끊기면 자동으로 다시 연결";font-weight:600;color:root.ink;}
                            Text {text:"등록과 권한을 다시 확인한 뒤 이어요";font-size:13px;color:root.muted;}
                        }
                        CheckBox {width:44px;text:"";accessible-label:"끊기면 자동으로 다시 연결";
                            checked<=>root.reconnect;enabled:!root.modal;
                            toggled=>{root.command("reconnect",self.checked?"on":"off",0);}}
                    }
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
            Text {x:16px;color:root.muted;font-size:12px;text:root.blocked?"등록 시도가 너무 많아요. 1분 후 다시 시도하세요.":root.page!=4 && root.layout-notice!=""?root.layout-notice:root.status;}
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
fn to_part(row: &Value) -> Part {
    let n = |v: &Value| v.as_i64().unwrap_or(0) as i32;
    let crop = &row["crop"];
    Part {
        id: text(&row["id"]),
        source: text(&row["source"]),
        title: text(&row["title"]),
        shown: row["shown"] == true,
        sw: n(&row["size"][0]),
        sh: n(&row["size"][1]),
        cx: n(&crop["x"]),
        cy: n(&crop["y"]),
        cw: n(&crop["w"]),
        ch: n(&crop["h"]),
    }
}
impl Part {
    fn area(&self) -> Area {
        Area {
            x: self.cx,
            y: self.cy,
            w: self.cw,
            h: self.ch,
        }
    }
    fn with_area(mut self, r: Area) -> Self {
        self.cx = r.x;
        self.cy = r.y;
        self.cw = r.w;
        self.ch = r.h;
        self
    }
}
fn editor(ui: &Settings, tx: std::sync::mpsc::Sender<Value>) {
    let weak = ui.as_weak();
    let drag = std::cell::RefCell::new(None::<(Part, (i32, i32))>);
    ui.on_edit(move |kind, x, y, shift| {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.get_current();
        let size = (p.sw, p.sh);
        if p.source.is_empty() || p.sw < 1 || p.sh < 1 {
            return;
        }
        let area = match kind {
            0 => {
                *drag.borrow_mut() = Some((p, (x, y)));
                return;
            }
            1 => {
                if let Some((start, a)) = drag.borrow().as_ref()
                    && start.source == p.source
                    && start.id == p.id
                    && (start.sw, start.sh) == size
                {
                    let r =
                        start
                            .area()
                            .drag(size, *a, (x, y), (12. / ui.get_factor()).ceil() as i32);
                    ui.set_crop(start.clone().with_area(r));
                }
                return;
            }
            2 => {
                let Some((start, _)) = drag.take() else {
                    return;
                };
                if p.source != start.source || p.id != start.id || size != (start.sw, start.sh) {
                    return;
                }
                ui.get_crop().area()
            }
            _ => ui.get_crop().area().step(size, x, y, shift),
        };
        ui.set_crop(p.clone().with_area(area));
        if area != p.area() {
            let id = json!([p.id.as_str(), p.source.as_str(), size, area]).to_string();
            let _ = tx.send(json!({"op":"crop","id":id,"v":1}));
        }
    });
}
fn deck_editor(ui: &Settings, tx: std::sync::mpsc::Sender<Value>) {
    use slint::Model;
    let weak = ui.as_weak();
    ui.on_choose(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let b = ui
            .get_buttons()
            .row_data(index as usize)
            .unwrap_or_else(|| ButtonSpec {
                w: 1,
                h: 1,
                receiver: "지금 쓰는 창".into(),
                ..Default::default()
            });
        ui.set_draft(b);
        ui.set_index(index);
        ui.set_recording(false);
    });
    let weak = ui.as_weak();
    ui.on_capture(move |key, ctrl, alt, shift, meta| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(c) = key.chars().next() else { return };
        let k = match c {
            '\u{f704}'..='\u{f71b}' => format!("F{}", c as u32 - 0xf703),
            '\u{f700}' => "Up".into(),
            '\u{f701}' => "Down".into(),
            '\u{f702}' => "Left".into(),
            '\u{f703}' => "Right".into(),
            '\t' => "Tab".into(),
            '\n' | '\r' => "Enter".into(),
            ' ' => "Space".into(),
            '\u{7f}' => "Delete".into(),
            '\u{8}' => "Backspace".into(),
            c if c.is_ascii_alphanumeric() => c.to_ascii_uppercase().to_string(),
            _ => return,
        };
        let mut parts = vec![];
        for (flag, label) in [
            (ctrl, "Ctrl"),
            (alt, "Alt"),
            (shift, "Shift"),
            (meta, "Win"),
        ] {
            if flag {
                parts.push(label)
            }
        }
        parts.push(&k);
        let mut b = ui.get_draft();
        b.shortcut = parts.join("+").into();
        ui.set_draft(b);
        ui.set_recording(false);
    });
    let weak = ui.as_weak();
    ui.on_commit_button(move |remove| {
        let Some(ui) = weak.upgrade() else { return };
        let b = ui.get_draft();
        let button = json!({
            "name":b.name.trim(), "shortcut":b.shortcut.trim(), "icon":b.icon,
            "color":b.tone, "pressed":b.pressed, "disabled":b.disabled,
            "w":b.w, "h":b.h, "bound":false
        });
        let _ = tx.send(json!({
            "v":1, "op":if remove {"deck.remove"} else {"deck.save"},
            "revision":ui.get_revision(), "index":ui.get_index(),
            "target":b.target.as_str(), "button":button
        }));
    });
}
fn task_view(ui: &Settings, t: &Value) {
    if !t.is_object() {
        ui.set_task_ready(false);
        return;
    }
    let spec = &t["spec"];
    ui.set_saved_name(text(&spec["name"]));
    ui.set_saved_dir(text(&spec["dir"]));
    ui.set_saved_cmd(text(&spec["cmd"]));
    let style = |r: &Value| match r["state"].as_str() {
        Some("ok") => (2, "빌드 성공", 2),
        Some("fail") => (3, "빌드 실패", 4),
        Some("run") => (4, "빌드 중", 3),
        Some("stop") => (1, "빌드 중지함", 0),
        Some("unk") => (5, "빌드 상태 확인 안 됨", 4),
        _ => (0, "빌드", 0),
    };
    let secs = |ms: u64| format!("{:.1}초", (ms / 100) as f64 / 10.);
    let ms = t["ms"].as_u64().unwrap_or_default();
    let typical = t["typical"].as_u64().unwrap_or_default();
    let (icon, label, tone) = style(t);
    let running = t["state"] == "run";
    ui.set_task_tone(tone);
    ui.set_task_icon(icon);
    ui.set_task_idle(t["state"] == "idle");
    ui.set_task_title(
        format!(
            "{label}{}",
            if t["state"] == "idle" || t["state"] == "unk" {
                String::new()
            } else {
                format!(" · {}", secs(ms))
            }
        )
        .into(),
    );
    let sub = if t["ready"] != true {
        "실행할 명령을 등록해 주세요.".into()
    } else if running && typical > 0 {
        format!(
            "보통 {}{}",
            secs(typical),
            if ms > typical {
                "보다 오래 걸려요"
            } else {
                " 걸려요"
            }
        )
    } else if t["state"] == "fail" {
        t["code"]
            .as_u64()
            .map_or("실행 설정을 확인해 주세요.".into(), |code| {
                format!("종료 코드 {code} · 작업 기록을 확인해 주세요.")
            })
    } else {
        t["name"].as_str().unwrap_or_default().to_owned()
    };
    ui.set_task_description(sub.into());
    ui.set_task_notice(text(&t["notice"]));
    ui.set_task_ready(t["ready"] == true);
    ui.set_task_running(running);
    ui.set_task_progress(if running && typical > 0 {
        (ms as f32 / typical as f32).min(1.)
    } else {
        0.
    });
    let version = SharedString::from(t["revision"].to_string());
    if version == ui.get_task_version() {
        return;
    }
    ui.set_task_version(version);
    let Some(rows) = t["runs"].as_array() else {
        return;
    };
    let max = rows
        .iter()
        .filter_map(|r| r["ms"].as_u64())
        .max()
        .unwrap_or(0)
        .max(15000) as f32
        * 1.25;
    ui.set_typical_line(typical as f32 / max);
    ui.set_typical_label(if typical > 0 {
        format!("기준선 · 성공했을 때 보통 {} 걸려요.", secs(typical)).into()
    } else {
        SharedString::default()
    });
    let runs: Vec<_> = rows
        .iter()
        .map(|r| {
            let (sym, result, tone) = style(r);
            let time = r["start"].as_u64().unwrap_or(0) / 1000;
            let duration = r["ms"].as_u64().unwrap_or(0);
            let code = r["code"]
                .as_u64()
                .map_or(String::new(), |c| format!(" · 종료 코드 {c}"));
            RunRow {
                id: r["start"].to_string().into(),
                tone,
                symbol: sym,
                fraction: duration as f32 / max,
                info: format!(
                    "{:02}:{:02}:{:02} UTC · {result}{code} · {} · {}",
                    time / 3600 % 24,
                    time / 60 % 60,
                    time % 60,
                    if matches!(r["state"].as_str(), Some("run" | "unk")) {
                        "—".to_owned()
                    } else {
                        secs(duration)
                    },
                    text(&r["name"])
                )
                .into(),
                tail: text(&r["tail"]),
            }
        })
        .collect();
    if let Some(last) = runs.last() {
        ui.set_run_id(last.id.clone())
    }
    ui.set_runs(ModelRc::new(slint::VecModel::from(runs)));
}
fn refresh(ui: &Settings, v: &Value) {
    task_view(ui, &v["task"]);
    let settings = &v["profile"];
    if !ui.get_adjusting() {
        ui.set_ratio(settings["ratio"].as_u64().unwrap_or(42) as f32);
    }
    ui.set_layout_notice(text(&settings["notice"]));
    ui.set_can_undo(settings["undo"] == true);
    let presets: Vec<_> = settings["saved"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let minutes = r["id"]
                .as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0)
                / 60000;
            Preset {
                id: text(&r["id"]),
                name: text(&r["name"]),
                detail: format!(
                    "개발자 · 조각 {}개 · {}% · {:02}:{:02} UTC",
                    r["count"],
                    r["ratio"],
                    minutes / 60 % 24,
                    minutes % 60
                )
                .into(),
            }
        })
        .collect();
    ui.set_presets(ModelRc::new(slint::VecModel::from(presets)));
    let deck = &v["deck"];
    let rev = deck["revision"].as_i64().unwrap_or_default() as i32;
    ui.set_notice(text(&deck["notice"]));
    if rev != ui.get_revision() {
        let mut rows: Vec<_> = deck["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|b| {
                let n = |k: &str| b[k].as_i64().unwrap_or_default() as i32;
                let bound = b["bound"] == true;
                ButtonSpec {
                    col: 0,
                    row: 0,
                    name: text(&b["name"]),
                    shortcut: text(&b["shortcut"]),
                    receiver: if bound {
                        b["target"].as_str().unwrap_or("창 고르기").into()
                    } else {
                        "지금 쓰는 창".into()
                    },
                    target: if bound { "keep".into() } else { "".into() },
                    icon: n("icon"),
                    tone: n("color"),
                    pressed: n("pressed"),
                    disabled: n("disabled"),
                    w: n("w"),
                    h: n("h"),
                }
            })
            .collect();
        let mut occupied = std::collections::BTreeSet::new();
        let mut slot = 0;
        for b in &mut rows {
            while slot % 4 + b.w > 4 || (0..b.w).any(|x| occupied.contains(&(slot + x))) {
                slot += 1;
            }
            b.col = slot % 4;
            b.row = slot / 4;
            for y in 0..b.h {
                for x in 0..b.w {
                    occupied.insert(slot + y * 4 + x);
                }
            }
            slot += b.w;
        }
        ui.set_grid_rows(occupied.last().map_or(0, |v| v / 4 + 1));
        ui.set_revision(rev);
        ui.set_buttons(ModelRc::new(slint::VecModel::from(rows)));
        ui.set_index(-1);
        ui.set_pick_target(false);
    }
    let video = &v["video"];
    ui.set_online(
        v["devices"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|d| d["online"] == true)),
    );
    let rows = video["pieces"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let selected = rows
        .iter()
        .find(|row| row["id"] == video["selected"])
        .unwrap_or(&Value::Null);
    let part = to_part(selected);
    if ui.get_current() != part {
        ui.set_current(part.clone());
        ui.set_crop(part);
    }
    ui.set_parts(ModelRc::new(slint::VecModel::from(
        rows.iter().map(to_part).collect::<Vec<_>>(),
    )));
    ui.set_message(
        match selected["status"].as_str() {
            Some("ready") => "창을 따라가는 중",
            Some("min") => "창이 최소화됐어요",
            Some("closed") => "창이 닫혔어요. 다른 창을 골라 주세요.",
            Some("outside") => "선택 영역이 창 밖에 있어요. 창 전체로 다시 지정하세요.",
            Some("failed") => "화면을 가져오지 못했어요.",
            Some("hidden") => "화면을 가렸어요.",
            _ => "보여 줄 창을 골라 주세요",
        }
        .into(),
    );
    ui.set_reconnect(v["reconnect"] == true);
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

    ui.set_connected_name(
        rows.iter()
            .find(|d| d.online && !d.name.is_empty())
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "휴대폰".into()),
    );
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
    editor(&ui, tx.clone());
    deck_editor(&ui, tx.clone());
    project::connect(&ui);
    let tasks = tx.clone();
    ui.on_save_task(move |name,dir,cmd|{let _=tasks.send(json!({"v":1,"op":"task.save","name":name.as_str(),"dir":dir.as_str(),"cmd":cmd.as_str()}));});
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
                let saving = cmd["op"] == "task.save";
                if weak
                    .upgrade_in_event_loop(move |ui| {
                        refresh(&ui, &v);
                        if saving {
                            let msg = v["task"]["notice"]
                                .as_str()
                                .unwrap_or("엔진 연결을 확인해 주세요.");
                            ui.invoke_saved_project(msg == "명령을 저장했어요.", msg.into());
                        }
                    })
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
