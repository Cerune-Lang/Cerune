//! All calls stay on the thread that created the AppKit window.
use crate::Result;
use cerune_gui::Input;
use std::{
    ffi::{OsStr, c_void},
    ptr::NonNull,
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Event {
    kind: i32,
    x: i32,
    y: i32,
}
#[link(name = "cerune_appkit", kind = "static")]
#[link(name = "AppKit", kind = "framework")]
#[link(name = "Foundation", kind = "framework")]
#[link(name = "CoreGraphics", kind = "framework")]
#[link(name = "objc")]
unsafe extern "C" {
    fn ce_open(width: i32, height: i32, visible: i32) -> *mut c_void;
    fn ce_poll(window: *mut c_void, events: *mut Event, width: *mut i32, height: *mut i32) -> i32;
    fn ce_present(
        window: *mut c_void,
        pixels: *const u32,
        w: i32,
        h: i32,
        title: *const u8,
        len: usize,
    ) -> i32;
    fn ce_close(window: *mut c_void);
}

fn input(Event { kind, x, y }: Event) -> Option<Input> {
    Some(match kind {
        1 => Input::Down(x, y),
        2 => Input::Move(x, y),
        3 => Input::Up(x, y),
        4 => Input::Wheel(x),
        8 => Input::Blur,
        9 => Input::Leave,
        5 => match x {
            36 | 76 => Input::Enter,
            53 => Input::Escape,
            48 => Input::Tab(y != 0),
            51 => Input::Back,
            115 => Input::Home,
            116 => Input::Page(true),
            117 => Input::Delete,
            119 => Input::End,
            121 => Input::Page(false),
            123 => Input::Arrow(1),
            126 => Input::Arrow(2),
            124 => Input::Arrow(3),
            125 => Input::Arrow(4),
            _ => return None,
        }
        .with_shift(y != 0),
        7 => return Input::shortcut(char::from_u32(x as u32)?),
        6 if x == 32 => Input::Space,
        6 => Input::Char(char::from_u32(x as u32).filter(|c| !c.is_control())?),
        _ => return None,
    })
}

pub struct Window(NonNull<c_void>);
impl Window {
    pub fn new(kind: &OsStr, w: i32, h: i32) -> Result<Self> {
        if kind != "appkit" {
            return Err("expected --display appkit".into());
        }
        // ce_open returns a retained NSWindow or null. Drop consumes it once.
        let handle = unsafe { ce_open(w, h, 1) };
        Ok(Self(
            NonNull::new(handle).ok_or("cannot open AppKit window")?,
        ))
    }
    pub fn poll(&mut self, mut push: impl FnMut(Input)) -> Result<Option<(i32, i32)>> {
        let mut events = [Event::default(); 256];
        let (mut w, mut h) = (0, 0);
        // The view holds at most 256 pending CeInput values.
        let n = unsafe { ce_poll(self.0.as_ptr(), events.as_mut_ptr(), &mut w, &mut h) };
        if n < 0 {
            return Ok(None);
        }
        for event in events.into_iter().take(n as usize).filter_map(input) {
            push(event);
        }
        Ok(Some((w, h)))
    }
    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, title: &str) -> Result<bool> {
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || pixels.len() != (w * h) as usize
        {
            return Err("invalid AppKit image size".into());
        }
        // Both slices are copied synchronously by ce_present.
        if unsafe {
            ce_present(
                self.0.as_ptr(),
                pixels.as_ptr(),
                w,
                h,
                title.as_ptr(),
                title.len(),
            )
        } == 0
        {
            return Err("cannot copy AppKit frame".into());
        }
        Ok(true)
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        // This is the only owner of the retained window.
        unsafe { ce_close(self.0.as_ptr()) }
    }
}

#[test]
fn key_and_text_events() {
    let key = |kind, x, y| input(Event { kind, x, y });
    assert!(matches!(key(5, 48, 1), Some(Input::Tab(true))));
    assert!(matches!(key(5, 36, 0), Some(Input::Enter)));
    assert!(matches!(key(6, 0x65e5, 0), Some(Input::Char('日'))));
    assert!(key(6, 0xd800, 0).is_none());
    assert!(matches!(key(5, 123, 1), Some(Input::ExtendLeft)));
    assert!(matches!(key(7, 'v' as i32, 0), Some(Input::Paste)));
}
