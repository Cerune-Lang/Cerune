use cerune_gpu::Engine;
mod scene;
use super::{Frame, Result, Surface};
use scene::Scene;
use serde_json::json;
use std::{io::Write, time::Instant};

pub struct Gpu {
    engine: Engine,
    tolerance: Option<u8>,
    observe: bool,
    pass: u64,
    reference: Vec<u32>,
}

#[derive(Default, Debug)]
struct Difference {
    changed: usize,
    over: usize,
    max: u32,
    first: Option<usize>,
    first_over: Option<usize>,
}
fn compare(cpu: &[u32], gpu: &[u32], limit: u8) -> Difference {
    assert_eq!(cpu.len(), gpu.len());
    let mut diff = Difference::default();
    for (i, (&a, &b)) in cpu.iter().zip(gpu).enumerate() {
        if a == b {
            continue;
        }
        let delta = [0, 8, 16]
            .map(|n| ((a >> n) & 255).abs_diff((b >> n) & 255))
            .into_iter()
            .max()
            .unwrap();
        diff.changed += 1;
        diff.first.get_or_insert(i);
        diff.max = diff.max.max(delta);
        if delta > u32::from(limit) {
            diff.over += 1;
            diff.first_over.get_or_insert(i);
        }
    }
    diff
}
impl Gpu {
    pub fn open(api: &str, software: bool, tolerance: Option<u8>, observe: bool) -> Result<Self> {
        let engine = Engine::open(api, software, include_str!("gpu/raster.wgsl"), "paint")?;
        if observe {
            let _ = writeln!(
                std::io::stderr().lock(),
                "renderer-v1 {}",
                json!({"mode":if tolerance.is_some(){"compare"}else{"gpu"},"backend":"wgpu","device":engine.info,"tolerance":tolerance,"clock":"host-wall-ns"})
            );
        }
        Ok(Self {
            engine,
            tolerance,
            observe,
            pass: 0,
            reference: Vec::new(),
        })
    }
    pub fn render(
        &mut self,
        frame: Frame,
        pixels: &mut [u32],
        draw: impl FnOnce(&mut Surface),
    ) -> Result<()> {
        let Frame {
            w,
            h,
            bg,
            index,
            smooth,
        } = frame;
        let started = Instant::now();
        let reference = self.tolerance.map(|_| {
            self.reference.clear();
            self.reference.resize(pixels.len(), bg);
            Surface::new(&mut self.reference, w, h, w as usize)
        });
        let mut scene = Scene::new(w, h, bg, reference);
        draw(&mut Surface::for_target(w, h, &mut scene));
        let bins = scene.finish()?;
        let times = self.engine.dispatch(
            &[
                ("shapes", bytemuck::cast_slice(&scene.words)),
                ("tile index", bytemuck::cast_slice(&bins)),
                ("glyphs", &scene.masks),
            ],
            pixels,
            [scene.words[0].div_ceil(8), scene.words[1].div_ceil(8), 1],
        )?;
        let elapsed = started.elapsed();
        let mut failure = None;
        let reference = scene.reference();
        let diff = self.tolerance.map(|limit| {
            let d = compare(reference, pixels, limit);
            let first = d.first_over.or(d.first).map(|p| {
                let (x, y) = ((p % w as usize) as u32, (p / w as usize) as u32);
                let ids = scene.candidates(x, y);
                if d.over > 0 {
                    failure = Some(format!(
                        "{} pixels exceed tolerance {limit}, first at ({x},{y}), CPU {:06x}, GPU {:06x}, max error {}, commands {ids:?}",
                        d.over, reference[p], pixels[p], d.max
                    ));
                }
                json!({"x":x,"y":y,"cpu":reference[p],"gpu":pixels[p],"candidate_commands":ids})
            });
            json!({"different_pixels":d.changed,"exact":d.changed==0,"over_tolerance":d.over,"max_channel_delta":d.max,"first":first})
        });
        if self.observe {
            let _ = writeln!(
                std::io::stderr().lock(),
                "raster-v1 {}",
                json!({
                    "frame":index,"pass":self.pass,"size":[w,h],"smooth":smooth,
                    "operations":scene.commands.len(),"order_sha256":scene.digest(),
                    "cpu_ns":self.tolerance.map(|_|scene.cpu.as_nanos()),"elapsed_ns":elapsed.as_nanos(),
                    "upload_bytes":4*(scene.words.len()+bins.len())+scene.masks.len(),
                    "read_bytes":pixels.len()*4,"upload_ns":times.upload.as_nanos(),
                    "dispatch_ns":times.compute.as_nanos(),"read_ns":times.read.as_nanos(),"comparison":diff
                })
            );
        }
        self.pass += 1;
        if let Some(error) = failure {
            return Err(error.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerune_gui::raster::{Draw, Glyph, Raster, Rect, Shape};
    #[test]
    fn tolerance_is_inclusive_per_channel_and_never_hides_a_difference() {
        let d = compare(
            &[0x00ffff, 0x010102, 0x000100, 0xffffff],
            &[0x010000, 0x010001, 0x000000, 0xffffff],
            1,
        );
        assert_eq!(
            (d.changed, d.over, d.max, d.first_over),
            (3, 1, 255, Some(0))
        );
        let d = compare(&[0, 0, 0], &[0x010000, 0x000200, 0x0000ff], 2);
        assert_eq!((d.first, d.first_over, d.over), (Some(0), Some(2), 1));
        assert_eq!(compare(&[0], &[0], 0).first, None);
        assert_eq!(compare(&[0], &[0xffffff], 255).over, 0);
    }

    #[test]
    fn tiles_keep_order_clipping_and_origin() {
        let mut scene = Scene::new(35, 23, 0, None);
        for (command, shape) in [
            (12, Shape::Rect(Rect::new(-4, -4, 28, 20), 8)),
            (20, Shape::Triangle([0, 0, 4, 4, 6, 6])),
            (21, Shape::Stroke([1, 1, 1, 1], 1, false)),
            (31, Shape::Circle(17, 11, 10, true)),
            (
                39,
                Shape::Glyph(
                    &Glyph {
                        mask: vec![10, 20, 30],
                        width: 3,
                        height: 1,
                        ascent: 0,
                    },
                    14,
                    10,
                ),
            ),
        ] {
            scene.draw(Draw {
                command,
                shape,
                clip: Rect::new(2, 0, 31, 22),
                alpha: 133,
                color: 0x123456,
            });
        }
        let bins = scene.finish().unwrap();
        assert_eq!(&bins[bins[1] as usize..bins[2] as usize], &[0, 1, 2]);
        assert_eq!(bins[2], bins[3]);
        assert_eq!(scene.commands, [12, 31, 39]);
        assert_eq!(scene.candidates(16, 10), [12, 31, 39]);
        assert!(scene.candidates(1, 10).is_empty());
        assert_eq!(scene.masks, [10, 20, 30, 0]);
    }

    #[test]
    fn unsupported_values_are_rejected_at_the_original_command() {
        let mut scene = Scene::new(33, 32, 0, None);
        scene.draw(Draw {
            command: 14,
            shape: Shape::Stroke([-8191, -8191, 8191, 8191], 8192, true),
            clip: Rect::new(0, 0, 33, 32),
            alpha: 255,
            color: 0,
        });
        assert!(scene.failure.is_none());
        scene.draw(Draw {
            command: 19,
            shape: Shape::Circle(0, 8, 8192, false),
            clip: Rect::new(0, 0, 33, 32),
            alpha: 255,
            color: 0,
        });
        assert!(
            scene
                .finish()
                .unwrap_err()
                .to_string()
                .contains("command 19: coordinates")
        );
    }
}
