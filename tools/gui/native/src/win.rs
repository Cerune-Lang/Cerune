//! Only this adapter knows about HWNDs and Windows fonts. No screen readback.
use crate::Result;
use cerune_gui::{
    Input,
    raster::{Fonts, Glyph},
};
use std::{
    collections::HashMap,
    mem::zeroed,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    w,
};

fn bitmap(w: i32, h: i32) -> BITMAPINFO {
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info
}

const SIDE: usize = 640;
pub struct Masks {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: std::ptr::NonNull<u32>,
    cache: HashMap<(char, i32), Glyph>,
    bytes: usize,
}
impl Masks {
    pub fn new() -> Result<Self> {
        // A private top-down DIB is the only destination for TextOutW.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err("font DC".into());
            }
            let mut p = null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &bitmap(SIDE as i32, SIDE as i32),
                DIB_RGB_COLORS,
                &mut p,
                null_mut(),
                0,
            );
            if bitmap.is_null() {
                DeleteDC(dc);
                return Err("font bitmap".into());
            }
            let Some(pixels) = std::ptr::NonNull::new(p.cast::<u32>()) else {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return Err("missing font bitmap pixels".into());
            };
            pixels.write_bytes(0, SIDE * SIDE);
            let old = SelectObject(dc, bitmap);
            if old.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return Err("font selection".into());
            }
            SetTextColor(dc, 0xffffff);
            SetBkColor(dc, 0);
            Ok(Self {
                dc,
                bitmap,
                old,
                pixels,
                cache: HashMap::new(),
                bytes: 0,
            })
        }
    }
    fn mask(&mut self, c: char, size: i32) -> Glyph {
        let mut text = [0; 2];
        let chars = c.encode_utf16(&mut text);
        unsafe {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                ANTIALIASED_QUALITY.into(),
                0,
                w!("Yu Gothic UI"),
            );
            let original = SelectObject(self.dc, font);
            let mut extent = SIZE::default();
            let mut metrics = TEXTMETRICW::default();
            GetTextExtentPoint32W(self.dc, chars.as_ptr(), chars.len() as i32, &mut extent);
            GetTextMetricsW(self.dc, &mut metrics);
            let width = extent.cx.clamp(1, SIDE as i32);
            let height = extent.cy.clamp(1, SIDE as i32);
            // Flush before CPU access. Dimensions above never exceed the DIB.
            TextOutW(self.dc, 0, 0, chars.as_ptr(), chars.len() as i32);
            GdiFlush();
            let mut mask = Vec::with_capacity((width * height) as usize);
            for row in 0..height as usize {
                for col in 0..width as usize {
                    mask.push(*self.pixels.as_ptr().add(row * SIDE + col) as u8)
                }
            }
            SelectObject(self.dc, original);
            DeleteObject(font);
            Glyph {
                width,
                height,
                ascent: metrics.tmAscent,
                mask,
            }
        }
    }
}
impl Fonts for Masks {
    fn glyph(&mut self, c: char, size: i32) -> &Glyph {
        if !self.cache.contains_key(&(c, size)) {
            if self.bytes > 16_777_216 || self.cache.len() > 8192 {
                self.cache.clear();
                self.bytes = 0;
            }
            let g = self.mask(c, size);
            self.bytes += g.mask.len();
            self.cache.insert((c, size), g);
        }
        &self.cache[&(c, size)]
    }
}
impl Drop for Masks {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

// WM_PAINT can arrive during a modal resize loop. Keep a copy owned by the window.
#[derive(Default)]
struct Image {
    w: i32,
    h: i32,
    pixels: Vec<u32>,
}
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let image = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Image;
                if !image.is_null() && (*image).w > 0 {
                    let Image { w, h, pixels } = &*image;
                    SetDIBitsToDevice(
                        dc,
                        0,
                        0,
                        *w as u32,
                        *h as u32,
                        0,
                        0,
                        0,
                        *h as u32,
                        pixels.as_ptr().cast(),
                        &bitmap(*w, *h),
                        DIB_RGB_COLORS,
                    );
                }
                EndPaint(hwnd, &ps);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
pub struct Window {
    hwnd: HWND,
    image: Box<Image>,
    high: Option<u16>,
    captured: bool,
}
impl Window {
    pub fn new(w: i32, h: i32, show: bool) -> Result<Self> {
        unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: GetModuleHandleW(null()),
                lpszClassName: w!("CeruneSurface"),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let hwnd = CreateWindowExW(
                0,
                wc.lpszClassName,
                w!("Cerune"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                w,
                h,
                null_mut(),
                null_mut(),
                wc.hInstance,
                null(),
            );
            if hwnd.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            let mut image = Box::<Image>::default();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *image) as *mut Image as isize);
            if show {
                ShowWindow(hwnd, SW_SHOW);
            }
            Ok(Self {
                hwnd,
                image,
                high: None,
                captured: false,
            })
        }
    }
    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, title: &str) -> Result<bool> {
        self.image.w = w;
        self.image.h = h;
        self.image.pixels.clear();
        self.image.pixels.extend_from_slice(pixels);
        let title = title.encode_utf16().chain([0]).collect::<Vec<_>>();
        unsafe {
            SetWindowTextW(self.hwnd, title.as_ptr());
            InvalidateRect(self.hwnd, null(), 0);
        }
        Ok(true)
    }
    pub fn poll(&mut self, mut push: impl FnMut(Input)) -> Result<Option<(i32, i32)>> {
        unsafe {
            let mut msg = MSG::default();
            for _ in 0..128 {
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if msg.message == WM_QUIT {
                    return Ok(None);
                }
                if msg.hwnd == self.hwnd {
                    let x = msg.lParam as i16 as i32;
                    let y = (msg.lParam >> 16) as i16 as i32;
                    match msg.message {
                        WM_LBUTTONDOWN => {
                            SetCapture(self.hwnd);
                            self.captured = true;
                            push(Input::Down(x, y));
                        }
                        WM_LBUTTONUP => {
                            self.captured = false;
                            ReleaseCapture();
                            push(Input::Up(x, y));
                        }
                        WM_MOUSEMOVE if self.captured => push(Input::Move(x, y)),
                        WM_MOUSEWHEEL => {
                            push(Input::Wheel(-((msg.wParam >> 16) as i16 as i32) / 2))
                        }
                        WM_KEYDOWN => match msg.wParam as u16 {
                            VK_TAB => push(Input::Tab(GetKeyState(VK_SHIFT as i32) < 0)),
                            VK_RETURN => push(Input::Enter),
                            VK_HOME => push(Input::Home),
                            VK_END => push(Input::End),
                            VK_DELETE => push(Input::Delete),
                            VK_PRIOR => push(Input::Page(true)),
                            VK_NEXT => push(Input::Page(false)),
                            VK_BACK => push(Input::Back),
                            VK_LEFT..=VK_DOWN => {
                                push(Input::Arrow(msg.wParam as i32 - VK_LEFT as i32 + 1))
                            }
                            _ => {}
                        },
                        WM_CHAR => {
                            let u = msg.wParam as u16;
                            if (0xd800..=0xdbff).contains(&u) {
                                self.high = Some(u)
                            } else {
                                for c in char::decode_utf16(self.high.take().into_iter().chain([u]))
                                    .flatten()
                                {
                                    if c == ' ' {
                                        push(Input::Space)
                                    } else if !c.is_control() {
                                        push(Input::Char(c))
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let mut r = RECT::default();
            if GetClientRect(self.hwnd, &mut r) == 0 {
                return Ok(None);
            }
            Ok(Some((r.right, r.bottom)))
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
        }
    }
}

#[test]
fn private_window_handles_its_own_messages_while_hidden() {
    let mut window = Window::new(400, 300, false).unwrap();
    window.present(&[0xff; 16], 4, 4, "Test").unwrap();
    unsafe {
        assert_eq!(IsWindowVisible(window.hwnd), 0);
        // Post only to this hidden handle. No system input simulation.
        assert_ne!(
            PostMessageW(window.hwnd, WM_KEYDOWN, VK_LEFT as usize, 0),
            0
        );
        SendMessageW(window.hwnd, WM_PAINT, 0, 0);
    }
    let mut left = false;
    assert!(
        window
            .poll(|ev| left |= matches!(ev, Input::Arrow(1)))
            .unwrap()
            .is_some()
    );
    assert!(left);
    assert_eq!(unsafe { IsWindowVisible(window.hwnd) }, 0);
}
