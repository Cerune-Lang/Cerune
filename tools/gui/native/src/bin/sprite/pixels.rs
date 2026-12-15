use super::Result;
use std::{fs::File, io::BufReader, path::Path};

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
impl Image {
    pub fn load(path: &Path) -> Result<Self> {
        let mut reader = png::Decoder::new(BufReader::new(File::open(path)?)).read_info()?;
        let info = reader.info();
        if info.color_type != png::ColorType::Rgba
            || info.bit_depth != png::BitDepth::Eight
            || info.animation_control.is_some()
            || info.width > 4096
            || info.height > 4096
            || u64::from(info.width) * u64::from(info.height) > 4194304
        {
            return Err("expected a single RGBA8 sprite of at most 4 Mi pixels".into());
        }
        let mut buf = vec![0; reader.output_buffer_size().ok_or("image too large")?];
        let frame = reader.next_frame(&mut buf)?;
        Ok(Self::reduce(frame.width, frame.height, &buf))
    }

    // Area average in premultiplied space so transparent RGB never tints a strand.
    fn reduce(width: u32, height: u32, src: &[u8]) -> Self {
        let scale = width.max(height).div_ceil(384);
        let mut rgba = Vec::new();
        for y in (0..height).step_by(scale as usize) {
            for x in (0..width).step_by(scale as usize) {
                let mut sums = [0u32; 3];
                let mut alpha = 0u32;
                let mut n = 0;
                for j in y..height.min(y + scale) {
                    for i in x..width.min(x + scale) {
                        let k = ((j * width + i) * 4) as usize;
                        let a = u32::from(src[k + 3]);
                        for c in 0..3 {
                            sums[c] += u32::from(src[k + c]) * a;
                        }
                        alpha += a;
                        n += 1;
                    }
                }
                for s in sums {
                    rgba.push(((s + alpha / 2) / alpha.max(1)) as u8);
                }
                // Make faint matte noise click-through in the layered window.
                let coverage = ((alpha + n / 2) / n) as u8;
                rgba.push(if coverage < 8 { 0 } else { coverage });
            }
        }
        Self {
            width: width.div_ceil(scale),
            height: height.div_ceil(scale),
            rgba,
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut enc = png::Encoder::new(File::create_new(path)?, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut out = enc.write_header()?;
        out.write_image_data(&self.rgba)?;
        out.finish()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_rgb_does_not_bleed_into_the_preview() {
        let mut buf = [0u8; 385 * 4];
        buf[..8].copy_from_slice(&[255, 0, 0, 0, 0, 0, 255, 255]);
        buf[11] = 4;
        let image = Image::reduce(385, 1, &buf);
        assert_eq!(image.rgba[7], 0);
        assert_eq!(&image.rgba[..4], &[0, 0, 255, 128]);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("frame.png");
        image.save(&file).unwrap();
        assert!(image.save(&file).is_err());
        assert_eq!(Image::load(&file).unwrap().rgba, image.rgba);
    }
}
