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
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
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

// Windows sends pointer positions in client pixels. Cerune uses 96 units per inch
// so one replay describes the same layout at each monitor scale.
struct MonitorContext(DPI_AWARENESS_CONTEXT);
impl MonitorContext {
    fn enter() -> Result<Self> {
        let old =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if old.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Self(old))
    }
}
impl Drop for MonitorContext {
    fn drop(&mut self) {
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

fn client(hwnd: HWND) -> Result<(i32, i32)> {
    let mut r = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut r) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok((r.right, r.bottom))
}

fn units(pixels: i32, dpi: u32) -> i32 {
    if pixels <= 0 {
        return 0;
    }
    let dpi = i64::from(dpi.max(1));
    ((i64::from(pixels) * 96 + dpi / 2) / dpi).clamp(1, 8192) as i32
}

fn coordinate(value: i32, size: i32, dpi: u32) -> i32 {
    if size <= 0 {
        return -1;
    }
    // Match the center of the destination pixel sampled by StretchDIBits.
    // Round negative positions down too: a release outside must stay outside.
    ((2 * i64::from(value) + 1) * i64::from(units(size, dpi))).div_euclid(2 * i64::from(size))
        as i32
}

// WM_PAINT can arrive during a modal resize loop. Keep a copy owned by the window.
#[derive(Default)]
struct Image {
    w: i32,
    h: i32,
    pixels: Vec<u32>,
}
impl Image {
    // Only call with the window's paint DC or our private memory DC.
    unsafe fn paint(&self, dc: HDC, width: i32, height: i32) {
        unsafe {
            let Image { w, h, pixels } = self;
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchDIBits(
                dc,
                0,
                0,
                width,
                height,
                0,
                0,
                *w,
                *h,
                pixels.as_ptr().cast(),
                &bitmap(*w, *h),
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}
// DispatchMessage and synchronous sends both arrive here, including committed IME text.
#[derive(Default)]
struct State {
    image: RefCell<Image>,
    dpi: Cell<u32>,
    events: RefCell<VecDeque<Input>>,
    high: Cell<Option<u16>>,
    captured: Cell<bool>,
    tracking: Cell<bool>,
    composing: Cell<bool>,
    closed: Cell<bool>,
}
impl State {
    fn push(&self, input: Input) {
        input.enqueue(&mut self.events.borrow_mut());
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
            self.push(Input::Cancel);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
        let Some(state) = ptr.as_ref() else {
            return DefWindowProcW(hwnd, msg, wp, lp);
        };
        let pointer = || {
            let (w, h) = client(hwnd).unwrap_or_default();
            let dpi = state.dpi.get();
            (
                coordinate(lp as i16 as i32, w, dpi),
                coordinate((lp >> 16) as i16 as i32, h, dpi),
            )
        };
        match msg {
            WM_DPICHANGED => {
                let dpi = (wp & 0xffff) as u32;
                if dpi != 0 && lp != 0 {
                    // Windows supplies this rectangle for the duration of WM_DPICHANGED.
                    let r = *(lp as *const RECT);
                    state.dpi.set(dpi);
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right.saturating_sub(r.left),
                        r.bottom.saturating_sub(r.top),
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let image = state.image.borrow();
                if image.w > 0
                    && let Ok((width, height)) = client(hwnd)
                {
                    image.paint(dc, width, height);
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
                if state.captured.replace(false) && GetCapture() == hwnd {
                    ReleaseCapture();
                }
                state.push(Input::Blur);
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
                let shift = GetKeyState(VK_SHIFT as i32) < 0;
                if GetKeyState(VK_CONTROL as i32) < 0
                    && GetKeyState(VK_MENU as i32) >= 0
                    && let Some(input) = char::from_u32(wp as u32).and_then(Input::shortcut)
                {
                    state.push(input);
                    return 0;
                }
                match wp as u16 {
                    VK_ESCAPE => {
                        state.push(Input::Escape);
                        if state.captured.replace(false) && GetCapture() == hwnd {
                            ReleaseCapture();
                        }
                    }
                    VK_TAB => state.push(Input::Tab(shift)),
                    VK_RETURN => state.push(Input::Enter),
                    VK_HOME => state.push(Input::Home.with_shift(shift)),
                    VK_END => state.push(Input::End.with_shift(shift)),
                    VK_DELETE => state.push(Input::Delete),
                    VK_PRIOR => state.push(Input::Page(true)),
                    VK_NEXT => state.push(Input::Page(false)),
                    VK_BACK => state.push(Input::Back),
                    VK_LEFT..=VK_DOWN => {
                        state.push(Input::Arrow(wp as i32 - VK_LEFT as i32 + 1).with_shift(shift))
                    }
                    _ => {}
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                state.captured.set(true);
                let (x, y) = pointer();
                state.push(Input::Down(x, y));
                0
            }
            WM_LBUTTONUP if state.captured.replace(false) => {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                let (x, y) = pointer();
                state.push(Input::Up(x, y));
                0
            }
            WM_CAPTURECHANGED => {
                state.cancel_drag();
                0
            }
            0x02a3 => {
                // WM_MOUSELEAVE
                state.tracking.set(false);
                state.push(Input::Leave);
                0
            }
            WM_MOUSEMOVE => {
                if !state.captured.get() && !state.tracking.get() {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    state.tracking.set(TrackMouseEvent(&mut track) != 0);
                }
                let (x, y) = pointer();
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
            let _monitor = MonitorContext::enter()?;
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
            let window = Self { hwnd, state };
            let dpi = GetDpiForWindow(hwnd);
            if dpi == 0 {
                return Err("missing window DPI".into());
            }
            window.state.dpi.set(dpi);
            let mut r = RECT {
                left: 0,
                top: 0,
                right: (w * dpi as i32 + 48) / 96,
                bottom: (h * dpi as i32 + 48) / 96,
            };
            if AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi) == 0
                || SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                ) == 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
            if show {
                ShowWindow(hwnd, SW_SHOW);
            }
            Ok(window)
        }
    }
    pub fn dpi(&self) -> u32 {
        self.state.dpi.get()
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
            let _monitor = MonitorContext::enter()?;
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
            let (w, h) = client(self.hwnd)?;
            let dpi = self.state.dpi.get();
            Ok(Some((units(w, dpi), units(h, dpi))))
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
            if matches!(input, Input::Blur) {
                return;
            }
            assert!(matches!(input, Input::Char('語')));
            count += 1;
        })
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(unsafe { IsWindowVisible(window.hwnd) }, 0);
}

#[test]
fn monitor_ratios_keep_the_edges_and_outside_releases() {
    for dpi in [96, 120, 144, 192, 288] {
        let side = 320 * dpi as i32 / 96;
        assert_eq!(units(side, dpi), 320);
        assert_eq!(coordinate(side / 2, side, dpi), 160);
        assert_eq!(coordinate(-1, side, dpi), -1);
        assert_eq!(coordinate(side - 1, side, dpi), 319);
        assert_eq!(coordinate(side, side, dpi), 320);
    }
    assert_eq!(units(0, 144), 0);
    assert_eq!(units(1, 288), 1);
    assert_eq!(units(65535, 96), 8192);
}

#[test]
fn hidden_window_recomputes_pointer_and_layout_after_dpi_change() {
    unsafe {
        let before = GetThreadDpiAwarenessContext();
        let mut window = Window::new(480, 360, false).unwrap();
        assert_eq!(window.poll(|_| {}).unwrap(), Some((480, 360)));
        assert_ne!(
            AreDpiAwarenessContextsEqual(before, GetThreadDpiAwarenessContext()),
            0
        );
        let _scope = MonitorContext::enter().unwrap();
        let mut r = RECT::default();
        assert_ne!(GetWindowRect(window.hwnd, &mut r), 0);
        for dpi in [120, 144, 192, 96] {
            SendMessageW(
                window.hwnd,
                WM_DPICHANGED,
                dpi | (dpi << 16),
                &r as *const _ as isize,
            );
            let (w, h) = client(window.hwnd).unwrap();
            let (width, height) = (units(w, dpi as u32), units(h, dpi as u32));
            // Simulate a pending drag entirely in this test window; never capture the pointer.
            window.state.captured.set(true);
            SendMessageW(
                window.hwnd,
                WM_MOUSEMOVE,
                0,
                ((w - 1) | ((h - 1) << 16)) as isize,
            );
            window.state.captured.set(false);
            let mut corner = None;
            assert_eq!(
                window
                    .poll(|input| if let Input::Move(x, y) = input {
                        corner = Some((x, y))
                    })
                    .unwrap(),
                Some((width, height))
            );
            assert_eq!(corner, Some((width - 1, height - 1)));
            assert_eq!(IsWindowVisible(window.hwnd), 0);
        }
    }
}

#[test]
fn each_display_pixel_points_back_to_its_painted_cell() {
    // Use the same private memory surface as glyph construction. Each cell has a unique color.
    let surface = Masks::new().unwrap();
    let image = Image {
        w: 32,
        h: 20,
        pixels: (1..=640).collect(),
    };
    for dpi in [96, 120, 144, 192, 288] {
        let (w, h) = (image.w * dpi as i32 / 96, image.h * dpi as i32 / 96);
        unsafe {
            image.paint(surface.dc, w, h);
            GdiFlush();
            for y in 0..h {
                for x in 0..w {
                    let idx = coordinate(x, w, dpi) + image.w * coordinate(y, h, dpi);
                    let color = *surface.pixels.as_ptr().add(y as usize * SIDE + x as usize);
                    assert_eq!(
                        color & 0xffffff,
                        image.pixels[idx as usize],
                        "{dpi} dpi at {x},{y}"
                    );
                }
            }
        }
    }
}

#[test]
fn fractional_widths_after_resize() {
    let surface = Masks::new().unwrap();
    unsafe {
        for dpi in [120, 144, 168, 192] {
            for width in 1..=512 {
                let w = units(width, dpi);
                let image = Image {
                    w,
                    h: 1,
                    pixels: (1..=w as u32).collect(),
                };
                image.paint(surface.dc, width, 1);
                GdiFlush();
                for x in 0..width {
                    let color = *surface.pixels.as_ptr().add(x as usize) & 0xffffff;
                    assert_eq!(
                        color as i32 - 1,
                        coordinate(x, width, dpi),
                        "{dpi} dpi, width {width}, {w}, x={x}"
                    );
                }
            }
        }
    }
}
