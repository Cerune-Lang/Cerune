//! Cerune's ordered, tiled pixel operations. Each tile keeps submission order.
use cerune_gui::raster::{Draw, Raster, Rect, Shape, Surface};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

const TILE: i32 = 16;
const MAX_OPERATIONS: usize = 262_144;
const MAX_REFERENCES: usize = 8_388_608;
const MAX_MASK: usize = 32 << 20;

pub(super) struct Scene<'a> {
    pub words: Vec<u32>,
    pub masks: Vec<u8>,
    pub commands: Vec<u32>,
    tiles: Vec<Vec<u32>>,
    references: usize,
    pub failure: Option<String>,
    reference: Option<Surface<'a>>,
    pub cpu: Duration,
}

impl<'a> Scene<'a> {
    pub fn new(w: i32, h: i32, bg: u32, reference: Option<Surface<'a>>) -> Self {
        let columns = (w + TILE - 1) / TILE;
        let rows = (h + TILE - 1) / TILE;
        Self {
            words: vec![w as u32, h as u32, bg, columns as u32],
            masks: Vec::new(),
            commands: Vec::new(),
            tiles: vec![Vec::new(); (columns * rows) as usize],
            references: 0,
            reference,
            failure: None,
            cpu: Duration::ZERO,
        }
    }

    // With endpoints in [-8191,8191], two products of a quarter-pixel delta
    // and a segment component still fit in a signed 32-bit shader register.
    fn push(&mut self, op: Draw<'_>) -> Result<(), &'static str> {
        if self.commands.len() >= MAX_OPERATIONS {
            return Err("operation limit");
        }
        let point = |v: &[i32]| -> Result<(), &'static str> {
            if v.iter().all(|n| (-8191..=8191).contains(n)) {
                Ok(())
            } else {
                Err("coordinates outside -8191..8191")
            }
        };
        let mut extra = [0; 4];
        let (kind, smooth, p, bounds) = match op.shape {
            Shape::Rect(r, radius) => {
                point(&[r.x, r.y])?;
                if r.w > 16384 || r.h > 16384 {
                    return Err("rectangle size");
                }
                extra[0] = radius.min(r.w.min(r.h) / 2);
                (21, false, [r.x, r.y, r.w, r.h], r)
            }
            Shape::Circle(x, y, r, aa) => {
                if r <= 0 {
                    return Ok(());
                }
                point(&[x, y, r])?;
                (
                    22,
                    aa,
                    [x, y, r, 0],
                    Rect::new(x - r, y - r, r * 2 + 1, r * 2 + 1),
                )
            }
            Shape::Stroke(ends @ [x, y, u, v], width, aa) => {
                point(&ends)?;
                if !(1..=8192).contains(&width) {
                    return Err("stroke width");
                }
                let (dx, dy) = (u - x, v - y);
                let len = dx * dx + dy * dy;
                if len == 0 {
                    return Ok(());
                }
                let w = (width + 1) / 2;
                // abs(cross) <= floor(sqrt(limit)) is exact for integer samples.
                let square = i64::from(width).pow(2) * i64::from(len);
                extra[2] = if aa {
                    (square * 4).isqrt()
                } else {
                    square.isqrt() / 2
                } as i32;
                (
                    23,
                    aa,
                    ends,
                    Rect::new(
                        x.min(u) - w,
                        y.min(v) - w,
                        dx.abs() + 2 * w + 1,
                        dy.abs() + 2 * w + 1,
                    ),
                )
            }
            Shape::Triangle(points @ [x, y, u, v, a, b]) => {
                point(&points)?;
                if (u - x) * (b - y) == (a - x) * (v - y) {
                    return Ok(());
                }
                let (l, t) = (x.min(u).min(a), y.min(v).min(b));
                extra[0] = a;
                extra[1] = b;
                (
                    24,
                    false,
                    [x, y, u, v],
                    Rect::new(l, t, x.max(u).max(a) - l + 1, y.max(v).max(b) - t + 1),
                )
            }
            Shape::Glyph(g, x, y) => {
                point(&[x, y, g.width, g.height])?;
                let offset = self.masks.len();
                if g.mask.len() != (g.width * g.height) as usize || g.mask.len() > MAX_MASK - offset
                {
                    return Err("glyph mask size");
                }
                self.masks.extend_from_slice(&g.mask);
                (
                    25,
                    false,
                    [x, y, g.width, offset as i32],
                    Rect::new(x, y, g.width, g.height),
                )
            }
        };
        let clip = bounds.intersect(op.clip);
        if clip.w == 0 || clip.h == 0 {
            return Ok(());
        }
        let (x1, y1) = (clip.x + clip.w, clip.y + clip.h);
        let columns = self.words[3] as i32;
        for row in clip.y / TILE..=(y1 - 1) / TILE {
            for col in clip.x / TILE..=(x1 - 1) / TILE {
                self.references += 1;
                if self.references > MAX_REFERENCES {
                    return Err("tile reference limit");
                }
                self.tiles[(row * columns + col) as usize].push(self.commands.len() as u32);
            }
        }
        self.commands.push(op.command as u32);
        self.words.extend([kind, op.alpha, op.color, smooth as u32]);
        self.words
            .extend([clip.x, clip.y, x1, y1].map(|v| v as u32));
        self.words.extend(p.map(|v| v as u32));
        self.words.extend(extra.map(|v| v as u32));
        Ok(())
    }

    pub fn finish(&mut self) -> crate::Result<Vec<u32>> {
        if let Some(error) = self.failure.take() {
            return Err(error.into());
        }
        // Storage bindings need at least one complete item, even in an empty frame.
        if self.commands.is_empty() {
            self.words.resize(20, 0)
        }
        self.masks
            .resize(self.masks.len().max(1).next_multiple_of(4), 0);
        let mut bins = Vec::with_capacity(self.tiles.len() + 1 + self.references);
        let mut next = (self.tiles.len() + 1) as u32;
        for tile in &self.tiles {
            bins.push(next);
            next += tile.len() as u32;
        }
        bins.push(next);
        for tile in self.tiles.drain(..) {
            bins.extend(tile)
        }
        Ok(bins)
    }
    pub fn reference(&self) -> &[u32] {
        self.reference.as_ref().map_or(&[], |s| &*s.pixels)
    }
    pub fn digest(&self) -> String {
        let mut sha = Sha256::new();
        for bytes in [
            bytemuck::cast_slice::<u32, u8>(&self.words),
            &self.masks,
            bytemuck::cast_slice(&self.commands),
        ] {
            sha.update((bytes.len() as u64).to_le_bytes());
            sha.update(bytes);
        }
        format!("{:x}", sha.finalize())
    }
    pub fn candidates(&self, x: u32, y: u32) -> Vec<u32> {
        let mut commands = Vec::new();
        for (&id, op) in self
            .commands
            .iter()
            .zip(self.words[4..].as_chunks::<16>().0)
        {
            if x >= op[4] && y >= op[5] && x < op[6] && y < op[7] && commands.last() != Some(&id) {
                commands.push(id)
            }
        }
        commands
    }
}
impl Raster for Scene<'_> {
    fn draw(&mut self, op: Draw<'_>) {
        if self.failure.is_some() {
            return;
        }
        if let Err(reason) = self.push(op) {
            self.failure = Some(format!("command {}: {reason}", op.command));
            return;
        }
        if let Some(cpu) = &mut self.reference {
            let start = Instant::now();
            cpu.rasterize(op);
            self.cpu += start.elapsed();
        }
    }
}
