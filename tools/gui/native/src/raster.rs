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
pub struct Surface<'a> {
    pub pixels: &'a mut [u32],
    pub stride: usize,
    pub clip: Rect,
    pub alpha: u32,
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
    pub fn rect(&mut self, r: Rect, radius: i32, color: u32) {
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
    pub fn circle(&mut self, x: i32, y: i32, r: i32, color: u32) {
        if r <= 0 {
            return;
        }
        self.shape(
            Rect::new(x - r, y - r, 2 * r + 1, 2 * r + 1),
            color,
            |a, b| i64::from(a - x).pow(2) + i64::from(b - y).pow(2) <= i64::from(r).pow(2),
        )
    }
    pub fn triangle(&mut self, [x, y, a, b, c, d]: [i32; 6], color: u32) {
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
    pub fn line(&mut self, [x, y, a, b]: [i32; 4], width: i32, color: u32) {
        let w = (width + 1) / 2;
        let dx = i128::from(a - x);
        let dy = i128::from(b - y);
        let len = dx * dx + dy * dy;
        if len == 0 {
            return;
        }
        self.shape(
            Rect::new(
                min(x, a) - w,
                min(y, b) - w,
                (a - x).abs() + 2 * w + 1,
                (b - y).abs() + 2 * w + 1,
            ),
            color,
            |u, v| {
                let ux = i128::from(u - x);
                let uy = i128::from(v - y);
                let along = ux * dx + uy * dy;
                along >= 0
                    && along <= len
                    && 4 * (ux * dy - uy * dx).pow(2) <= i128::from(width).pow(2) * len
            },
        )
    }
    pub fn glyph(&mut self, g: &Glyph, x: i32, y: i32, color: u32) {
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
