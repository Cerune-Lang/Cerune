//! Only this adapter knows about HWNDs and Windows fonts. No screen readback.
use crate::Result;
use cerune_gui::{
    Input,
    raster::{Fonts, Glyph},
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    mem::zeroed,
    ptr::{null, null_mut},
    sync::OnceLock,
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
// DispatchMessage and synchronous sends both arrive here, including committed IME text.
#[derive(Default)]
struct State {
    image: RefCell<Image>,
    events: RefCell<VecDeque<Input>>,
    high: Cell<Option<u16>>,
    captured: Cell<bool>,
    composing: Cell<bool>,
    closed: Cell<bool>,
}
impl State {
    fn push(&self, input: Input) {
        let mut events = self.events.borrow_mut();
        if matches!(input, Input::Move(..)) && matches!(events.back(), Some(Input::Move(..))) {
            events.pop_back();
        }
        if events.len() < 255 || matches!(input, Input::Up(..)) && events.len() < 256 {
            events.push_back(input);
        }
    }
    fn text(&self, u: u16) {
        if (0xd800..=0xdbff).contains(&u) {
            self.high.set(Some(u));
        } else {
            for c in char::decode_utf16(self.high.take().into_iter().chain([u])).flatten() {
                if c == ' ' {
                    self.push(Input::Space);
                } else if !c.is_control() {
                    self.push(Input::Char(c));
                }
            }
        }
    }
    fn cancel_drag(&self) {
        if self.captured.replace(false) {
            self.push(Input::Up(-1, -1));
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
        let Some(state) = ptr.as_ref() else {
            return DefWindowProcW(hwnd, msg, wp, lp);
        };
        let x = lp as i16 as i32;
        let y = (lp >> 16) as i16 as i32;
        match msg {
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let image = state.image.borrow();
                if image.w > 0 {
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
            WM_NCDESTROY => {
                state.closed.set(true);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_KILLFOCUS => {
                state.high.set(None);
                state.composing.set(false);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION => {
                state.composing.set(msg == WM_IME_STARTCOMPOSITION);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_CHAR => {
                state.text(wp as u16);
                0
            }
            WM_KEYDOWN if !state.composing.get() => {
                match wp as u16 {
                    VK_TAB => state.push(Input::Tab(GetKeyState(VK_SHIFT as i32) < 0)),
                    VK_RETURN => state.push(Input::Enter),
                    VK_HOME => state.push(Input::Home),
                    VK_END => state.push(Input::End),
                    VK_DELETE => state.push(Input::Delete),
                    VK_PRIOR => state.push(Input::Page(true)),
                    VK_NEXT => state.push(Input::Page(false)),
                    VK_BACK => state.push(Input::Back),
                    VK_LEFT..=VK_DOWN => state.push(Input::Arrow(wp as i32 - VK_LEFT as i32 + 1)),
                    _ => {}
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                state.captured.set(true);
                state.push(Input::Down(x, y));
                0
            }
            WM_LBUTTONUP if state.captured.replace(false) => {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                state.push(Input::Up(x, y));
                0
            }
            WM_CAPTURECHANGED => {
                state.cancel_drag();
                0
            }
            WM_MOUSEMOVE if state.captured.get() => {
                state.push(Input::Move(x, y));
                0
            }
            WM_MOUSEWHEEL => {
                state.push(Input::Wheel(-((wp >> 16) as i16 as i32) / 2));
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

pub struct Window {
    hwnd: HWND,
    state: Box<State>,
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
            static CLASS: OnceLock<std::io::Result<u16>> = OnceLock::new();
            if let Err(e) = CLASS.get_or_init(|| {
                let atom = RegisterClassW(&wc);
                if atom == 0 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(atom)
                }
            }) {
                return Err(e.to_string().into());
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
            let state = Box::<State>::default();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&*state) as *const State as isize);
            if show {
                ShowWindow(hwnd, SW_SHOW);
            }
            Ok(Self { hwnd, state })
        }
    }
    pub fn composing(&self) -> bool {
        self.state.composing.get()
    }
    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, title: &str) -> Result<bool> {
        if self.state.closed.get() {
            return Ok(true);
        }
        {
            if !(1..=8192).contains(&w)
                || !(1..=8192).contains(&h)
                || pixels.len() != (w * h) as usize
            {
                return Err("invalid Windows image size".into());
            }
            let mut image = self.state.image.borrow_mut();
            image.w = w;
            image.h = h;
            image.pixels.clear();
            image.pixels.extend_from_slice(pixels);
        }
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
                if self.state.closed.get()
                    || PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE) == 0
                {
                    break;
                }
                if msg.message == WM_QUIT {
                    PostQuitMessage(msg.wParam as i32);
                    return Ok(None);
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if self.state.closed.get() {
                return Ok(None);
            }
            while let Some(input) = { self.state.events.borrow_mut().pop_front() } {
                push(input);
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
            if self.state.closed.get() {
                return;
            }
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
        }
    }
}

#[test]
fn private_window_handles_its_own_messages_while_hidden() {
    let mut window = Window::new(400, 300, false).unwrap();
    assert!(window.present(&[0xff; 15], 4, 4, "Bad length").is_err());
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

#[test]
fn two_hidden_windows_keep_their_input_and_close_independently() {
    let mut a = Window::new(320, 240, false).unwrap();
    let mut b = Window::new(320, 240, false).unwrap();
    unsafe {
        assert_eq!(IsWindowVisible(a.hwnd), 0);
        assert_eq!(IsWindowVisible(b.hwnd), 0);
        assert_ne!(PostMessageW(b.hwnd, WM_CHAR, '日' as usize, 0), 0);
        SendMessageW(a.hwnd, WM_CHAR, '月' as usize, 0);
        for unit in "🌙".encode_utf16() {
            SendMessageW(a.hwnd, WM_CHAR, unit as usize, 0);
        }
    }
    let mut first = String::new();
    a.poll(|input| {
        if let Input::Char(c) = input {
            first.push(c)
        }
    })
    .unwrap();
    assert_eq!(first, "月🌙");
    unsafe {
        SendMessageW(a.hwnd, WM_CLOSE, 0, 0);
    }
    assert!(a.poll(|_| panic!("closed window input")).unwrap().is_none());
    let mut second = String::new();
    let size = b
        .poll(|input| {
            if let Input::Char(c) = input {
                second.push(c)
            }
        })
        .unwrap();
    assert!(size.is_some());
    assert_eq!(second, "日");
    assert_eq!(unsafe { IsWindowVisible(b.hwnd) }, 0);
}

#[test]
fn focus_loss_discards_partial_utf16_and_ends_composition() {
    let mut window = Window::new(320, 240, false).unwrap();
    // Exercise our own handler, without creating a system input method session.
    window.state.composing.set(true);
    unsafe {
        SendMessageW(window.hwnd, WM_KEYDOWN, VK_RETURN as usize, 0);
        SendMessageW(window.hwnd, WM_CHAR, 0xd83c, 0);
        SendMessageW(window.hwnd, WM_KILLFOCUS, 0, 0);
        SendMessageW(window.hwnd, WM_CHAR, 0xdf19, 0);
        SendMessageW(window.hwnd, WM_CHAR, '語' as usize, 0);
    }
    assert!(!window.composing());
    let mut count = 0;
    window
        .poll(|input| {
            assert!(matches!(input, Input::Char('語')));
            count += 1;
        })
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(unsafe { IsWindowVisible(window.hwnd) }, 0);
}
