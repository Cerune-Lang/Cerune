use crate::{Target, Ui, frame::Node, raster::*};
use alloc::{collections::BTreeMap, string::String};
use core::cmp::{max, min};

#[derive(Clone, Copy, Default)]
pub struct Style {
    pub width: i32,
    pub pad: i32,
    pub gap: i32,
    pub font: i32,
    pub accent: bool,
    pub light_ink: Option<u32>,
    pub dark_ink: Option<u32>,
    pub panel: bool,
    pub grow: bool,
}
pub type Theme = BTreeMap<String, Style>;

fn extent(f: &mut impl Fonts, text: &str, size: i32) -> i32 {
    text.lines()
        .map(|line| {
            line.chars()
                .take(2048)
                .map(|c| f.glyph(c, size).width)
                .sum()
        })
        .max()
        .unwrap_or(0)
}
fn measure(n: &mut Node, f: &mut impl Fonts, theme: &Theme, parent: i32) {
    let a = n.args[0];
    let mut s = Style {
        font: parent,
        gap: 8,
        ..Style::default()
    };
    match n.op {
        100 => {
            s.pad = 20;
            s.gap = 12;
        }
        10 => {
            if let Some(custom) = theme.get(&n.text) {
                s = *custom;
                if s.font == 0 {
                    s.font = parent;
                }
            }
        }
        14 => {
            s.pad = 10;
            s.gap = 4;
        }
        _ => {}
    }
    n.style = s;
    for child in &mut n.children {
        measure(child, f, theme, s.font)
    }
    if n.op == 14 && n.children.iter().any(|c| c.style.grow) {
        n.style.grow = true;
    }
    let natural = match n.op {
        10 if a == 1 => n
            .children
            .iter()
            .fold(-s.gap, |w, c| (w + c.width + s.gap).min(32768)),
        10 | 100 | 14 => n.children.iter().map(|c| c.width).max().unwrap_or(0),
        15 => 300,
        16 => extent(f, &n.text, s.font) + 38,
        17 => 300,
        20 => n.args[1],
        12 | 13 => extent(f, &n.text, s.font),
        _ => 0,
    };
    n.width = if s.width > 0 {
        s.width
    } else {
        (natural + s.pad * 2).clamp(1, 32768)
    };
}

fn line_breaks(f: &mut impl Fonts, text: &str, size: i32, w: i32) -> i32 {
    let mut x = 0;
    let mut lines = 1;
    for c in text.chars() {
        if c == '\n' {
            x = 0;
            lines += 1;
            continue;
        }
        let advance = f.glyph(c, size).width;
        if x > 0 && x + advance > w {
            x = 0;
            lines += 1
        }
        x += advance;
    }
    lines
}

fn place(n: &mut Node, f: &mut impl Fonts, x: i32, y: i32, w: i32) -> i32 {
    let s = n.style;
    let pad = s.pad.min(w / 4);
    let inner = (w - 2 * pad).max(1);
    let left = x + pad;
    let height = match n.op {
        12 | 13 => line_breaks(f, &n.text, s.font, w) * (s.font + 6),
        15 => s.font + 22,
        16 => max(
            36,
            line_breaks(f, &n.text, s.font, max(w - 34, 1)) * (s.font + 6),
        ),
        17 => line_breaks(f, &n.text, s.font, w) * (s.font + 6) + 28,
        20 => ((i64::from(w) * i64::from(n.args[2]) / i64::from(n.args[1])).clamp(1, 65536)) as i32,
        10 if n.args[0] == 1 => {
            let fixed = n
                .children
                .iter()
                .filter(|c| !c.style.grow)
                .fold(0, |a, c| (a + c.width).min(32768));
            let flex = n.children.iter().filter(|c| c.style.grow).count() as i32;
            let gaps = s.gap * (n.children.len().saturating_sub(1) as i32);
            let share = if flex == 0 {
                0
            } else {
                (inner - fixed - gaps) / flex
            };
            let mut px = 0;
            let mut py = 0;
            let mut line = 0;
            for child in &mut n.children {
                let mut width = min(child.width, inner);
                if child.style.grow {
                    width = if share < min(inner, 120) {
                        inner
                    } else {
                        share
                    }
                }
                if px > 0 && px + width > inner {
                    px = 0;
                    py += line + s.gap;
                    line = 0;
                }
                line = max(line, place(child, f, left + px, y + pad + py, width));
                px += width + s.gap;
            }
            py + line + pad * 2
        }
        _ => {
            let mut top = 0;
            for child in &mut n.children {
                if top > 0 {
                    top += s.gap
                }
                let width =
                    if child.op == 20 || child.style.width > 0 || (child.op == 14 && n.op == 100) {
                        min(child.width, inner)
                    } else {
                        inner
                    };
                top += place(child, f, left, y + pad + top, width);
            }
            (top + 2 * pad).max(if n.op == 14 { 36 } else { 1 })
        }
    };
    n.rect = Rect::new(x, y, w, height);
    height
}

fn words(s: &mut Surface, f: &mut impl Fonts, r: Rect, value: &str, px: i32, color: u32) {
    let old = s.clip;
    s.clip = old.intersect(r);
    let (mut x, mut y) = (r.x, r.y);
    for c in value.chars() {
        if c == '\n' {
            x = r.x;
            y += px + 6;
            continue;
        }
        let g = f.glyph(c, px);
        if x > r.x && x + g.width > r.x + r.w {
            x = r.x;
            y += px + 6;
        }
        if y >= s.clip.y + s.clip.h {
            break;
        }
        s.glyph(g, x, y + px + 2 - g.ascent, color);
        x += g.width;
    }
    s.clip = old;
}

/// Paint one validated canvas into a caller-provided raster.
pub fn canvas(s: &mut Surface, f: &mut impl Fonts, n: &Node, r: Rect, smooth: bool) {
    let old = s.clip;
    s.clip = s.clip.intersect(r);
    let scale = |a: i32| {
        ((i64::from(a) * i64::from(r.w) / i64::from(n.args[1])).clamp(-2000000, 2000000)) as i32
    };
    for item in &n.children {
        s.command = item.command;
        let [a, b, c, d, e, g, color] = item.args;
        let (x, y) = (r.x + scale(a), r.y + scale(b));
        let ink = color as u32;
        match item.op {
            21 | 26 => s.rect(
                Rect::new(x, y, scale(a + c) - scale(a), scale(b + d) - scale(b)),
                if item.op == 26 { scale(e) } else { 0 },
                ink,
            ),
            22 if smooth => s.smooth_circle(x, y, scale(c), ink),
            22 => s.circle(x, y, scale(c), ink),
            23 => s.stroke(
                [x, y, r.x + scale(c), r.y + scale(d)],
                scale(e).max(1),
                ink,
                smooth,
            ),
            24 => s.triangle(
                [
                    x,
                    y,
                    r.x + scale(c),
                    r.y + scale(d),
                    r.x + scale(e),
                    r.y + scale(g),
                ],
                ink,
            ),
            25 => {
                let size = scale(c).clamp(1, 256);
                let mut cursor = x;
                for ch in item.text.chars() {
                    if cursor >= r.x + r.w {
                        break;
                    }
                    let gl = f.glyph(ch, size);
                    s.glyph(gl, cursor, y - gl.ascent, ink);
                    cursor += gl.width;
                }
            }
            27 => s.alpha = a as u32 * 255 / 100,
            _ => unreachable!(),
        }
    }
    s.alpha = 255;
    s.clip = old;
}

fn button_text(n: &Node, text: &mut String) {
    if matches!(n.op, 12 | 13) {
        text.push_str(&n.text);
    }
    for child in &n.children {
        button_text(child, text);
    }
}

struct View<'a, 'b, F> {
    surface: &'a mut Surface<'b>,
    fonts: &'a mut F,
    ui: &'a mut Ui,
    palette: [u32; 3],
    previous: Option<Target>,
}
impl<F: Fonts> View<'_, '_, F> {
    fn paint(&mut self, n: &Node, inherited: u32) {
        self.surface.command = n.command;
        let [paper, ink, accent] = self.palette;
        let [id, b, c, d, ..] = n.args;
        let st = n.style;
        let mut r = n.rect;
        r.y -= self.ui.scroll;
        let selected = n.op == 14 && b == 1;
        let override_ink =
            if (paper >> 16) * 299 + ((paper >> 8) & 255) * 587 + (paper & 255) * 114 >= 128000 {
                st.light_ink
            } else {
                st.dark_ink
            };
        let tone = override_ink.unwrap_or(if st.accent || selected {
            accent
        } else {
            inherited
        });
        let interactive = matches!(n.op, 14..=17 | 20) && id > 0;
        if interactive {
            let mut title = String::new();
            if n.op == 14 {
                button_text(n, &mut title);
            }
            self.ui.register(
                Target {
                    id,
                    op: n.op,
                    r,
                    b,
                    c,
                    d,
                },
                if n.op == 14 { &title } else { &n.text },
                self.previous,
            )
        }
        let focus = self.ui.focus == id && id > 0;
        let s = &mut *self.surface;
        let visible = r.y < s.clip.h && r.y + r.h > 0;
        if visible {
            if st.panel {
                s.rect(r, 16, mix(paper, accent, 19))
            }
            if focus && interactive {
                s.rect(Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4), 11, accent);
                s.rect(r, 10, paper);
            }
            match n.op {
                12 | 13 => words(s, self.fonts, r, &n.text, st.font, tone),
                14 | 15 => {
                    s.rect(
                        r,
                        9,
                        if selected {
                            accent
                        } else {
                            mix(paper, accent, 68)
                        },
                    );
                    s.rect(
                        Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2),
                        8,
                        mix(
                            paper,
                            accent,
                            if selected {
                                36
                            } else if self.ui.pressed == id {
                                60
                            } else if self.ui.pointer_phase() == crate::PointerPhase::Hover(id) {
                                28
                            } else {
                                8
                            },
                        ),
                    );
                    if n.op == 15 {
                        let field = self.ui.fields.entry(id).or_default();
                        let (value, caret, anchor) =
                            (field.text.as_str(), field.caret, field.anchor);
                        let mut shown = value;
                        if focus {
                            let mut available = max(1, r.w - 24);
                            for (offset, ch) in value[..caret].char_indices().rev() {
                                available -= self.fonts.glyph(ch, st.font).width;
                                if available < 0 {
                                    shown = &value[offset + ch.len_utf8()..];
                                    break;
                                }
                            }
                            let start = value.len() - shown.len();
                            let caret_x = extent(self.fonts, &value[start..caret], st.font);
                            if anchor != caret {
                                let anchor_x =
                                    extent(self.fonts, &value[start..max(start, anchor)], st.font)
                                        .min((r.w - 20).max(0));
                                s.rect(
                                    Rect::new(
                                        r.x + 10 + min(anchor_x, caret_x),
                                        r.y + 8,
                                        (caret_x - anchor_x).abs(),
                                        st.font + 5,
                                    ),
                                    0,
                                    mix(paper, accent, 80),
                                );
                            }
                            s.rect(
                                Rect::new(r.x + 10 + caret_x, r.y + 8, 2, st.font + 5),
                                0,
                                accent,
                            );
                        }
                        let mut x = r.x + 10;
                        let start = value.len() - shown.len();
                        field.stops.clear();
                        field.stops.push((x, start));
                        for (offset, ch) in shown.char_indices() {
                            x += self.fonts.glyph(ch, st.font).width;
                            if x > r.x + r.w - 10 {
                                break;
                            }
                            field.stops.push((x, start + offset + ch.len_utf8()));
                        }
                        let hint = value.is_empty() && !focus;
                        words(
                            s,
                            self.fonts,
                            Rect::new(r.x + 10, r.y + 8, r.w - 20, st.font + 6),
                            if hint { &n.text } else { shown },
                            st.font,
                            if hint { mix(paper, ink, 190) } else { ink },
                        );
                    }
                }
                16 => {
                    s.rect(Rect::new(r.x + 1, r.y + 6, 22, 22), 5, accent);
                    if b == 0 {
                        s.rect(Rect::new(r.x + 3, r.y + 8, 18, 18), 4, paper);
                    } else {
                        s.line([r.x + 6, r.y + 17, r.x + 10, r.y + 21], 2, paper);
                        s.line([r.x + 10, r.y + 21, r.x + 18, r.y + 12], 2, paper);
                    }
                    words(
                        s,
                        self.fonts,
                        Rect::new(
                            r.x + 32,
                            r.y + (r.h - st.font - 6).clamp(0, 6),
                            r.w - 32,
                            r.h,
                        ),
                        &n.text,
                        st.font,
                        ink,
                    );
                }
                17 => {
                    words(s, self.fonts, r, &n.text, st.font, ink);
                    let w = (r.w - 20).max(1);
                    let dx = (i64::from(b) * i64::from(w) / i64::from(c)) as i32;
                    s.rect(
                        Rect::new(r.x + 10, r.y + r.h - 15, w, 6),
                        3,
                        mix(paper, ink, 55),
                    );
                    s.rect(Rect::new(r.x + 10, r.y + r.h - 15, dx, 6), 3, accent);
                    s.circle(r.x + 10 + dx, r.y + r.h - 12, 9, accent);
                }
                20 => canvas(s, self.fonts, n, r, self.ui.smooth),
                _ => {}
            }
        }
        if n.op != 20 {
            for child in &n.children {
                self.paint(child, tone)
            }
        }
    }
}

impl Ui {
    pub fn draw(&mut self, root: &mut Node, theme: &Theme, s: &mut Surface, f: &mut impl Fonts) {
        let [bg, fg, accent, ..] = root.args;
        let r = s.clip;
        measure(root, f, theme, 16);
        let height = place(root, f, 0, 0, r.w);
        self.limit = (height - r.h).max(0);
        self.scroll = self.scroll.clamp(0, self.limit);
        let previous = self.target(self.pressed);
        self.targets.clear();
        s.command = root.command;
        s.rect(r, 0, bg as u32);
        View {
            previous,
            surface: s,
            fonts: f,
            ui: self,
            palette: [bg as u32, fg as u32, accent as u32],
        }
        .paint(root, fg as u32);
        s.command = root.command;
        let targets = &self.targets;
        self.fields
            .retain(|id, _| targets.iter().any(|t| t.id == *id && t.op == 15));
        if self.target(self.focus).is_none() {
            self.focus = 0;
        }
        self.finish_layout();
        if self.limit > 0 {
            let h = (i64::from(r.h) * i64::from(r.h) / i64::from(height)).max(14) as i32;
            let y = (i64::from(r.h - h) * i64::from(self.scroll) / i64::from(self.limit)) as i32;
            s.rect(
                Rect::new(r.w - 6, y, 5, h),
                2,
                mix(bg as u32, fg as u32, 110),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighboring_image_runs_meet_when_scaled_down() {
        struct NoText;
        impl Fonts for NoText {
            fn glyph(&mut self, _: char, _: i32) -> &Glyph {
                unreachable!()
            }
        }
        let mut layer = Node {
            args: [1, 6, 6, 0, 0, 0, 0],
            ..Node::default()
        };
        for row in 0..2 {
            for col in 0..2 {
                layer.children.push(Node {
                    op: 21,
                    args: [3 * col, 3 * row, 3, 3, 0, 0, 1 + col + 2 * row],
                    ..Node::default()
                });
            }
        }
        let mut pixels = [0; 25];
        let mut surface = Surface::new(&mut pixels, 5, 5, 5);
        canvas(
            &mut surface,
            &mut NoText,
            &layer,
            Rect::new(0, 0, 5, 5),
            true,
        );
        assert_eq!(
            pixels,
            [
                1, 1, 2, 2, 2, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 3, 3, 4, 4, 4, 3, 3, 4, 4, 4
            ]
        );
    }
}
