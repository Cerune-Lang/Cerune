mod wayland;
mod x11;
use crate::Result;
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

#[allow(non_upper_case_globals)] // XKB key names match the protocol spelling.
fn key_input(sym: xkbcommon::xkb::Keysym, shift: bool, ctrl: bool) -> Option<cerune_gui::Input> {
    use cerune_gui::Input;
    use xkbcommon::xkb::{self, keysyms::*};
    if ctrl {
        return Input::shortcut(sym.key_char()?);
    }
    Some(
        match sym.raw() {
            KEY_Escape => Input::Escape,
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
            _ => {
                Input::Char(char::from_u32(xkb::keysym_to_utf32(sym)).filter(|c| !c.is_control())?)
            }
        }
        .with_shift(shift),
    )
}
