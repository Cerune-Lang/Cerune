//! Both live presentation and offline replay use the same explicit font.
mod wayland;
use crate::Result;
use ab_glyph::{Font, FontVec, ScaleFont};
use cerune_gui::raster::{Fonts, Glyph};
use std::{collections::HashMap, fs, path::Path};
mod x11;
use cerune_gui::Input;
use std::ffi::OsStr;

pub enum Window {
    Wayland(Box<wayland::Window>),
    X11(Box<x11::Window>),
}
impl Window {
    pub fn new(kind: &OsStr, w: i32, h: i32) -> Result<Self> {
        match kind.to_str() {
            Some("wayland") => Ok(Self::Wayland(Box::new(wayland::Window::new(w, h)?))),
            Some("x11") => Ok(Self::X11(Box::new(x11::Window::new(w, h)?))),
            _ => Err("expected --display wayland or --display x11".into()),
        }
    }
    pub fn poll(&mut self, push: impl FnMut(Input)) -> Result<Option<(i32, i32)>> {
        match self {
            Self::Wayland(window) => window.poll(push),
            Self::X11(window) => window.poll(push),
        }
    }
    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, title: &str) -> Result<bool> {
        match self {
            Self::Wayland(window) => window.present(pixels, w, h, title),
            Self::X11(window) => window.present(pixels, w, h, title),
        }
    }
}

pub struct Masks {
    font: FontVec,
    cache: HashMap<(char, i32), Glyph>,
    bytes: usize,
}

impl Masks {
    pub fn load(path: &Path) -> Result<Self> {
        let data = fs::read(path).map_err(|e| format!("cannot read --font: {e}"))?;
        let font = FontVec::try_from_vec(data).map_err(|_| "invalid --font data")?;
        Ok(Self {
            font,
            cache: HashMap::new(),
            bytes: 0,
        })
    }

    fn mask(&self, c: char, size: i32) -> Glyph {
        let scaled = self.font.as_scaled(size as f32);
        let glyph = scaled.scaled_glyph(c);
        let mut out = Glyph {
            width: (scaled.h_advance(glyph.id).ceil() as i32).clamp(1, 256),
            height: size,
            ascent: scaled.ascent().ceil() as i32,
            mask: Vec::new(),
        };
        let Some(outline) = scaled.outline_glyph(glyph) else {
            out.mask.resize((out.width * out.height) as usize, 0);
            return out;
        };
        let bounds = outline.px_bounds();
        let left = bounds.min.x as i32;
        let top = bounds.min.y as i32;
        let ink_width = bounds.width() as i32;
        let ink_height = bounds.height() as i32;
        if !(1..=256).contains(&ink_width) || !(1..=256).contains(&ink_height) {
            out.mask.resize((out.width * out.height) as usize, 0);
            return out;
        }
        // The shared layout uses the same width for the mask and pen advance.
        let offset = left.clamp(0, 256 - ink_width);
        out.width = out.width.max(offset + ink_width);
        out.height = ink_height;
        out.ascent = -top;
        out.mask.resize((out.width * out.height) as usize, 0);
        outline.draw(|x, y, coverage| {
            let i = y as usize * out.width as usize + offset as usize + x as usize;
            out.mask[i] = (coverage * 255.0).round() as u8;
        });
        out
    }
}

impl Fonts for Masks {
    fn glyph(&mut self, c: char, size: i32) -> &Glyph {
        if !self.cache.contains_key(&(c, size)) {
            let glyph = self.mask(c, size);
            if self.cache.len() >= 8192 || self.bytes + glyph.mask.len() > 16_777_216 {
                self.cache.clear();
                self.bytes = 0;
            }
            self.bytes += glyph.mask.len();
            self.cache.insert((c, size), glyph);
        }
        &self.cache[&(c, size)]
    }
}

#[allow(non_upper_case_globals)] // XKB key names match the protocol spelling.
fn key_input(sym: xkbcommon::xkb::Keysym, shift: bool) -> Option<cerune_gui::Input> {
    use cerune_gui::Input;
    use xkbcommon::xkb::{self, keysyms::*};
    Some(match sym.raw() {
        KEY_Tab => Input::Tab(shift),
        KEY_ISO_Left_Tab => Input::Tab(true),
        KEY_Return | KEY_KP_Enter => Input::Enter,
        KEY_BackSpace => Input::Back,
        KEY_space => Input::Space,
        KEY_Delete => Input::Delete,
        KEY_Home => Input::Home,
        KEY_End => Input::End,
        KEY_Page_Up => Input::Page(true),
        KEY_Page_Down => Input::Page(false),
        KEY_Left => Input::Arrow(1),
        KEY_Up => Input::Arrow(2),
        KEY_Right => Input::Arrow(3),
        KEY_Down => Input::Arrow(4),
        _ => Input::Char(char::from_u32(xkb::keysym_to_utf32(sym)).filter(|c| !c.is_control())?),
    })
}
