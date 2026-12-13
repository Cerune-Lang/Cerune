//! Layout calls the same drawing closure once for all renderer choices.
use crate::Result;
use cerune_gui::raster::Surface;
use std::ffi::OsString;
#[cfg(feature = "gpu")]
mod gpu;

#[derive(Default)]
pub struct Options {
    mode: Option<String>,
    api: Option<String>,
    device: Option<String>,
    tolerance: Option<String>,
}
impl Options {
    pub fn consume(
        &mut self,
        key: &OsString,
        args: &mut impl Iterator<Item = OsString>,
    ) -> Result<bool> {
        let dst = match key.to_str() {
            Some("--renderer") => &mut self.mode,
            Some("--gpu-api") => &mut self.api,
            Some("--gpu-device") => &mut self.device,
            Some("--tolerance") => &mut self.tolerance,
            _ => return Ok(false),
        };
        if dst.is_some() {
            return Err(format!("duplicate {}", key.to_string_lossy()).into());
        }
        *dst = Some(
            args.next()
                .and_then(|s| s.into_string().ok())
                .ok_or_else(|| format!("missing value for {}", key.to_string_lossy()))?,
        );
        Ok(true)
    }
    pub fn open(self, observe: bool) -> Result<Renderer> {
        let mode = self.mode.as_deref().unwrap_or("cpu");
        let compare = match mode {
            "cpu" => {
                if self.api.is_some() || self.device.is_some() || self.tolerance.is_some() {
                    return Err("CPU renderer accepts no GPU options".into());
                }
                return Ok(Renderer::Cpu);
            }
            "gpu" => false,
            "compare" => true,
            _ => return Err("expected --renderer cpu|gpu|compare".into()),
        };
        if !compare && self.tolerance.is_some() {
            return Err("--tolerance requires --renderer compare".into());
        }
        let tolerance = self
            .tolerance
            .as_deref()
            .unwrap_or("0")
            .parse::<u8>()
            .map_err(|_| "expected --tolerance 0..255")?;
        let api = self
            .api
            .as_deref()
            .ok_or("GPU rendering requires --gpu-api vulkan|dx12|metal")?;
        let device = self.device.as_deref().unwrap_or("hardware");
        let software = match device {
            "hardware" => false,
            "software" => true,
            _ => return Err("expected --gpu-device hardware|software".into()),
        };
        #[cfg(feature = "gpu")]
        {
            let engine = gpu::Gpu::open(api, software, compare.then_some(tolerance), observe)
                .map_err(|e| format!("{mode} {api} {device}: {e}"))?;
            Ok(Renderer::Gpu(Box::new(engine)))
        }
        #[cfg(not(feature = "gpu"))]
        {
            let _ = (tolerance, software, observe);
            Err(
                format!("{mode} {api} {device}: this host was built without the gpu feature")
                    .into(),
            )
        }
    }
}
pub enum Renderer {
    Cpu,
    #[cfg(feature = "gpu")]
    Gpu(Box<gpu::Gpu>),
}
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub struct Frame {
    pub index: u64,
    pub w: i32,
    pub h: i32,
    pub bg: u32,
    pub smooth: bool,
}
impl Renderer {
    pub fn render(
        &mut self,
        frame: Frame,
        pixels: &mut [u32],
        draw: impl FnOnce(&mut Surface),
    ) -> Result<()> {
        match self {
            Self::Cpu => {
                draw(&mut Surface::new(
                    pixels,
                    frame.w,
                    frame.h,
                    frame.w as usize,
                ));
                Ok(())
            }
            #[cfg(feature = "gpu")]
            Self::Gpu(gpu) => gpu
                .render(frame, pixels, draw)
                .map_err(|e| format!("frame {} GPU: {e}", frame.index).into()),
        }
    }
}
