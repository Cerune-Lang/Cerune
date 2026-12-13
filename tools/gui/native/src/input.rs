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
pub(crate) struct Field {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    // (position in the current view, UTF-8 offset). Rebuilt with the painted glyphs.
    pub stops: Vec<(i32, usize)>,
}
impl Field {
    fn select_at(&mut self, x: i32, extend: bool) {
        let Some(&(_, offset)) = self
            .stops
            .iter()
            .min_by_key(|(position, _)| x.abs_diff(*position))
        else {
            return;
        };
        if !self.text.is_char_boundary(offset) {
            return;
        }
        self.caret = offset;
        if !extend {
            self.anchor = offset;
        }
    }
    fn selection(&self) -> core::ops::Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    fn replace(&mut self, value: &str) {
        let range = self.selection();
        if value.len() > 4096 - (self.text.len() - range.len()) {
            return;
        }
        self.caret = range.start + value.len();
        self.anchor = self.caret;
        self.text.replace_range(range, value);
        self.stops.clear();
    }
    fn edit(&mut self, event: Input) {
        let prev = self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |c| self.caret + c.len_utf8());
        let range = self.selection();
        self.caret = match event {
            Input::SelectAll => {
                self.anchor = 0;
                self.caret = self.text.len();
                return;
            }
            Input::ExtendLeft => {
                self.caret = prev;
                return;
            }
            Input::ExtendRight => {
                self.caret = next;
                return;
            }
            Input::ExtendHome => {
                self.caret = 0;
                return;
            }
            Input::ExtendEnd => {
                self.caret = self.text.len();
                return;
            }
            Input::Home => 0,
            Input::End => self.text.len(),
            Input::Arrow(1) => {
                if range.is_empty() {
                    prev
                } else {
                    range.start
                }
            }
            Input::Arrow(3) => {
                if range.is_empty() {
                    next
                } else {
                    range.end
                }
            }
            Input::Back | Input::Delete => {
                if range.is_empty() {
                    self.anchor = if matches!(event, Input::Back) {
                        prev
                    } else {
                        next
                    };
                }
                return self.replace("");
            }
            Input::Char(ch) if !ch.is_control() => {
                return self.replace(ch.encode_utf8(&mut [0; 4]));
            }
            _ => return,
        };
        self.anchor = self.caret;
    }
}
/// The last transition is visible to replay even after capture ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerPhase {
    #[default]
    Idle,
    Hover(i32),
    Pressed(i32),
    Dragging(i32),
    Released(i32),
    Cancelled(i32),
}
#[derive(Default)]
pub struct Ui {
    phase: PointerPhase,
    cancellable: bool,
    pending_cancel: Option<String>,
    pub smooth: bool,
    pub targets: Vec<Target>,
    pub focus: i32,
    pub pressed: i32,
    pub scroll: i32,
    pub limit: i32,
    pub(crate) fields: BTreeMap<i32, Field>,
    clipboard: String,
    labels: BTreeMap<i32, (String, bool)>,
    last_slide: Option<i32>,
}
#[derive(Clone, Copy)]
pub enum Input {
    Down(i32, i32),
    Move(i32, i32),
    Up(i32, i32),
    Cancel,
    Escape,
    Blur,
    Leave,
    Tab(bool),
    Arrow(i32),
    Enter,
    Space,
    Back,
    Delete,
    Home,
    End,
    SelectAll,
    ExtendLeft,
    ExtendRight,
    ExtendHome,
    ExtendEnd,
    Copy,
    Cut,
    Paste,
    Page(bool),
    Char(char),
    Wheel(i32),
}
impl Input {
    /// Keep the last adjacent motion. Reserve room to finish a gesture even under load.
    pub fn enqueue(self, queue: &mut alloc::collections::VecDeque<Self>) {
        if matches!(self, Self::Move(..)) && matches!(queue.back(), Some(Self::Move(..))) {
            queue.pop_back();
        }
        if queue.len() < 254
            || queue.len() == 254 && matches!(self, Self::Up(..) | Self::Cancel | Self::Escape)
            || queue.len() < 256 && matches!(self, Self::Blur)
        {
            queue.push_back(self);
        }
    }

    pub fn shortcut(ch: char) -> Option<Self> {
        Some(match ch.to_ascii_lowercase() {
            'a' => Self::SelectAll,
            'c' => Self::Copy,
            'x' => Self::Cut,
            'v' => Self::Paste,
            _ => return None,
        })
    }
    pub fn with_shift(self, shift: bool) -> Self {
        if !shift {
            return self;
        }
        match self {
            Self::Home => Self::ExtendHome,
            Self::End => Self::ExtendEnd,
            Self::Arrow(1) => Self::ExtendLeft,
            Self::Arrow(3) => Self::ExtendRight,
            _ => self,
        }
    }
}

// These discriminants are part of the gui-v1 mode 3 wire format.
enum CancelReason {
    Escape = 1,
    LostCapture = 2,
    LostFocus = 3,
    TargetChanged = 4,
    Outside = 5,
    FocusMoved = 6,
}
impl Ui {
    pub(crate) fn register(&mut self, t: Target, label: &str, previous: Option<Target>) {
        let id = t.id;
        let (old, seen) = self.labels.entry(id).or_default();
        *seen = true;
        let changed = old != label;
        if changed {
            old.clear();
            old.push_str(label);
            self.fields.remove(&id);
        }
        if let Some(p) = previous
            && p.id == id
            && (changed
                || p.op != t.op
                || t.op == 17 && p.c != t.c
                || t.op == 20 && (p.b, p.c, p.d) != (t.b, t.c, t.d))
        {
            self.cancel(CancelReason::TargetChanged);
            self.focus = 0;
        }
        self.targets.push(t);
    }
    pub(crate) fn finish_layout(&mut self) {
        self.labels.retain(|_, (_, seen)| core::mem::take(seen));
        if let PointerPhase::Hover(id) = self.phase
            && self.target(id).is_none()
        {
            self.phase = PointerPhase::Idle;
        }
        if self.target(self.pressed).is_none() {
            self.cancel(CancelReason::TargetChanged);
        }
    }
    pub fn pointer_phase(&self) -> PointerPhase {
        self.phase
    }
    pub fn take_cancel(&mut self) -> Option<String> {
        self.pending_cancel.take()
    }
    fn cancel(&mut self, reason: CancelReason) {
        if core::mem::take(&mut self.cancellable) {
            self.pending_cancel = Some(format!("C\n{}\n{}\n", self.pressed, reason as i32));
        }
        if self.pressed != 0 {
            self.phase = PointerPhase::Cancelled(self.pressed);
        }
        self.pressed = 0;
        self.last_slide = None;
    }
    fn slide(&mut self, t: Target, x: i32) -> Option<String> {
        let width = i64::from((t.r.w - 20).max(1));
        let offset = (i64::from(x) - i64::from(t.r.x) - 10).clamp(0, width);
        let value = ((offset * i64::from(t.c) + width / 2) / width) as i32;
        if self.last_slide.replace(value) == Some(value) {
            return None;
        }
        Some(format!("V\n{}\n{value}\n", t.id))
    }
    pub fn target(&self, id: i32) -> Option<Target> {
        self.targets.iter().find(|p| p.id == id).copied()
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Target> {
        self.targets.iter().find(|p| p.r.contains(x, y)).copied()
    }
    pub fn input(&mut self, event: Input, height: i32) -> Option<String> {
        let result = self.dispatch(event, height);
        self.take_cancel().or(result)
    }
    fn dispatch(&mut self, event: Input, height: i32) -> Option<String> {
        let key = self.focus;
        let focused = self.target(key);
        let event = match (focused.map(|t| t.op), event) {
            (Some(15), _) => event,
            (_, Input::ExtendLeft) => Input::Arrow(1),
            (_, Input::ExtendRight) => Input::Arrow(3),
            _ => event,
        };
        match event {
            Input::Page(up) => {
                let step = (height - 24).max(1);
                self.scroll = self
                    .scroll
                    .saturating_add(if up { -step } else { step })
                    .clamp(0, self.limit);
            }
            Input::Wheel(delta) => {
                self.scroll = self.scroll.saturating_add(delta).clamp(0, self.limit);
            }
            Input::Leave => {
                if self.pressed == 0 {
                    self.phase = PointerPhase::Idle;
                }
            }
            Input::Blur => {
                if self.pressed == 0 {
                    self.phase = PointerPhase::Idle;
                }
                self.cancel(CancelReason::LostFocus);
                self.focus = 0;
            }
            Input::Cancel => self.cancel(CancelReason::LostCapture),
            Input::Escape => self.cancel(CancelReason::Escape),
            Input::Down(x, y) => {
                if self.pressed != 0 {
                    return None;
                }
                self.last_slide = None;
                self.focus = self.hit(x, y).map_or(0, |t| t.id);
                self.pressed = self.focus;
                self.phase = PointerPhase::Idle;
                let t = self.target(self.pressed)?;
                self.phase = PointerPhase::Pressed(t.id);
                self.cancellable = t.op == 20 && t.d == 3;
                if t.op == 15 {
                    self.fields.entry(t.id).or_default().select_at(x, false);
                }
                if t.op == 20 && t.d >= 2 {
                    return Some(pointer("D", t, x, y));
                }
            }
            Input::Move(x, y) => {
                let Some(t) = self.target(self.pressed) else {
                    self.phase = self
                        .hit(x, y)
                        .map_or(PointerPhase::Idle, |t| PointerPhase::Hover(t.id));
                    return None;
                };
                self.phase = PointerPhase::Dragging(t.id);
                if t.op == 15 {
                    self.fields.entry(t.id).or_default().select_at(x, true);
                }
                if t.op == 17 {
                    return self.slide(t, x);
                }
                if t.op == 20 && t.d >= 2 {
                    return Some(pointer("M", t, x, y));
                }
            }
            Input::Up(x, y) => {
                if self.cancellable && !self.target(self.pressed)?.r.contains(x, y) {
                    self.cancel(CancelReason::Outside);
                    return self.take_cancel();
                }
                self.cancellable = false;
                let previous = core::mem::take(&mut self.pressed);
                let t = self.target(previous)?;
                self.phase = PointerPhase::Released(t.id);
                if t.op == 15 {
                    self.fields.entry(t.id).or_default().select_at(x, true);
                }
                if t.op == 20 && t.d >= 2 {
                    return Some(pointer("U", t, x, y));
                }
                if t.op == 17 {
                    return self.slide(t, x);
                }
                if !t.r.contains(x, y) {
                    return None;
                }
                if t.op == 20 {
                    return Some(pointer("P", t, x, y));
                }

                if t.op == 14 || t.op == 16 {
                    return activate(t);
                }
            }
            Input::Tab(back) => {
                self.cancel(CancelReason::FocusMoved);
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
                        return Some(format!("T\n{key}\n{}\n", field.text));
                    }
                    field.edit(Input::Char(' '));
                } else {
                    return activate(t);
                }
            }
            Input::Arrow(direction) => {
                let t = focused?;
                if t.op == 15 {
                    self.fields.entry(key).or_default().edit(event);
                }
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
            Input::Copy | Input::Cut | Input::Paste => {
                if focused?.op == 15 {
                    let field = self.fields.entry(key).or_default();
                    let range = field.selection();
                    if matches!(event, Input::Paste) {
                        if !self.clipboard.is_empty() {
                            field.replace(&self.clipboard);
                        }
                    } else if !range.is_empty() {
                        self.clipboard = String::from(&field.text[range]);
                        if matches!(event, Input::Cut) {
                            field.replace("");
                        }
                    }
                }
            }
            Input::SelectAll
            | Input::ExtendLeft
            | Input::ExtendRight
            | Input::ExtendHome
            | Input::ExtendEnd
            | Input::Back
            | Input::Delete
            | Input::Char(_)
            | Input::Home
            | Input::End => {
                if focused?.op == 15 {
                    self.fields.entry(key).or_default().edit(event);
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
        pos(x.saturating_sub(t.r.x), t.r.w, t.b),
        pos(y.saturating_sub(t.r.y), t.r.h, t.c)
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_respects_scalar_and_byte_limits() {
        let mut f = Field::default();
        for c in "A🙂水".chars() {
            f.edit(Input::Char(c));
        }
        for op in [
            Input::Arrow(1),
            Input::Back,
            Input::Char('海'),
            Input::Delete,
            Input::Home,
            Input::Back,
            Input::Arrow(3),
            Input::Char('光'),
            Input::End,
        ] {
            f.edit(op);
        }
        assert_eq!(f.text, "A光海");
        for _ in 0..4090 {
            f.edit(Input::Char('x'));
        }
        f.edit(Input::Char('水'));
        assert_eq!(f.caret, 4096);
    }
    #[test]
    fn selected_scalars_stay_in_one_view_and_submit_only_on_enter() {
        let mut ui = Ui::default();
        for id in [1, 2] {
            ui.targets.push(Target {
                id,
                op: 15,
                r: Rect::new(0, 0, 80, 24),
                b: 0,
                c: 0,
                d: 0,
            });
        }
        for key in [
            Input::Tab(false),
            Input::Char('月'),
            Input::Char('🌙'),
            Input::Char('光'),
            Input::Arrow(1),
            Input::ExtendLeft,
            Input::Cut,
            Input::Tab(false),
            Input::Paste,
            Input::SelectAll,
            Input::Copy,
            Input::End,
            Input::Paste,
        ] {
            assert!(ui.input(key, 120).is_none());
        }
        assert_eq!(ui.input(Input::Enter, 120).unwrap(), "T\n2\n🌙🌙\n");
        ui.input(Input::Tab(true), 120);
        assert_eq!(ui.input(Input::Enter, 120).unwrap(), "T\n1\n月光\n");
        let mut other = Ui {
            targets: ui.targets,
            ..Ui::default()
        };
        other.input(Input::Tab(false), 120);
        other.input(Input::Paste, 120);
        assert_eq!(other.input(Input::Enter, 120).unwrap(), "T\n1\n\n");
    }

    #[test]
    fn overlong_replacement_preserves_both_selection_and_value() {
        let mut f = Field::default();
        f.replace(&"a".repeat(4096));
        f.edit(Input::ExtendLeft);
        f.replace("🌙");
        assert_eq!(f.text.len(), 4096);
        assert_eq!(f.selection(), 4095..4096);
        f.edit(Input::ExtendHome);
        f.replace("光");
        assert_eq!(f.text, "光");
        f.edit(Input::Home);
        f.edit(Input::ExtendRight);
        f.edit(Input::Delete);
        assert!(f.text.is_empty());
    }
    #[test]
    fn slider_tracks_layout_not_a_replacement_with_the_same_id() {
        let mut ui = Ui::default();
        let mut t = Target {
            id: 1,
            op: 17,
            r: Rect::new(0, 0, 120, 40),
            b: 0,
            c: 100,
            d: 0,
        };
        ui.register(t, "Lens", None);
        ui.input(Input::Down(10, 20), 100);
        assert_eq!(ui.input(Input::Move(50, 20), 100).unwrap(), "V\n1\n40\n");
        let previous = ui.targets.pop();
        t.b = 40;
        t.r = Rect::new(20, 0, 220, 40);
        ui.register(t, "Lens", previous);
        assert_eq!(ui.input(Input::Move(130, -20), 100).unwrap(), "V\n1\n50\n");
        assert!(ui.input(Input::Up(130, -20), 100).is_none());
        for replacement in [
            None,
            Some((17, 100, "Zoom")),
            Some((17, 200, "Lens")),
            Some((14, 100, "Lens")),
        ] {
            ui.targets.clear();
            ui.register(t, "Lens", None);
            ui.input(Input::Down(40, 20), 100);
            let previous = ui.targets.pop();
            if let Some((op, c, label)) = replacement {
                ui.register(Target { op, c, ..t }, label, previous);
            }
            ui.finish_layout();
            assert_eq!(ui.pressed, 0);
            assert!(ui.input(Input::Up(80, 20), 100).is_none());
        }
    }
    #[test]
    fn reverse_selection_uses_painted_stops_and_byte_offsets() {
        let mut field = Field::default();
        field.replace("A🌙光");
        field.stops.extend([(10, 0), (19, 1), (35, 5), (51, 8)]);
        field.select_at(36, false);
        field.select_at(17, true);
        assert_eq!(&field.text[field.selection()], "🌙");
        field.replace("月");
        assert_eq!(field.text, "A月光");
    }

    #[test]
    fn motion_bursts_preserve_order_and_terminals() {
        let mut q = alloc::collections::VecDeque::new();
        for x in 0..1000 {
            Input::Move(x, 1).enqueue(&mut q);
        }
        Input::Wheel(2).enqueue(&mut q);
        Input::Move(3, 4).enqueue(&mut q);
        assert!(matches!(
            q.make_contiguous(),
            [Input::Move(999, 1), Input::Wheel(2), Input::Move(3, 4)]
        ));
        for _ in 0..1000 {
            Input::Enter.enqueue(&mut q);
        }
        Input::Up(4, 5).enqueue(&mut q);
        Input::Blur.enqueue(&mut q);
        assert_eq!(q.len(), 256);
        assert!(matches!(q.pop_back(), Some(Input::Blur)));
        assert!(matches!(q.pop_back(), Some(Input::Up(4, 5))));
    }
    #[test]
    fn cancellable_canvas_ends_once_and_legacy_sketch_keeps_its_wire_format() {
        let t = Target {
            id: 4,
            op: 20,
            r: Rect::new(20, 30, 100, 100),
            b: 200,
            c: 200,
            d: 3,
        };
        for (event, reason) in [
            (Input::Escape, 1),
            (Input::Cancel, 2),
            (Input::Blur, 3),
            (Input::Up(120, 45), 5),
            (Input::Tab(false), 6),
        ] {
            let mut ui = Ui::default();
            ui.register(t, "Preview", None);
            assert_eq!(
                ui.input(Input::Down(30, 45), 300).unwrap(),
                "D\n4\n20\n30\n"
            );
            assert_eq!(ui.input(event, 300).unwrap(), format!("C\n4\n{reason}\n"));
            assert!(ui.input(Input::Up(40, 45), 300).is_none());
            assert!(ui.input(event, 300).is_none());
        }
        for removed in [false, true] {
            let mut ui = Ui::default();
            ui.register(t, "Preview", None);
            ui.input(Input::Down(30, 45), 300);
            ui.targets.clear();
            if !removed {
                ui.register(t, "Different", Some(t));
            }
            ui.finish_layout();
            assert_eq!(ui.take_cancel().unwrap(), "C\n4\n4\n");
            assert!(ui.take_cancel().is_none());
        }
        let mut ui = Ui::default();
        ui.register(Target { d: 2, ..t }, "Sketch", None);
        ui.input(Input::Down(30, 45), 300);
        assert!(ui.input(Input::Cancel, 300).is_none());
    }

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
