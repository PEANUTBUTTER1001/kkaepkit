use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub fn full((w, h): (i32, i32)) -> Self {
        Self { x: 0, y: 0, w, h }
    }
    pub fn clip(self, (w, h): (i32, i32)) -> Option<Self> {
        if self.x < 0 || self.y < 0 || self.w < 1 || self.h < 1 || self.x >= w || self.y >= h {
            return None;
        }
        Some(Self {
            w: self.w.min(w - self.x),
            h: self.h.min(h - self.y),
            ..self
        })
    }
    pub fn drag(self, size: (i32, i32), a: (i32, i32), b: (i32, i32), margin: i32) -> Self {
        let (w, h) = size;
        let (s, t) = a;
        let (x, y) = (b.0.clamp(0, w), b.1.clamp(0, h));
        let r = self.x + self.w;
        let d = self.y + self.h;
        let near = |a: i32, b: i32| (a - b).abs() <= margin;
        let corner = (near(s, self.x) || near(s, r)) && (near(t, self.y) || near(t, d));
        let (ax, ay) = if corner {
            (
                if s < self.x + self.w / 2 { r } else { self.x },
                if t < self.y + self.h / 2 { d } else { self.y },
            )
        } else if (self.x..r).contains(&s) && (self.y..d).contains(&t) {
            return Self {
                x: (self.x + x - s).clamp(0, w - self.w),
                y: (self.y + y - t).clamp(0, h - self.h),
                ..self
            };
        } else {
            a
        };
        if (ax - x).abs() < 2 || (ay - y).abs() < 2 {
            return self;
        }
        Self {
            x: ax.min(x),
            y: ay.min(y),
            w: (ax - x).abs(),
            h: (ay - y).abs(),
        }
    }
    pub fn step(mut self, (w, h): (i32, i32), dx: i32, dy: i32, resize: bool) -> Self {
        if resize {
            self.w = (self.w + dx).clamp(1, w - self.x);
            self.h = (self.h + dy).clamp(1, h - self.y)
        } else {
            self.x = (self.x + dx).clamp(0, w - self.w);
            self.y = (self.y + dy).clamp(0, h - self.h)
        }
        self
    }
}
// Fit all visible pieces in order. The remaining height becomes equal padding per slot.
pub fn layout(areas: &[Area], w: i32, h: i32, gap: i32) -> Vec<Area> {
    if areas.is_empty() {
        return vec![];
    }
    let n = areas.len() as i32;
    let room = h - gap * (n - 1);
    let natural: Vec<f64> = areas
        .iter()
        .map(|a| w as f64 * a.h.max(1) as f64 / a.w.max(1) as f64)
        .collect();
    let scale = ((room - n) as f64 / natural.iter().sum::<f64>()).min(1.);
    let heights: Vec<i32> = natural
        .iter()
        .map(|v| ((v * scale) as i32).max(1))
        .collect();
    let extra = room - heights.iter().sum::<i32>();
    let mut y = 0;
    areas
        .iter()
        .zip(heights)
        .enumerate()
        .map(|(i, (a, height))| {
            let pad = extra / n + i32::from((i as i32) < extra % n);
            let rect = Area {
                x: 0,
                y: y + pad / 2,
                w: ((height as f64 * a.w as f64 / a.h.max(1) as f64).round() as i32).clamp(1, w),
                h: height,
            };
            y += height + gap + pad;
            rect
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_and_clip() {
        let a = Area {
            x: 20,
            y: 30,
            w: 80,
            h: 50,
        };
        let size = (200, 120);
        assert_eq!(
            a.drag(size, (20, 30), (10, 20), 5),
            Area {
                x: 10,
                y: 20,
                w: 90,
                h: 60
            }
        );
        assert_eq!(a.drag(size, (50, 50), (200, 120), 5).x, 120);
        assert_eq!(a.clip((50, 90)).unwrap().w, 30);
        assert_eq!(a.clip((19, 120)), None);
        assert_eq!(a.step(size, 12, 0, false).x, 32);
        assert_eq!(a.step(size, 0, 100, true).h, 90);
    }
    #[test]
    fn fit_four() {
        for n in 1..=4 {
            let a = [
                Area::full((1920, 1080)),
                Area::full((1, 32000)),
                Area::full((30000, 1)),
                Area::full((1080, 1920)),
            ];
            let slots = layout(&a[..n], 720, 960, 4);
            assert_eq!(slots.len(), n);
            assert!(slots.windows(2).all(|p| p[0].y + p[0].h + 4 <= p[1].y));
            for s in slots {
                assert_eq!(s.clip((720, 960)), Some(s));
            }
        }
    }
}
