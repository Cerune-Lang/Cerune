//! X11 core protocol. A server-side pixmap can repaint exposed areas without
//! asking the Cerune program for another frame.
use crate::Result;
use cerune_gui::Input;
use x11rb::{
    connection::Connection,
    protocol::{Event, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};
use xkbcommon::xkb::Keysym;

x11rb::atom_manager! {
    Atoms: AtomsCookie { WM_PROTOCOLS, WM_DELETE_WINDOW, _NET_WM_NAME, UTF8_STRING, }
}

struct Keys {
    first: u8,
    map: GetKeyboardMappingReply,
}
impl Keys {
    fn load(conn: &RustConnection) -> Result<Self> {
        let first = conn.setup().min_keycode;
        let count = conn
            .setup()
            .max_keycode
            .checked_sub(first)
            .and_then(|n| n.checked_add(1))
            .ok_or("invalid X11 keycode range")?;
        let map = conn.get_keyboard_mapping(first, count)?.reply()?;
        if map.keysyms_per_keycode == 0 {
            return Err("empty X11 keymap".into());
        }
        Ok(Self { first, map })
    }
    fn input(&self, detail: u8, state: KeyButMask) -> Option<Input> {
        if state.intersects(KeyButMask::MOD1 | KeyButMask::MOD4 | KeyButMask::MOD5) {
            return None;
        }
        let width = usize::from(self.map.keysyms_per_keycode);
        let start = usize::from(detail.checked_sub(self.first)?) * width;
        let row = self.map.keysyms.get(start..start + width)?;
        let shift = state.contains(KeyButMask::SHIFT);
        let lower = Keysym::new(row[0]);
        let mut key = if shift {
            row.get(1)
                .copied()
                .filter(|&v| v != 0)
                .map(Keysym::new)
                .unwrap_or(lower)
        } else {
            lower
        };
        if let Some(c) = key.key_char().filter(char::is_ascii_alphabetic) {
            key = Keysym::from_char(if shift ^ state.contains(KeyButMask::LOCK) {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            });
        }
        super::key_input(key, shift, state.contains(KeyButMask::CONTROL))
    }
}

pub struct Window {
    conn: RustConnection,
    id: u32,
    gc: u32,
    atoms: Atoms,
    title: String,
    keys: Keys,
    size: (i32, i32),
    image: Option<(Pixmap, u16, u16)>,
    dragging: bool,
}
impl Window {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        let (conn, index) = x11rb::connect(None)?;
        let setup = conn.setup();
        let screen = &setup.roots[index];
        let visual = screen
            .allowed_depths
            .iter()
            .flat_map(|d| &d.visuals)
            .find(|v| v.visual_id == screen.root_visual)
            .ok_or("missing X11 visual")?;
        let order = if cfg!(target_endian = "little") {
            ImageOrder::LSB_FIRST
        } else {
            ImageOrder::MSB_FIRST
        };
        if screen.root_depth != 24
            || visual.class != VisualClass::TRUE_COLOR
            || (visual.red_mask, visual.green_mask, visual.blue_mask) != (0xff0000, 0xff00, 0xff)
            || setup.image_byte_order != order
            || !setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == 24 && f.bits_per_pixel == 32)
        {
            return Err(
                "X11 requires native byte order and 24-bit TrueColor in 32-bit pixels".into(),
            );
        }
        let id = conn.generate_id()?;
        let gc = conn.generate_id()?;
        let atoms = Atoms::new(&conn)?.reply()?;
        let keys = Keys::load(&conn)?;
        let mask = EventMask::EXPOSURE
            | EventMask::STRUCTURE_NOTIFY
            | EventMask::FOCUS_CHANGE
            | EventMask::KEY_PRESS
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::LEAVE_WINDOW
            | EventMask::POINTER_MOTION;
        conn.create_window(
            24,
            id,
            screen.root,
            0,
            0,
            w as u16,
            h as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new()
                .event_mask(mask)
                .background_pixel(screen.white_pixel),
        )?
        .check()?;
        conn.change_property32(
            PropMode::REPLACE,
            id,
            atoms.WM_PROTOCOLS,
            AtomEnum::ATOM,
            &[atoms.WM_DELETE_WINDOW],
        )?;
        conn.change_property8(
            PropMode::REPLACE,
            id,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"cerune-gui\0Cerune\0",
        )?;
        conn.create_gc(gc, id, &CreateGCAux::new().graphics_exposures(0))?;
        conn.map_window(id)?.check()?;
        Ok(Self {
            conn,
            id,
            gc,
            atoms,
            title: String::new(),
            keys,
            size: (w, h),
            image: None,
            dragging: false,
        })
    }

    fn show(&self) -> Result<()> {
        if let Some((pixmap, w, h)) = self.image {
            self.conn
                .copy_area(pixmap, self.id, self.gc, 0, 0, 0, 0, w, h)?;
            self.conn.flush()?;
        }
        Ok(())
    }

    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, title: &str) -> Result<bool> {
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || pixels.len() != (w * h) as usize
        {
            return Err("invalid X11 image size".into());
        }
        let (w, h) = (w as u16, h as u16);
        let conn = &self.conn;
        let pixmap = match self.image {
            Some((id, width, height)) if (width, height) == (w, h) => id,
            old => {
                let id = conn.generate_id()?;
                conn.create_pixmap(24, id, self.id, w, h)?.check()?;
                if let Some((previous, ..)) = old {
                    conn.free_pixmap(previous)?;
                }
                self.image = Some((id, w, h));
                id
            }
        };
        if self.title != title {
            self.title = title.to_owned();
            let name: String = title
                .chars()
                .take(512)
                .filter(|c| !c.is_control())
                .collect();
            conn.change_property8(
                PropMode::REPLACE,
                self.id,
                self.atoms._NET_WM_NAME,
                self.atoms.UTF8_STRING,
                name.as_bytes(),
            )?;
        }
        // The core PutImage header occupies six 4-byte units. Keep whole scanlines.
        let rows = conn.setup().maximum_request_length.saturating_sub(6) / w;
        if rows == 0 {
            return Err("one scanline exceeds the X11 request limit".into());
        }
        let mut y = 0;
        for strip in pixels.chunks(usize::from(rows) * usize::from(w)) {
            let lines = (strip.len() / usize::from(w)) as u16;
            conn.put_image(
                ImageFormat::Z_PIXMAP,
                pixmap,
                self.gc,
                w,
                lines,
                0,
                y,
                0,
                24,
                bytemuck::cast_slice(strip),
            )?;
            y += lines as i16;
        }
        self.show()?;
        Ok(true)
    }

    pub fn poll(&mut self, mut push: impl FnMut(Input)) -> Result<Option<(i32, i32)>> {
        for _ in 0..128 {
            let Some(event) = self.conn.poll_for_event()? else {
                break;
            };
            match event {
                Event::Error(err) => return Err(format!("X11 request failed: {err:?}").into()),
                Event::DestroyNotify(e) if e.window == self.id => return Ok(None),
                Event::ClientMessage(e)
                    if e.window == self.id
                        && e.format == 32
                        && e.type_ == self.atoms.WM_PROTOCOLS
                        && e.data.as_data32()[0] == self.atoms.WM_DELETE_WINDOW =>
                {
                    return Ok(None);
                }
                Event::ConfigureNotify(e) if e.window == self.id => {
                    self.size = (
                        i32::from(e.width).clamp(1, 8192),
                        i32::from(e.height).clamp(1, 8192),
                    )
                }
                Event::Expose(e) if e.window == self.id && e.count == 0 => self.show()?,
                Event::MappingNotify(_) => self.keys = Keys::load(&self.conn)?,
                Event::FocusOut(e) if e.event == self.id && e.mode == NotifyMode::NORMAL => {
                    self.dragging = false;
                    push(Input::Blur);
                }
                Event::KeyPress(e) if e.event == self.id => {
                    if let Some(input) = self.keys.input(e.detail, e.state) {
                        push(input)
                    }
                }
                Event::ButtonPress(e) if e.event == self.id => match e.detail {
                    1 => {
                        self.dragging = true;
                        push(Input::Down(e.event_x.into(), e.event_y.into()));
                    }
                    4 => push(Input::Wheel(-40)),
                    5 => push(Input::Wheel(40)),
                    _ => {}
                },
                Event::LeaveNotify(e) if e.event == self.id => push(Input::Leave),
                Event::MotionNotify(e) if e.event == self.id => {
                    push(Input::Move(e.event_x.into(), e.event_y.into()))
                }
                Event::ButtonRelease(e) if e.event == self.id && e.detail == 1 && self.dragging => {
                    self.dragging = false;
                    push(Input::Up(e.event_x.into(), e.event_y.into()));
                }
                _ => {}
            }
        }
        Ok(Some(self.size))
    }
}

#[test]
fn basic_keymap_respects_shift_lock_and_shortcuts() {
    let keys = Keys {
        first: 38,
        map: GetKeyboardMappingReply {
            keysyms_per_keycode: 2,
            keysyms: vec![97, 65, 49, 33],
            ..Default::default()
        },
    };
    assert!(matches!(
        keys.input(38, KeyButMask::SHIFT),
        Some(Input::Char('A'))
    ));
    assert!(matches!(
        keys.input(38, KeyButMask::LOCK | KeyButMask::SHIFT),
        Some(Input::Char('a'))
    ));
    assert!(matches!(
        keys.input(39, KeyButMask::SHIFT),
        Some(Input::Char('!'))
    ));
    assert!(matches!(
        keys.input(38, KeyButMask::CONTROL),
        Some(Input::SelectAll)
    ));
    assert!(keys.input(39, KeyButMask::CONTROL).is_none());
    assert!(keys.input(37, KeyButMask::default()).is_none());
    assert!(keys.input(40, KeyButMask::default()).is_none());
}
