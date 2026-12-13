//! Integer rasterizer. The caller owns the XRGB8888 rows and supplies glyph coverage.
use alloc::vec::Vec;
use core::cmp::{max, min};

#[derive(Default, Copy, Clone, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn intersect(self, b: Self) -> Self {
        let x = max(self.x, b.x);
        let y = max(self.y, b.y);
        Self::new(
            x,
            y,
            max(0, min(self.x + self.w, b.x + b.w) - x),
            max(0, min(self.y + self.h, b.y + b.h) - y),
        )
    }
}
pub struct Glyph {
    pub width: i32,
    pub height: i32,
    pub ascent: i32,
    pub mask: Vec<u8>,
}
pub trait Fonts {
    fn glyph(&mut self, c: char, size: i32) -> &Glyph;
}
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    let ch = |s: u32| ((((a >> s) & 255) * (255 - t) + ((b >> s) & 255) * t + 127) / 255) << s;
    ch(16) | ch(8) | ch(0)
}
/// A device-pixel operation. Glyph coverage is valid for this call only.
/// A single gui-v1 command can emit several operations in painter's order.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    Rect(Rect, i32),
    Circle(i32, i32, i32, bool),
    Triangle([i32; 6]),
    Stroke([i32; 4], i32, bool),
    Glyph(&'a Glyph, i32, i32),
}
#[derive(Clone, Copy)]
pub struct Draw<'a> {
    pub command: usize,
    pub clip: Rect,
    pub alpha: u32,
    pub color: u32,
    pub shape: Shape<'a>,
}

pub trait Raster {
    fn draw(&mut self, op: Draw<'_>);
}

pub struct Surface<'a> {
    pub pixels: &'a mut [u32],
    pub stride: usize,
    pub clip: Rect,
    pub alpha: u32,
    pub(crate) command: usize,
    target: Option<&'a mut dyn Raster>,
}
impl<'a> Surface<'a> {
    pub fn new(pixels: &'a mut [u32], width: i32, height: i32, stride: usize) -> Self {
        assert!(
            width > 0
                && height > 0
                && stride >= width as usize
                && height as usize <= pixels.len() / stride
        );
        Self {
            pixels,
            stride,
            clip: Rect::new(0, 0, width, height),
            alpha: 255,
            command: 0,
            target: None,
        }
    }

    /// Lay out once, sending operations to the selected renderer.
    pub fn for_target(width: i32, height: i32, target: &'a mut dyn Raster) -> Self {
        Self {
            pixels: &mut [],
            stride: 0,
            clip: Rect::new(0, 0, width, height),
            alpha: 255,
            command: 0,
            target: Some(target),
        }
    }
    fn emit(&mut self, shape: Shape<'_>, color: u32) {
        let op = Draw {
            command: self.command,
            clip: self.clip,
            alpha: self.alpha,
            color,
            shape,
        };
        if let Some(target) = self.target.as_mut() {
            target.draw(op);
        } else {
            self.rasterize(op);
        }
    }
    pub fn rect(&mut self, r: Rect, radius: i32, color: u32) {
        self.emit(Shape::Rect(r, radius), color)
    }
    pub fn circle(&mut self, x: i32, y: i32, r: i32, color: u32) {
        self.emit(Shape::Circle(x, y, r, false), color)
    }
    pub fn smooth_circle(&mut self, x: i32, y: i32, r: i32, color: u32) {
        self.emit(Shape::Circle(x, y, r, true), color)
    }
    pub fn triangle(&mut self, p: [i32; 6], color: u32) {
        self.emit(Shape::Triangle(p), color)
    }
    pub fn stroke(&mut self, p: [i32; 4], width: i32, color: u32, smooth: bool) {
        self.emit(Shape::Stroke(p, width, smooth), color)
    }
    pub fn glyph(&mut self, g: &Glyph, x: i32, y: i32, color: u32) {
        self.emit(Shape::Glyph(g, x, y), color)
    }

    pub fn rasterize(&mut self, op: Draw<'_>) {
        let color = op.color;
        self.alpha = op.alpha;
        self.clip = op.clip;
        match op.shape {
            Shape::Rect(r, radius) => self.fill_rect(r, radius, color),
            Shape::Circle(x, y, r, true) => self.fill_smooth_circle(x, y, r, color),
            Shape::Circle(x, y, r, false) => self.fill_circle(x, y, r, color),
            Shape::Triangle(points) => self.fill_triangle(points, color),
            Shape::Stroke(points, width, smooth) => self.fill_stroke(points, width, color, smooth),
            Shape::Glyph(g, x, y) => self.fill_glyph(g, x, y, color),
        }
    }
    fn shape(&mut self, r: Rect, color: u32, inside: impl Fn(i32, i32) -> bool) {
        let c = r.intersect(self.clip);
        for y in c.y..c.y + c.h {
            for x in c.x..c.x + c.w {
                if inside(x, y) {
                    let px = &mut self.pixels[y as usize * self.stride + x as usize];
                    *px = if self.alpha == 255 {
                        color
                    } else {
                        mix(*px, color, self.alpha)
                    };
                }
            }
        }
    }
    fn fill_rect(&mut self, r: Rect, radius: i32, color: u32) {
        let d = min(radius, min(r.w, r.h) / 2);
        self.shape(r, color, |x, y| {
            if d == 0 {
                return true;
            }
            let dx = max(0, max(r.x + d - x - 1, x - r.x - r.w + d)) as i64;
            let dy = max(0, max(r.y + d - y - 1, y - r.y - r.h + d)) as i64;
            dx * dx + dy * dy < i64::from(d) * i64::from(d)
        })
    }
    // Four subpixel tests per pixel with no second frame buffer.
    // The predicate receives displacements from the shape origin in quarter pixels.
    fn coverage(
        &mut self,
        bounds: Rect,
        color: u32,
        origin: (i32, i32),
        inside: impl Fn(i64, i64) -> bool,
    ) {
        let clip = bounds.intersect(self.clip);
        for y in clip.y..clip.y + clip.h {
            for x in clip.x..clip.x + clip.w {
                let dx = 4 * (i64::from(x) - i64::from(origin.0));
                let dy = 4 * (i64::from(y) - i64::from(origin.1));
                let count = u32::from(inside(dx - 1, dy - 1))
                    + u32::from(inside(dx + 1, dy - 1))
                    + u32::from(inside(dx - 1, dy + 1))
                    + u32::from(inside(dx + 1, dy + 1));
                if count > 0 {
                    let p = &mut self.pixels[y as usize * self.stride + x as usize];
                    *p = mix(*p, color, (count * self.alpha + 2) / 4);
                }
            }
        }
    }

    fn fill_smooth_circle(&mut self, x: i32, y: i32, r: i32, color: u32) {
        if r <= 0 {
            return;
        }
        self.coverage(
            Rect::new(x - r, y - r, 2 * r + 1, 2 * r + 1),
            color,
            (x, y),
            |dx, dy| dx * dx + dy * dy <= (4 * i64::from(r)).pow(2),
        )
    }
    fn fill_circle(&mut self, x: i32, y: i32, r: i32, color: u32) {
        if r <= 0 {
            return;
        }
        self.shape(
            Rect::new(x - r, y - r, 2 * r + 1, 2 * r + 1),
            color,
            |a, b| i64::from(a - x).pow(2) + i64::from(b - y).pow(2) <= i64::from(r).pow(2),
        )
    }
    fn fill_triangle(&mut self, [x, y, a, b, c, d]: [i32; 6], color: u32) {
        let left = min(x, min(a, c));
        let top = min(y, min(b, d));
        let edge = |x: i32, y: i32, a: i32, b: i32, u: i32, v: i32| {
            i64::from(u - x) * i64::from(b - y) - i64::from(v - y) * i64::from(a - x)
        };
        if edge(x, y, a, b, c, d) == 0 {
            return;
        }
        self.shape(
            Rect::new(
                left,
                top,
                max(x, max(a, c)) - left + 1,
                max(y, max(b, d)) - top + 1,
            ),
            color,
            |u, v| {
                let e = [
                    edge(x, y, a, b, u, v),
                    edge(a, b, c, d, u, v),
                    edge(c, d, x, y, u, v),
                ];
                e.iter().all(|k| *k >= 0) || e.iter().all(|k| *k <= 0)
            },
        )
    }
    pub fn line(&mut self, points: [i32; 4], width: i32, color: u32) {
        self.stroke(points, width, color, false)
    }
    fn fill_stroke(&mut self, [x, y, a, b]: [i32; 4], width: i32, color: u32, smooth: bool) {
        let w = (width + 1) / 2;
        let dx = i128::from(a - x);
        let dy = i128::from(b - y);
        let len = dx * dx + dy * dy;
        if len == 0 {
            return;
        }
        let bounds = Rect::new(
            min(x, a) - w,
            min(y, b) - w,
            (a - x).abs() + 2 * w + 1,
            (b - y).abs() + 2 * w + 1,
        );
        if smooth {
            let threshold = (2 * i128::from(width)).pow(2) * len;
            return self.coverage(bounds, color, (x, y), |u, v| {
                let (ux, uy) = (i128::from(u), i128::from(v));
                let along = ux * dx + uy * dy;
                along >= 0 && along <= 4 * len && (ux * dy - uy * dx).pow(2) <= threshold
            });
        }
        self.shape(bounds, color, |u, v| {
            let ux = i128::from(u - x);
            let uy = i128::from(v - y);
            let along = ux * dx + uy * dy;
            along >= 0
                && along <= len
                && 4 * (ux * dy - uy * dx).pow(2) <= i128::from(width).pow(2) * len
        })
    }
    fn fill_glyph(&mut self, g: &Glyph, x: i32, y: i32, color: u32) {
        let r = self.clip.intersect(Rect::new(x, y, g.width, g.height));
        for v in r.y..r.y + r.h {
            for u in r.x..r.x + r.w {
                let alpha = g.mask[((v - y) * g.width + u - x) as usize] as u32;
                if alpha > 0 {
                    let p = &mut self.pixels[v as usize * self.stride + u as usize];
                    *p = mix(*p, color, alpha * self.alpha / 255);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quarter_samples_respect_opacity_and_clip() {
        let mut pixels = [0; 35];
        let mut s = Surface::new(&mut pixels, 6, 5, 7);
        s.clip = Rect::new(1, 0, 4, 5);
        s.alpha = 128;
        s.stroke([-10, 2, 10, 2], 2, 0xffffff, true);
        assert_eq!(s.pixels[2 * 7 + 3], 0x808080);
        assert_eq!(s.pixels[7 + 3], 0x404040);
        s.smooth_circle(1, 2, 1, 0xff);
        assert_eq!(s.pixels[2 * 7 + 2], 0x6060a0);
        for row in pixels.chunks(7) {
            assert_eq!(row[0] | row[5] | row[6], 0);
        }
    }
    #[test]
    fn clipped_shapes_do_not_touch_padding() {
        let mut buf = [0x123456; 72];
        let mut s = Surface::new(&mut buf, 8, 8, 9);
        s.rect(Rect::new(0, 0, 8, 8), 0, 0);
        s.clip = Rect::new(1, 1, 6, 6);
        s.triangle([-100, -100, 120, 0, 0, 120], 0xff);
        s.line([-100, 3, 100, 3], 1, 0xff00);
        s.alpha = 128;
        s.circle(4, 3, 2, 0xff0000);
        assert_eq!(buf[31], 0x807f00);
        assert_eq!(buf[0], 0);
        for row in buf.chunks(9) {
            assert_eq!(row[8], 0x123456)
        }
    }
}
