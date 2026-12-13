//! Read complete gui-v1 frames from stdin. Only RGB bytes go to stdout.
#[cfg(not(windows))]
use crate::font::Masks;
use crate::renderer::{Frame, Options};
#[cfg(windows)]
use crate::win::Masks;
use crate::{Result, files};
use cerune_gui::canvas;
use std::{
    ffi::OsString,
    io::{self, Write},
};

pub fn run(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let (w, h) = files::dimensions(&args.next().ok_or("expected --film WIDTHxHEIGHT")?)?;
    let (mut smooth, mut observe) = (false, false);
    let mut path = None;
    let mut options = Options::default();
    while let Some(opt) = args.next() {
        if options.consume(&opt, &mut args)? {
            continue;
        }
        match opt.to_str() {
            Some("--smooth") if !smooth => smooth = true,
            Some("--observe") if !observe => observe = true,
            Some("--font") if cfg!(not(windows)) && path.is_none() => {
                path = Some(std::path::PathBuf::from(
                    args.next().ok_or("missing font path")?,
                ));
            }
            _ => return Err("invalid film option".into()),
        }
    }
    #[cfg(not(windows))]
    let mut fonts = Masks::load(&path.ok_or("expected --font FONT.ttf")?)?;
    #[cfg(windows)]
    let mut fonts = Masks::new()?;
    let mut renderer = options.open(observe)?;
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut pixels = Vec::new();
    let mut row = vec![0u8; w as usize * 3];
    let mut index = 0u64;
    while let Some(frame) =
        files::frame(&mut input).map_err(|err| format!("frame {index}: {err}"))?
    {
        let [n] = frame.root.children.as_slice() else {
            return Err(format!("frame {index}: expected a single canvas").into());
        };
        if frame.timer.is_some()
            || frame.setting.is_some()
            || n.op != 20
            || n.args[0] != 0
            || n.args[3] != 0
            || i64::from(n.args[1]) * i64::from(h) != i64::from(n.args[2]) * i64::from(w)
        {
            return Err(format!(
                "frame {index}: expected a passive canvas matching the requested aspect ratio"
            )
            .into());
        }
        // Wait for a valid frame before reserving up to 256 MiB.
        pixels.clear();
        pixels.resize((w * h) as usize, frame.root.args[0] as u32);
        renderer.render(
            Frame {
                index,
                w,
                h,
                bg: frame.root.args[0] as u32,
                smooth,
            },
            &mut pixels,
            |s| {
                canvas(s, &mut fonts, n, s.clip, smooth);
            },
        )?;
        for line in pixels.chunks_exact(w as usize) {
            for (rgb, pixel) in row.as_chunks_mut::<3>().0.iter_mut().zip(line) {
                rgb.copy_from_slice(&pixel.to_be_bytes()[1..]);
            }
            output
                .write_all(&row)
                .map_err(|err| format!("frame {index}: {err}"))?;
        }
        output
            .flush()
            .map_err(|err| format!("frame {index}: {err}"))?;
        if observe {
            // Losing the optional trace must not interrupt the RGB stream.
            let _ = writeln!(
                io::stderr().lock(),
                "frame {index} commands {} pixels {}",
                frame.commands,
                w * h
            );
        }
        index += 1;
    }
    if index == 0 {
        return Err("empty film".into());
    }
    Ok(())
}
