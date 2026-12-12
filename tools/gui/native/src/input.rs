//! Events refer only to targets in the last frame.
use crate::raster::Rect;
use alloc::{collections::BTreeMap, format, string::String, vec::Vec};

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub id: i32,
    pub op: i32,
    pub r: Rect,
    pub b: i32,
    pub c: i32,
    pub d: i32,
}
#[derive(Default)]
pub struct Ui {
    pub targets: Vec<Target>,
    pub focus: i32,
    pub pressed: i32,
    pub scroll: i32,
    pub limit: i32,
    pub(crate) fields: BTreeMap<i32, String>,
}
#[derive(Clone, Copy)]
pub enum Input {
    Down(i32, i32),
    Move(i32, i32),
    Up(i32, i32),
    Tab(bool),
    Arrow(i32),
    Enter,
    Space,
    Back,
    Char(char),
    Wheel(i32),
}
impl Ui {
    pub fn target(&self, id: i32) -> Option<Target> {
        self.targets.iter().find(|p| p.id == id).copied()
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Target> {
        self.targets.iter().find(|p| p.r.contains(x, y)).copied()
    }
    pub fn input(&mut self, event: Input, height: i32) -> Option<String> {
        let key = self.focus;
        let focused = self.target(key);
        match event {
            Input::Wheel(delta) => {
                self.scroll = self.scroll.saturating_add(delta).clamp(0, self.limit);
            }
            Input::Down(x, y) => {
                self.focus = self.hit(x, y).map_or(0, |t| t.id);
                self.pressed = self.focus;
                if let Some(t) = self.target(self.pressed)
                    && t.op == 20
                    && t.d == 2
                {
                    return Some(pointer("D", t, x, y));
                }
            }
            Input::Move(x, y) => {
                if let Some(t) = self.target(self.pressed)
                    && t.op == 20
                    && t.d == 2
                {
                    return Some(pointer("M", t, x, y));
                }
            }
            Input::Up(x, y) => {
                let previous = core::mem::take(&mut self.pressed);
                let t = self.target(previous)?;
                if t.op == 20 && t.d == 2 {
                    return Some(pointer("U", t, x, y));
                }
                if !t.r.contains(x, y) {
                    return None;
                }
                if t.op == 20 {
                    return Some(pointer("P", t, x, y));
                }
                if t.op == 17 {
                    let width = (t.r.w - 20).max(1) as i64;
                    let value = ((i64::from(x - t.r.x - 10) * i64::from(t.c) + width / 2) / width)
                        .clamp(0, i64::from(t.c));
                    return Some(format!("V\n{}\n{value}\n", t.id));
                }
                if t.op == 14 || t.op == 16 {
                    return activate(t);
                }
            }
            Input::Tab(back) => {
                let len = self.targets.len();
                if len == 0 {
                    return None;
                }
                let index = self.targets.iter().position(|t| t.id == key);
                let next = if back {
                    (index.unwrap_or(0) + len - 1) % len
                } else {
                    (index.map_or(0, |i| i + 1)) % len
                };
                let target = self.targets[next];
                self.focus = target.id;
                self.scroll =
                    (self.scroll + target.r.y.min(0) + (target.r.y + target.r.h - height).max(0))
                        .clamp(0, self.limit);
            }
            Input::Enter | Input::Space => {
                let t = focused?;
                if t.op == 15 {
                    let field = self.fields.entry(key).or_default();
                    if matches!(event, Input::Enter) {
                        return Some(format!("T\n{key}\n{field}\n"));
                    }
                    if field.len() < 4096 {
                        field.push(' ')
                    }
                } else {
                    return activate(t);
                }
            }
            Input::Arrow(direction) => {
                let t = focused?;
                if t.op == 20 && t.d != 0 {
                    return Some(format!("K\n{key}\n{direction}\n"));
                }
                if t.op == 17 {
                    let step = if direction == 1 || direction == 4 {
                        -1
                    } else {
                        1
                    };
                    return Some(format!("V\n{key}\n{}\n", (t.b + step).clamp(0, t.c)));
                }
            }
            Input::Back => {
                if focused?.op == 15 {
                    self.fields.entry(key).or_default().pop();
                }
            }
            Input::Char(ch) => {
                if focused?.op == 15 && !ch.is_control() {
                    let field = self.fields.entry(key).or_default();
                    if field.len() + ch.len_utf8() <= 4096 {
                        field.push(ch)
                    }
                }
            }
        }
        None
    }
}
fn activate(t: Target) -> Option<String> {
    let id = t.id;
    match t.op {
        14 => Some(format!("A\n{id}\n")),
        16 => Some(format!("V\n{id}\n{}\n", 1 - t.b)),
        20 => Some(format!("P\n{id}\n{}\n{}\n", t.b / 2, t.c / 2)),
        _ => None,
    }
}
fn pointer(kind: &str, t: Target, x: i32, y: i32) -> String {
    let pos = |v: i32, size: i32, limit: i32| {
        i64::from(v.clamp(0, size - 1)) * i64::from(limit) / i64::from(size)
    };
    format!(
        "{kind}\n{}\n{}\n{}\n",
        t.id,
        pos(x - t.r.x, t.r.w, t.b),
        pos(y - t.r.y, t.r.h, t.c)
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled_drag_and_end() {
        let mut ui = Ui::default();
        ui.targets.push(Target {
            id: 4,
            op: 20,
            r: Rect::new(20, 30, 100, 100),
            b: 200,
            c: 200,
            d: 2,
        });
        assert_eq!(
            ui.input(Input::Down(30, 45), 400).unwrap(),
            "D\n4\n20\n30\n"
        );
        assert_eq!(ui.input(Input::Up(300, 10), 400).unwrap(), "U\n4\n198\n0\n");
        assert!(ui.input(Input::Move(80, 80), 400).is_none());
    }
}
