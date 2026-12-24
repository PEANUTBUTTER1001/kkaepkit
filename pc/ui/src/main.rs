use slint::ComponentHandle;

slint::slint! {
    #[edition = "1.19"]
    import { Button, LineEdit } from "std-widgets.slint";
    export struct Area { left:int, top:int, w:int, h:int }
    component Terminal inherits Rectangle {
        in property<string> label;
        in property<float> zoom: 1;
        in property<int> frame;
        background: #10171b;
        Text { x: 16px * parent.zoom; y: 10px * parent.zoom; text: parent.label; color: #eaf0f3; font-size: 15px * parent.zoom; }
        for n in 12: Text {
            x: 16px * parent.zoom; y: (45px + n * 23px) * parent.zoom;
            font-size: 14px * parent.zoom; color: n == 11 ? #7fe0c8 : #b4c0c7;
            text: " >  KkaepKit    /    " + parent.label + "    /    " + (parent.frame + n);
        }
    }
    export component Probe inherits Window {
        title: "KkaepKit · R0-E";
        width: 920px; height: 610px;
        background: #fbfcfd; default-font-size: 14.5px;
        in-out property<Area> area: {left: 32, top: 60, w: 460, h: 190};
        in property<int> frame;
        out property<string> label-text: name.text; callback begin(int,int);
        callback drag(int,int);
        callback step(int,int,bool);
        Text { x: 24px; y: 18px; text: "화면 조각"; color:#131a1f; font-size: 28px; font-weight: 700; }
        Text { x: 24px; y: 79px; text: "A    " + name.text; font-size: 18px; color:rgb(11,95,191); width: 420px; overflow: elide; }
        Button {
            x: 554px; y: 68px; width: 110px; height: 36px; text: "창 전체";
            clicked => { root.area = {left:0, top:0, w:640, h:340}; }
        }
        viewport := Rectangle {
            x: 24px; y: 118px; width: 640px; height: 340px;
            border-radius: 6px; clip:true;
            Terminal { label: name.text; frame: root.frame; }
            Rectangle { background: #070b0d99; }
            selection := Rectangle {
                x: root.area.left * 1px; y: root.area.top * 1px;
                width: root.area.w * 1px; height: root.area.h * 1px;
                clip: true;
                Terminal {
                    x: -parent.x; y: -parent.y; width: 640px; height: 340px;
                    label: name.text; frame: root.frame;
                }
                for i in 4: Rectangle {
                    width: 24px; height: 24px;
                    x: Math.mod(i, 2) == 0 ? 0px : parent.width - self.width;
                    y: i < 2 ? 0px : parent.height - self.height;
                    Rectangle {width: 24px; height: 4px; y: i < 2 ? 0px : 20px; background: #74b7ff;}
                    Rectangle {height: 24px; width: 4px; x: Math.mod(i,2) == 0 ? 0px : 20px; background: #74b7ff;}
                }
            }
            focus := FocusScope {
                accessible-role: groupbox;
                accessible-label: "휴대폰에 보낼 영역. 방향키로 이동, Shift와 방향키로 크기 조절. " + dimensions.text;
                key-pressed(event) => {
                    if (event.text == Key.LeftArrow) { root.step(-12,0,event.modifiers.shift); return accept; }
                    if (event.text == Key.RightArrow) { root.step(12,0,event.modifiers.shift); return accept; }
                    if (event.text == Key.UpArrow) { root.step(0,-12,event.modifiers.shift); return accept; }
                    if (event.text == Key.DownArrow) { root.step(0,12,event.modifiers.shift); return accept; }
                    return reject;
                }
            }
            if focus.has-focus: Rectangle {
                x: selection.x; y: selection.y; width: selection.width; height: selection.height;
                border-width: 1px; border-color: white;
            }
            TouchArea {
                mouse-cursor: crosshair;
                pointer-event(e) => {
                    if (e.kind == PointerEventKind.down && e.button == PointerEventButton.left) {
                        focus.focus();
                        root.begin(round(self.mouse-x / 1px),round(self.mouse-y / 1px));
                    }
                }
                moved => { if (self.pressed) { root.drag(round(self.mouse-x / 1px),round(self.mouse-y / 1px)); } }
            }
        }
        Text { x: 688px; y: 80px; text: "미리보기"; font-weight: 600; }
        Rectangle {
            x: 688px; y: 118px; width: 208px; height: 340px; clip: true; background: #eef2f4; border-radius: 7px;
            Rectangle {
                in property<float> ratio: min(1,196 / root.area.w);
                width: root.area.w * 1px * self.ratio; height: root.area.h * 1px * self.ratio;
                x: (parent.width - self.width)/2; y: (parent.height - self.height)/2;

                clip: true;
                Terminal {
                    zoom: parent.ratio; x: -root.area.left * 1px * self.zoom; y: -root.area.top * 1px * self.zoom;
                    width: 640px * self.zoom; height: 340px * self.zoom; label: name.text; frame: root.frame;
                }
            }
        }
        dimensions := Text {
            x: 24px; y: 470px; color:#46535c;
            text: "위치 " + root.area.left + ", " + root.area.top + "     크기 " + root.area.w + " × " + root.area.h;
        }
        Text { x: 24px; y: 519px; text: "조각 이름"; }
        name := LineEdit {x: 110px; y: 507px; width: 300px; height: 40px; text: "터미널"; accessible-label: "조각 이름"; }
        Text { x: 24px; y: 567px; text: "방향키로 이동, Shift와 방향키로 크기 조절"; color:rgb(88,101,110); }
        Text { x: 730px; y: 567px; text: "Built with Slint"; color:rgb(88,101,110); }
    }
}

const WIDTH: i32 = 640;
const HEIGHT: i32 = 340;

impl Area {
    fn step(mut self, dx: i32, dy: i32, resize: bool) -> Self {
        if resize {
            self.w = (self.w + dx).clamp(120.min(WIDTH - self.left), WIDTH - self.left);
            self.h = (self.h + dy).clamp(60.min(HEIGHT - self.top), HEIGHT - self.top);
        } else {
            self.left = (self.left + dx).clamp(0, WIDTH - self.w);
            self.top = (self.top + dy).clamp(0, HEIGHT - self.h);
        }
        self
    }

    fn drag(self, (sx, sy): (i32, i32), x: i32, y: i32) -> Self {
        let x = x.clamp(0, WIDTH);
        let y = y.clamp(0, HEIGHT);
        let right = self.left + self.w;
        let bottom = self.top + self.h;
        let west = (self.left - 9..=self.left + 21).contains(&sx);
        let east = (right - 21..=right + 9).contains(&sx);
        let north = (self.top - 9..=self.top + 21).contains(&sy);
        let south = (bottom - 21..=bottom + 9).contains(&sy);
        let (ax, ay) = if (west || east) && (north || south) {
            (
                if west { right } else { self.left },
                if north { bottom } else { self.top },
            )
        } else if (self.left..=right).contains(&sx) && (self.top..=bottom).contains(&sy) {
            return self.step(x - sx, y - sy, false);
        } else {
            if (sx - x).pow(2) + (sy - y).pow(2) < 100 {
                return self;
            }
            (sx, sy)
        };
        let w = (ax - x).abs().max(100);
        let h = (ay - y).abs().max(50);
        Self {
            left: if x < ax { ax - w } else { ax }.clamp(0, WIDTH - w),
            top: if y < ay { ay - h } else { ay }.clamp(0, HEIGHT - h),
            w,
            h,
        }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = Probe::new()?;
    let start = std::rc::Rc::new(std::cell::RefCell::new((ui.get_area(), (0, 0))));
    let saved = start.clone();
    let weak = ui.as_weak();
    ui.on_begin(move |x, y| {
        if let Some(ui) = weak.upgrade() {
            *saved.borrow_mut() = (ui.get_area(), (x, y));
        }
    });
    let weak = ui.as_weak();
    ui.on_drag(move |x, y| {
        if let Some(ui) = weak.upgrade() {
            let (area, origin) = start.borrow().clone();
            ui.set_area(area.drag(origin, x, y));
        }
    });
    let weak = ui.as_weak();
    ui.on_step(move |dx, dy, resize| {
        if let Some(ui) = weak.upgrade() {
            ui.set_area(ui.get_area().step(dx, dy, resize));
        }
    });
    let clock = slint::Timer::default();
    let weak = ui.as_weak();
    clock.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(200),
        move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_frame(ui.get_frame() + 1);
            }
        },
    );
    if std::env::args().any(|a| a == "--smoke") {
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(800), move || {
            check_ui(&weak.unwrap())
        });
    }
    ui.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area() -> Area {
        Area {
            left: 30,
            top: 40,
            w: 200,
            h: 100,
        }
    }
    #[test]
    fn keyboard() {
        assert_eq!(area().step(-120, -120, false).left, 0);
        assert_eq!(area().step(12, 0, true).w, 212);
        assert_eq!(area().step(0, -120, true).h, 60);
    }
    #[test]
    fn corners_and_bounds() {
        for origin in [
            (30, 40),
            (230, 40),
            (30, 140),
            (230, 140),
            (100, 85),
            (390, 225),
        ] {
            for x in [-1, 0, 10, 240, 640, 700] {
                for y in [-1, 0, 25, 99, 340, 500] {
                    let a = area().drag(origin, x, y);
                    assert!(
                        a.left >= 0
                            && a.top >= 0
                            && a.w >= 100
                            && a.h >= 50
                            && a.left + a.w <= WIDTH
                            && a.top + a.h <= HEIGHT
                    );
                }
            }
        }
    }
    #[test]
    fn create_and_move() {
        let a = area().drag((620, 330), 300, 150);
        assert_eq!((a.left, a.top, a.w, a.h), (300, 150, 320, 180));
        assert_eq!(a.drag((400, 200), 0, 0).left, 0);
    }
}
fn check_ui(ui: &Probe) {
    use slint::LogicalPosition as Point;
    use slint::platform::{Key, PointerEventButton, WindowEvent as Event};
    let window = ui.window();
    let drag = |start: Point, end: Point| {
        let button = PointerEventButton::Left;
        window.dispatch_event(Event::PointerMoved { position: start });
        window.dispatch_event(Event::PointerPressed {
            position: start,
            button,
        });
        window.dispatch_event(Event::PointerMoved { position: end });
        window.dispatch_event(Event::PointerReleased {
            position: end,
            button,
        });
    };
    let key = |text: slint::SharedString| {
        window.dispatch_event(Event::KeyPressed { text: text.clone() });
        window.dispatch_event(Event::KeyReleased { text });
    };
    let scale = window.scale_factor();
    let image = window.take_snapshot().expect("snapshot");
    println!(
        "scale={scale} width={} height={}",
        image.width(),
        image.height()
    );
    assert_eq!(image.width(), (920.0 * scale).round() as u32);
    assert_eq!(image.height(), (610.0 * scale).round() as u32);
    std::fs::write(format!("target/r0-e-{scale}.rgba"), image.as_bytes()).expect("snapshot write");
    drag(Point::new(160., 205.), Point::new(184., 229.));
    assert_eq!(ui.get_area().left, 56);
    key(Key::RightArrow.into());
    assert_eq!(ui.get_area().left, 68);
    drag(Point::new(240., 530.), Point::new(240., 530.));
    key("한".into());
    assert!(ui.get_label_text().contains('한'));
    key(Key::Backspace.into());
    assert!(!ui.get_label_text().contains('한'));
    println!("pointer keyboard Korean-character OK");
    slint::quit_event_loop().unwrap();
}
