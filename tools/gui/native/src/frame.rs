//! Assemble one gui-v1 frame without OS handles, input streams or a window system.
use alloc::{
    collections::BTreeSet,
    string::{String, ToString},
    vec::Vec,
};
pub type Result<T> = core::result::Result<T, &'static str>;

#[derive(Default)]
pub struct Node {
    /// Zero-based position in the original gui-v1 frame, before layout.
    pub command: usize,
    pub op: i32,
    pub args: [i32; 7],
    pub text: String,
    pub children: Vec<Node>,
    pub(crate) width: i32,
    pub(crate) rect: crate::raster::Rect,
    pub(crate) style: crate::Style,
}
#[derive(Default)]
pub struct Frame {
    pub commands: usize,
    pub root: Node,
    pub timer: Option<(i32, i32)>,
    pub setting: Option<Node>,
}
#[derive(Default)]
pub struct Builder {
    stack: Vec<Node>,
    ids: BTreeSet<i32>,
    timer: Option<(i32, i32)>,
    setting: Option<Node>,
    count: usize,
    bytes: usize,
}
impl Builder {
    pub fn push(&mut self, raw: [i64; 9], body: String) -> Result<Option<Frame>> {
        self.count += 1;
        self.bytes += body.len();
        if raw[8] != body.len() as i64 || self.count > 16384 || self.bytes > 4194304 {
            return Err("frame size");
        }
        let mut node = Node {
            command: self.count - 1,
            op: i32::try_from(raw[0]).map_err(|_| "opcode")?,
            text: body,
            ..Node::default()
        };
        for i in 0..7 {
            if node.op == 13 && i == 0 {
                node.text = raw[1].to_string();
                continue;
            }
            node.args[i] = i32::try_from(raw[i + 1]).map_err(|_| "integer")?;
        }
        let op = node.op;
        let [a, b, c, d, e, _, color] = node.args;
        let rgb = |n| (0..=0xffffff).contains(&n);
        if self.stack.is_empty() {
            if op != 100 || ![a, b, c].into_iter().all(rgb) {
                return Err("begin");
            }
            self.stack.push(node);
            return Ok(None);
        }
        if op == 101 {
            if self.stack.len() != 1 || (self.setting.is_some() && self.count != 3) {
                return Err("unbalanced frame");
            }
            let mut ready = core::mem::take(self);
            return Ok(Some(Frame {
                commands: ready.count,
                root: ready.stack.pop().unwrap(),
                timer: ready.timer,
                setting: ready.setting,
            }));
        }
        if op == 11 {
            if self.stack.len() < 2 {
                return Err("end");
            }
            let child = self.stack.pop().unwrap();
            self.stack.last_mut().unwrap().children.push(child);
            return Ok(None);
        }
        let canvas = self.stack.last().unwrap().op == 20;
        if canvas != (21..=27).contains(&op) {
            return Err("drawing outside canvas");
        }
        if canvas && (!rgb(color) || node.args[..6].iter().any(|v| v.unsigned_abs() > 1_000_000)) {
            return Err("drawing argument");
        }
        let interactive = (14..=19).contains(&op) || (op == 20 && a != 0);
        if interactive
            && (!(1..=999999999).contains(&a)
                || !self.ids.insert(a)
                || self.stack.iter().any(|n| n.op == 14))
        {
            return Err("action ID");
        }
        let key = |dots| {
            node.text.len() <= 64
                && node.text.starts_with(|ch: char| ch.is_ascii_lowercase())
                && node.text.bytes().all(|v| {
                    v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'-' || (dots && v == b'.')
                })
        };
        match op {
            10 if (0..=1).contains(&a) && key(false) => {}
            12 | 13 | 15 | 24 => {}
            14 if (0..=2).contains(&b) => {}
            16 if (0..=1).contains(&b) => {}
            17 if (1..=999999999).contains(&c) && (0..=c).contains(&b) => {}
            18 if self.timer.is_none() && self.stack.len() == 1 && (16..=60000).contains(&b) => {
                self.timer = Some((a, b));
                return Ok(None);
            }
            19 if self.count == 2
                && key(true)
                && (0..=999999999).contains(&b)
                && (0..=1).contains(&c) =>
            {
                self.setting = Some(node);
                return Ok(None);
            }
            20 if (1..=1000000).contains(&b)
                && (1..=1000000).contains(&c)
                && (d == 0 || (1..=3).contains(&d) && a > 0) => {}
            21 if c >= 0 && d >= 0 => {}
            22 if c >= 0 => {}
            23 if e > 0 => {}
            25 if (1..=1024).contains(&c) && !node.text.contains(['\r', '\n']) => {}
            26 if c >= 0 && d >= 0 && e >= 0 => {}
            27 if (0..=100).contains(&a) => {}
            _ => return Err("unsupported gui-v1 command"),
        }
        if matches!(op, 10 | 14 | 20) {
            if self.stack.len() > 64 {
                return Err("nesting");
            }
            self.stack.push(node)
        } else {
            self.stack.last_mut().unwrap().children.push(node)
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_and_large_numbers() {
        let mut b = Builder::default();
        let push = |b: &mut Builder, op, v| b.push([op, v, 0, 0, 0, 0, 0, 0, 0], String::new());
        push(&mut b, 100, 0).unwrap();
        push(&mut b, 13, i64::MIN).unwrap();
        let f = push(&mut b, 101, 0).unwrap().unwrap();
        assert_eq!(f.root.children[0].text, i64::MIN.to_string());
        push(&mut b, 100, 0).unwrap();
        push(&mut b, 16, 7).unwrap();
        assert!(push(&mut b, 14, 7).is_err());
    }
}
