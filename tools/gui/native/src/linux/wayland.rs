//! One xdg-shell window. Only the compositor can release a submitted pixel buffer.
use crate::Result;
use cerune_gui::Input;
use std::{
    fs::File,
    io::ErrorKind,
    os::{fd::AsFd, unix::fs::FileExt},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
    backend::WaylandError,
    delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface,
    },
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use xkbcommon::xkb;

struct Slot {
    file: File,
    buffer: wl_buffer::WlBuffer,
    size: (i32, i32),
    busy: bool,
}

impl Slot {
    fn allocate(
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<State>,
        size: (i32, i32),
        index: usize,
    ) -> Result<Self> {
        let (w, h) = size;
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err("invalid Wayland buffer size".into());
        }
        let len = w * h * 4;
        let file = tempfile::tempfile()?;
        file.set_len(len as u64)?;
        let pool = shm.create_pool(file.as_fd(), len, qh, ());
        let buffer = pool.create_buffer(0, w, h, 4 * w, wl_shm::Format::Xrgb8888, qh, index);
        pool.destroy();
        Ok(Self {
            file,
            buffer,
            size,
            busy: false,
        })
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

// The pointer surface has one immutable ARGB image for the lifetime of the window.
struct Cursor {
    surface: wl_surface::WlSurface,
    buffer: wl_buffer::WlBuffer,
}
impl Cursor {
    fn new(
        compositor: &wl_compositor::WlCompositor,
        shm: &wl_shm::WlShm,
        q: &QueueHandle<State>,
    ) -> Result<Self> {
        let mut pixels = [0u32; 16 * 20];
        for y in 0..16 {
            for x in 0..=y * 2 / 3 {
                pixels[y * 16 + x] = if x == 0 || x == y * 2 / 3 || y == 15 {
                    0xff132d42
                } else {
                    0xffffffff
                };
            }
        }
        let file = tempfile::tempfile()?;
        file.write_all_at(bytemuck::cast_slice(&pixels), 0)?;
        let pool = shm.create_pool(file.as_fd(), 16 * 20 * 4, q, ());
        let buffer = pool.create_buffer(0, 16, 20, 64, wl_shm::Format::Argb8888, q, ());
        pool.destroy();
        let surface = compositor.create_surface(q, ());
        Ok(Self { surface, buffer })
    }
}
struct State {
    cursor: Cursor,
    slots: [Option<Slot>; 2],
    size: (i32, i32),
    proposed: Option<(i32, i32)>,
    configured: bool,
    closed: bool,
    error: Option<String>,
    points: Vec<Input>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    xy: (i32, i32),
    dragging: bool,
    keys: Option<xkb::State>,
}

pub struct Window {
    events: EventQueue<State>,
    state: State,
    shm: wl_shm::WlShm,
    surface: wl_surface::WlSurface,
    shell: xdg_surface::XdgSurface,
    top: xdg_toplevel::XdgToplevel,
    title: String,
}

// The socket may apply back pressure or have no new input yet.
fn nonblocking<T>(value: std::result::Result<T, WaylandError>) -> Result<()> {
    match value {
        Ok(_) => Ok(()),
        Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => Ok(()),
        Err(e) => Err(e.into()),
    }
}

impl Window {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        Self::connect(Connection::connect_to_env()?, w, h)
    }

    fn connect(connection: Connection, w: i32, h: i32) -> Result<Self> {
        let (globals, events) = registry_queue_init::<State>(&connection)?;
        let q = events.handle();
        let compositor: wl_compositor::WlCompositor = globals.bind(&q, 1..=4, ())?;
        let shm = globals.bind(&q, 1..=1, ())?;
        let wm: xdg_wm_base::XdgWmBase = globals.bind(&q, 1..=1, ())?;
        let _seat: Option<wl_seat::WlSeat> = globals.bind(&q, 1..=5, ()).ok(); // Headless compositors can omit input.
        let surface = compositor.create_surface(&q, ());
        let shell = wm.get_xdg_surface(&surface, &q, ());
        let top = shell.get_toplevel(&q, ());
        top.set_app_id("dev.cerune.gui".into());
        top.set_max_size(8192, 8192);
        surface.commit();
        nonblocking(events.flush())?;
        let state = State {
            cursor: Cursor::new(&compositor, &shm, &q)?,
            slots: [None, None],
            size: (w, h),
            proposed: None,
            configured: false,
            closed: false,
            error: None,
            points: Vec::new(),
            pointer: None,
            keyboard: None,
            xy: (0, 0),
            dragging: false,
            keys: None,
        };
        Ok(Self {
            events,
            state,
            shm,
            surface,
            shell,
            top,
            title: String::new(),
        })
    }
    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, title: &str) -> Result<bool> {
        if !self.state.configured {
            return Ok(false);
        }
        let Some((idx, slot)) = self
            .state
            .slots
            .iter_mut()
            .enumerate()
            .find(|(_, s)| s.as_ref().is_none_or(|s| !s.busy))
        else {
            return Ok(false);
        };
        if slot.as_ref().is_none_or(|s| s.size != (w, h)) {
            *slot = Some(Slot::allocate(
                &self.shm,
                &self.events.handle(),
                (w, h),
                idx,
            )?);
        }
        let slot = slot.as_mut().unwrap();
        if pixels.len() != (w * h) as usize {
            return Err("incorrect Wayland frame length".into());
        }
        slot.file.write_all_at(bytemuck::cast_slice(pixels), 0)?;
        if self.title != title {
            self.title = title.into();
            self.top.set_title(
                title
                    .chars()
                    .take(512)
                    .filter(|c| !c.is_control())
                    .collect(),
            );
        }
        self.surface.attach(Some(&slot.buffer), 0, 0);
        self.surface.damage(0, 0, w, h);
        self.surface.commit();
        slot.busy = true;
        nonblocking(self.events.flush())?;
        Ok(true)
    }
    pub fn poll(&mut self, mut push: impl FnMut(Input)) -> Result<Option<(i32, i32)>> {
        if let Some(guard) = self.events.prepare_read() {
            nonblocking(guard.read())?;
        }
        self.events.dispatch_pending(&mut self.state)?;
        if let Some(err) = self.state.error.take() {
            return Err(err.into());
        }
        nonblocking(self.events.flush())?;
        for input in self.state.points.drain(..) {
            push(input);
        }
        Ok((!self.state.closed).then_some(self.state.size))
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        self.top.destroy();
        self.shell.destroy();
        self.surface.destroy();
        let _ = self.events.flush();
    }
}

delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_surface::WlSurface);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_buffer::WlBuffer, usize> for State {
    fn event(
        s: &mut Self,
        buf: &wl_buffer::WlBuffer,
        ev: wl_buffer::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = ev
            && let Some(slot) = &mut s.slots[*index]
            && slot.buffer == *buf
        {
            slot.busy = false;
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        ev: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = ev {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        s: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        ev: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                let choose =
                    |value: i32, current| if value > 0 { value.min(8192) } else { current };
                s.proposed = Some((choose(width, s.size.0), choose(height, s.size.1)));
            }
            xdg_toplevel::Event::Close => s.closed = true,
            _ => {}
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        s: &mut Self,
        surface: &xdg_surface::XdgSurface,
        ev: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = ev {
            surface.ack_configure(serial);
            if let Some(size) = s.proposed.take() {
                s.size = size;
            }
            s.configured = true;
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        s: &mut Self,
        seat: &wl_seat::WlSeat,
        ev: wl_seat::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        use wayland_client::Proxy;
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = ev
        else {
            return;
        };
        if caps.contains(wl_seat::Capability::Keyboard) {
            s.keyboard.get_or_insert_with(|| seat.get_keyboard(q, ()));
        } else if let Some(old) = s.keyboard.take() {
            if old.version() >= 3 {
                old.release();
            }
            s.keys = None;
            s.dragging = false;
            s.points.push(Input::Blur);
        }
        if caps.contains(wl_seat::Capability::Pointer) {
            s.pointer.get_or_insert_with(|| seat.get_pointer(q, ()));
        } else if let Some(old) = s.pointer.take() {
            if old.version() >= 3 {
                old.release();
            }
            if s.dragging {
                s.points.push(Input::Cancel);
                s.dragging = false;
            }
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        s: &mut Self,
        pointer: &wl_pointer::WlPointer,
        ev: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if s.pointer.as_ref() != Some(pointer) {
            return;
        }
        use wl_pointer::{Axis, ButtonState, Event};
        if let Event::Enter { serial, .. } = &ev {
            let cursor = &s.cursor;
            pointer.set_cursor(*serial, Some(&cursor.surface), 0, 0);
            cursor.surface.attach(Some(&cursor.buffer), 0, 0);
            cursor.surface.damage(0, 0, 16, 20);
            cursor.surface.commit();
        }
        match ev {
            Event::Enter {
                surface_x,
                surface_y,
                ..
            }
            | Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                s.xy = (surface_x.floor() as i32, surface_y.floor() as i32);
                s.points.push(Input::Move(s.xy.0, s.xy.1));
            }
            Event::Leave { .. } => s.points.push(Input::Leave),
            Event::Button {
                button: 0x110,
                state: WEnum::Value(button),
                ..
            } => {
                let (x, y) = s.xy;
                match button {
                    ButtonState::Pressed => {
                        s.dragging = true;
                        s.points.push(Input::Down(x, y));
                    }
                    ButtonState::Released if s.dragging => {
                        s.dragging = false;
                        s.points.push(Input::Up(x, y));
                    }
                    _ => {}
                }
            }
            Event::Axis {
                axis: WEnum::Value(Axis::VerticalScroll),
                value,
                ..
            } => {
                s.points
                    .push(Input::Wheel(value.round().clamp(-8192., 8192.) as i32));
            }
            _ => {}
        }
    }
}

fn load_keys(file: File, size: u32) -> Result<xkb::State> {
    if !(2..=4_194_304).contains(&size) {
        return Err("invalid Wayland keymap length".into());
    }
    let mut data = vec![0; size as usize];
    file.read_exact_at(&mut data, 0)?;
    if data.pop() != Some(0) || data.contains(&0) {
        return Err("unterminated Wayland keymap".into());
    }
    let ctx =
        xkb::Context::new(xkb::CONTEXT_NO_DEFAULT_INCLUDES | xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
    let map = xkb::Keymap::new_from_string(
        &ctx,
        String::from_utf8(data)?,
        xkb::KEYMAP_FORMAT_TEXT_V1,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )
    .ok_or("invalid Wayland keymap")?;
    Ok(xkb::State::new(&map))
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        s: &mut Self,
        keyboard: &wl_keyboard::WlKeyboard,
        ev: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if s.keyboard.as_ref() != Some(keyboard) {
            return;
        }
        use wl_keyboard::{Event, KeyState, KeymapFormat};
        match ev {
            Event::Leave { .. } => {
                s.dragging = false;
                s.points.push(Input::Blur);
            }
            Event::Keymap {
                format: WEnum::Value(KeymapFormat::XkbV1),
                fd,
                size,
            } => match load_keys(fd.into(), size) {
                Ok(keys) => s.keys = Some(keys),
                Err(e) => s.error = Some(e.to_string()),
            },
            Event::Keymap { .. } => s.keys = None,
            Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(k) = &mut s.keys {
                    k.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
            }
            Event::Key {
                key,
                state: WEnum::Value(KeyState::Pressed),
                ..
            } => {
                if let Some(k) = &s.keys
                    && let Some(code) = key.checked_add(8)
                {
                    let key = xkb::Keycode::new(code);
                    let shift =
                        k.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE);
                    let ctrl = k.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
                    if !k.mod_name_is_active(xkb::MOD_NAME_ALT, xkb::STATE_MODS_EFFECTIVE)
                        && let Some(input) = super::key_input(k.key_get_one_sym(key), shift, ctrl)
                    {
                        s.points.push(input);
                    }
                }
            }
            _ => {}
        }
    }
}

#[test]
#[ignore = "requires the Weston headless backend"]
fn weston_releases_presented_buffers() -> Result<()> {
    use std::{
        os::unix::net::UnixStream,
        process::Command,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir()?;
    let socket = dir.path().join("test-weston");
    let mut server = Command::new("weston")
        .args([
            "--backend=headless-backend.so",
            "--no-config",
            "--renderer=pixman",
            "--idle-time=0",
            "--socket=test-weston",
            "--shell=kiosk-shell.so",
            "--width=400",
            "--height=380",
        ])
        .env_remove("WAYLAND_SOCKET")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env("XDG_RUNTIME_DIR", dir.path())
        .spawn()?;
    let result = (|| -> Result<()> {
        let start = Instant::now();
        while !socket.exists() {
            if start.elapsed() > Duration::from_secs(10) || server.try_wait()?.is_some() {
                return Err("Weston startup failed".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let connection = Connection::from_socket(UnixStream::connect(socket)?)?;
        let mut window = Window::connect(connection, 320, 350)?;
        let mut frames = 0;
        while let Some((w, h)) = window.poll(|_| {})? {
            if start.elapsed() > Duration::from_secs(20) {
                break;
            }
            if window.present(&vec![0x234567 + frames; (w * h) as usize], w, h, "Counter")? {
                frames += 1;
                // There are only two slots. The third presentation requires a release.
                if frames == 3 {
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err("Weston did not accept three frames".into())
    })();
    let _ = server.kill();
    server.wait()?;
    result
}
