//! A layered window owns its pixels. No screen capture, input simulation or hooks.
use super::{Frame, Image, Player, Result, signal};
use std::{
    io::{self, BufRead, Read},
    ptr::null_mut,
    sync::mpsc,
    thread,
};
use windows_sys::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    w,
};

struct Surface(HWND);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_RBUTTONUP | WM_CLOSE => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(window, msg, w, l) },
    }
}

impl Surface {
    fn new() -> Result<Self> {
        // Created hidden. Only an explicit interactive run calls ShowWindow.
        unsafe {
            let class = WNDCLASSW {
                hInstance: GetModuleHandleW(null_mut()),
                lpfnWndProc: Some(procedure),
                lpszClassName: w!("CeruneSpriteWindow"),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(io::Error::last_os_error().into());
            }
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("Cerune sprite"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                class.hInstance,
                null_mut(),
            );
            if window.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            Ok(Self(window))
        }
    }

    fn paint(&self, image: &Image, point: POINT) -> Result<()> {
        let size = SIZE {
            cx: image.width as i32,
            cy: image.height as i32,
        };
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size.cx;
        info.bmiHeader.biHeight = -size.cy;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // The private top-down DIB has one BGRA word per decoded pixel.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                return Err("sprite bitmap allocation failed".into());
            }
            let old = SelectObject(dc, bitmap);
            if old.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return Err("cannot select sprite bitmap".into());
            }
            let pixels = std::slice::from_raw_parts_mut(
                bits.cast::<u8>(),
                (image.width * image.height * 4) as usize,
            );
            for (dst, src) in pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(image.rgba.as_chunks::<4>().0)
            {
                let a = src[3];
                for c in 0..3 {
                    dst[c] = ((u16::from(src[2 - c]) * u16::from(a) + 127) / 255) as u8;
                }
                dst[3] = a;
            }
            let ok = UpdateLayeredWindow(
                self.0,
                null_mut(),
                &point,
                &size,
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
            let error = io::Error::last_os_error();
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            if ok == 0 {
                return Err(error.into());
            }
        }
        Ok(())
    }

    fn place(&self, p: &Player, frame: Frame, base: POINT) -> Result<()> {
        let img = &p.images[frame.slot];
        let mut work = RECT::default();
        if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let x = (base.x + frame.x).clamp(work.left, (work.right - img.width as i32).max(work.left));
        let y = (base.y + frame.y).clamp(work.top, (work.bottom - img.height as i32).max(work.top));
        self.paint(img, POINT { x, y })
    }
}

pub fn show(p: &mut Player, signals: bool) -> Result<()> {
    let mut frame = p.step("start")?;
    let window = Surface::new()?;
    let mut work = RECT::default();
    if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let mut base = POINT {
        x: work.right - 510,
        y: work.bottom - 405,
    };
    window.place(p, frame, base)?;
    // Optional input consists of numeric signals only, read from the launching pipe.
    let (send, recv) = mpsc::sync_channel(16);
    if signals {
        thread::spawn(move || {
            let mut input = io::stdin().lock();
            loop {
                let mut line = String::new();
                if input.by_ref().take(20).read_line(&mut line).is_err() || !line.ends_with('\n') {
                    break;
                }
                let value = line.trim_end();
                if !signal(value) || send.send(value.to_owned()).is_err() {
                    break;
                }
            }
        });
    }
    unsafe {
        if SetTimer(window.0, 1, 33, None) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        if SetWindowPos(
            window.0,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        ) == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        ShowWindow(window.0, SW_SHOWNOACTIVATE);
        let mut m = MSG::default();
        loop {
            match GetMessageW(&mut m, null_mut(), 0, 0) {
                -1 => return Err(io::Error::last_os_error().into()),
                0 => break,
                _ => (),
            }
            let next = match m.message {
                WM_TIMER if m.hwnd == window.0 && m.wParam == 1 => {
                    let event = recv.try_recv().ok();
                    p.step(event.as_deref().unwrap_or("tick"))?
                }
                WM_LBUTTONDOWN if m.hwnd == window.0 => {
                    let pressed = p.step("hold")?;
                    window.place(p, pressed, base)?;
                    let mut before = RECT::default();
                    if GetWindowRect(window.0, &mut before) == 0 {
                        return Err(io::Error::last_os_error().into());
                    }
                    // Windows runs its own modal drag loop. It dispatches timer
                    // messages to the window procedure without advancing the program.
                    let point = (m.pt.x as u16 as isize) | ((m.pt.y as u16 as isize) << 16);
                    DefWindowProcW(window.0, WM_NCLBUTTONDOWN, HTCAPTION as usize, point);
                    let mut after = RECT::default();
                    if GetWindowRect(window.0, &mut after) == 0 {
                        return Err(io::Error::last_os_error().into());
                    }
                    base = POINT {
                        x: after.left - pressed.x,
                        y: after.top - pressed.y,
                    };
                    let released = p.step("release")?;
                    if before.left == after.left && before.top == after.top {
                        p.step("tap")?
                    } else {
                        released
                    }
                }
                _ => {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                    continue;
                }
            };
            if frame != next || m.message == WM_LBUTTONDOWN {
                window.place(p, next, base)?;
            }
            frame = next;
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn layered_alpha_is_applied_without_showing_the_window() {
    let target = Surface::new().unwrap();
    let image = Image {
        width: 2,
        height: 1,
        rgba: vec![20, 128, 255, 128, 255, 255, 255, 0],
    };
    target.paint(&image, POINT { x: 0, y: 0 }).unwrap();
    assert_eq!(unsafe { IsWindowVisible(target.0) }, 0);
}
