//! Stream RGB bands from a trusted Cerune program into a new PNG.
use std::{
    env,
    error::Error,
    fs::File,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn dimensions(w: u32, h: u32, grid: u32) -> Result<()> {
    if !(1..=7680).contains(&w) || !(1..=4320).contains(&h) || w > 3 * h || !(1..=4).contains(&grid)
    {
        return Err("expected up to 7680x4320, width <= 3 x height, grid 1..4".into());
    }
    Ok(())
}

#[cfg(windows)]
fn peak(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<usize> {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&counters) as u32;
    // SAFETY: caller holds the process handle throughout this synchronous query.
    let ok = unsafe { GetProcessMemoryInfo(handle, &mut counters, size) };
    (ok != 0).then_some(counters.PeakWorkingSetSize)
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [program, width, height, grid, scene, output] = args.as_slice() else {
        return Err("Usage: cerune-print PROGRAM WIDTH HEIGHT GRID SCENE NEW.png".into());
    };
    let number = |s: &std::ffi::OsString| -> Result<u32> {
        Ok(s.to_str().ok_or("expected decimal number")?.parse()?)
    };
    let (w, h, g) = (number(width)?, number(height)?, number(grid)?);
    dimensions(w, h, g)?;
    let output = Path::new(output);
    if output.try_exists()? {
        return Err("output exists".into());
    }
    let start = Instant::now();
    let mut temp = tempfile::NamedTempFile::new_in(output.parent().ok_or("output path")?)?;
    let mut encoder = png::Encoder::new(temp.as_file_mut(), w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let mut png = writer.stream_writer()?;
    let mut buf = Vec::with_capacity(w as usize * 32 * 3 + 1);
    #[cfg(windows)]
    let mut largest = Some(0);
    for top in (0..h).step_by(32) {
        let rows = (h - top).min(32);
        let dir = tempfile::tempdir()?;
        let mut child = Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        let mut running = child
            .args(["--cerune-runtime-v1", "--file-root"])
            .arg(dir.path())
            .arg("--")
            .args([w, h, top, rows, g].map(|v| v.to_string()))
            .arg(scene)
            .stdin(Stdio::null())
            .spawn()?;
        let result = running.wait()?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            largest = largest
                .zip(peak(running.as_raw_handle()))
                .map(|(a, b)| a.max(b));
        }
        if !result.success() {
            return Err(format!("band {top}: {result}").into());
        }
        let expected = u64::from(w * rows * 3);
        let path = dir.path().join("tile.rgb");
        if !path.symlink_metadata()?.is_file() {
            return Err("expected regular RGB file".into());
        }
        buf.clear();
        File::open(path)?.take(expected + 1).read_to_end(&mut buf)?;
        if buf.len() as u64 != expected {
            return Err(format!("wrong RGB length at row {top}").into());
        }
        png.write_all(&buf)?;
    }
    png.finish()?;
    writer.finish()?;
    temp.persist_noclobber(output)?;
    eprintln!(
        "{w}x{h} {} samples/pixel, {} ms",
        g * g,
        start.elapsed().as_millis()
    );
    #[cfg(windows)]
    {
        // SAFETY: the pseudo handle remains valid for the current process.
        let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() };
        if let (Some(host), Some(tile)) = (peak(me), largest) {
            eprintln!("Peak working set (bytes): PNG host {host}, largest band process {tile}");
        }
    }
    Ok(())
}

#[test]
fn dimensions_and_sample_limits() {
    assert!(dimensions(7680, 4320, 4).is_ok());
    for (w, h, g) in [
        (0, 1, 1),
        (1, 0, 1),
        (1, 1, 0),
        (4, 1, 1),
        (7681, 4320, 1),
        (7680, 4321, 1),
        (1, 1, 5),
    ] {
        assert!(dimensions(w, h, g).is_err());
    }
}
