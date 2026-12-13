use crate::Result;
use cerune_gui::{
    Style, Theme,
    frame::{Builder, Frame, Node},
};
use serde_json::Value;
use std::{
    fs,
    io::{self, BufRead, Read, Write},
    path::Path,
};

pub fn dimensions(spec: &std::ffi::OsStr) -> Result<(i32, i32)> {
    let (w, h) = spec
        .to_str()
        .and_then(|value| value.split_once('x'))
        .ok_or("expected WxH")?;
    let (w, h) = (w.parse()?, h.parse()?);
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return Err("size out of range".into());
    }
    Ok((w, h))
}

pub fn frame(r: &mut impl BufRead) -> Result<Option<Frame>> {
    let mut builder = Builder::default();
    let mut total = 0usize;
    loop {
        let mut header = String::new();
        if r.by_ref().take(257).read_line(&mut header)? == 0 {
            if total == 0 {
                return Ok(None);
            }
            return Err("incomplete frame".into());
        }
        if !header.ends_with('\n') || header.len() > 257 {
            return Err("invalid header".into());
        }
        let raw: [i64; 9] = serde_json::from_str(&header)?;
        let size = usize::try_from(raw[8])?;
        if size > 4194304 {
            return Err("invalid payload".into());
        }
        total += header.len() + size + 1;
        if total > 4194304 {
            return Err("frame limit".into());
        }
        let mut buf = vec![0; size + 1];
        if let Err(err) = r.read_exact(&mut buf) {
            if err.kind() == io::ErrorKind::UnexpectedEof {
                return Err("incomplete payload or line feed".into());
            }
            return Err(err.into());
        }
        if buf.pop() != Some(b'\n') {
            return Err("missing line feed".into());
        }
        if let Some(frame) = builder.push(raw, String::from_utf8(buf)?)? {
            return Ok(Some(frame));
        }
    }
}

pub fn theme(path: &Path) -> Result<Theme> {
    let mut out = Theme::new();
    let data: Value = serde_json::from_slice(&fs::read(path)?)?;
    for (name, fields) in data.as_object().ok_or("expected group map")? {
        let mut style = Style {
            gap: 8,
            ..Style::default()
        };
        for (field, v) in fields.as_object().ok_or("expected style")? {
            let number = |min, max| {
                v.as_i64()
                    .filter(|i| (min..=max).contains(i))
                    .map(|n| n as i32)
                    .ok_or("style out of range")
            };
            match field.as_str() {
                "width" => style.width = number(1, 8192)?,
                "pad" => style.pad = number(0, 80)?,
                "gap" => style.gap = number(0, 80)?,
                "lightInk" => style.light_ink = Some(number(0, 0xffffff)? as u32),
                "darkInk" => style.dark_ink = Some(number(0, 0xffffff)? as u32),
                "font" => style.font = number(8, 96)?,
                "panel" => style.panel = v.as_bool().ok_or("expected bool")?,
                "accent" => style.accent = v.as_bool().ok_or("expected bool")?,
                "grow" => style.grow = v.as_bool().ok_or("expected bool")?,
                _ => return Err("unknown style".into()),
            }
        }
        out.insert(name.clone(), style);
    }
    Ok(out)
}

fn preference(path: &Path, n: &Node) -> Result<(i32, i32)> {
    let [_, value, write, ..] = n.args;
    let mut doc = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= 65536 => {
            serde_json::from_slice::<Value>(&fs::read(path)?)?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            serde_json::json!({"schema":"cerune-settings-v1","values":{}})
        }
        _ => return Err("not a settings file".into()),
    };
    if doc["schema"] != "cerune-settings-v1" || doc.as_object().map(|m| m.len()) != Some(2) {
        return Err("schema".into());
    }
    let map = doc["values"].as_object_mut().ok_or("settings")?;
    if map.len() > 256
        || map.iter().any(|(k, v)| {
            k.len() > 64
                || !k.starts_with(|c: char| c.is_ascii_lowercase())
                || !k.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.')
                })
                || !matches!(v.as_u64(), Some(0..=999999999))
        })
    {
        return Err("settings".into());
    }
    if write == 0 {
        return Ok(map
            .get(&n.text)
            .map_or((value, 1), |v| (v.as_i64().unwrap() as i32, 0)));
    }
    map.insert(n.text.clone(), value.into());
    if map.len() > 256 {
        return Err("settings capacity".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("path")?)?;
    serde_json::to_writer(&mut tmp, &doc)?;
    tmp.flush()?;
    tmp.persist(path)?;
    Ok((value, 0))
}
pub fn setting(path: Option<&Path>, n: &Node) -> String {
    let [id, default, ..] = n.args;
    let (value, status) = path.map_or((default, 2), |p| preference(p, n).unwrap_or((default, 3)));
    format!("S\n{id}\n{value}\n{status}\n")
}

pub fn capture(path: &Path, pixels: &[u32], w: i32, h: i32) -> Result<()> {
    let data: Vec<u8> = pixels
        .iter()
        .flat_map(|n| [(n >> 16) as u8, (n >> 8) as u8, *n as u8])
        .collect();
    let mut encoder = png::Encoder::new(fs::File::create_new(path)?, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&data)?;
    writer.finish()?;
    Ok(())
}
