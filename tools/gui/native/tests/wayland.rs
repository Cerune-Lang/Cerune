#![cfg(target_os = "linux")]
// A private Wayland server receives only the buffers of the child we launch.
// The test never connects to a desktop or sends system input.
use std::{
    fs::{self, File},
    io::{BufReader, Write},
    os::{
        fd::AsFd,
        unix::{fs::FileExt, net::UnixListener},
    },
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};
use wayland_protocols::xdg::shell::server::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    },
};
use xkbcommon::xkb;

struct Image {
    file: Arc<File>,
    width: i32,
    height: i32,
}
#[derive(Default)]
struct Server {
    surface: Option<wl_surface::WlSurface>,
    shell: Option<xdg_surface::XdgSurface>,
    top: Option<xdg_toplevel::XdgToplevel>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pending: Option<wl_buffer::WlBuffer>,
    ack: u32,
    sent: bool,
    expected: Vec<u8>,
    matched: bool,
    pong: bool,
    cursor: bool,
}

macro_rules! global {
    ($ty:ty, $obj:ident, $on_bind:block) => {
        impl GlobalDispatch<$ty, ()> for Server {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                id: New<$ty>,
                _: &(),
                init: &mut DataInit<'_, Self>,
            ) {
                let $obj = init.init(id, ());
                $on_bind
            }
        }
    };
}
global!(wl_compositor::WlCompositor, _compositor, {});
global!(wl_shm::WlShm, shm, {
    shm.format(wl_shm::Format::Argb8888);
    shm.format(wl_shm::Format::Xrgb8888);
});
global!(xdg_wm_base::XdgWmBase, wm, {
    wm.ping(10);
});
global!(wl_seat::WlSeat, seat, {
    seat.capabilities(wl_seat::Capability::Pointer | wl_seat::Capability::Keyboard);
});

macro_rules! requests {
    ($ty:ty, $data:ty, |$s:ident,$obj:ident,$req:ident,$userdata:ident,$init:ident| $body:block) => {
        impl Dispatch<$ty,$data> for Server {
            fn request($s:&mut Self,_:&Client,$obj:&$ty,$req:<$ty as Resource>::Request,$userdata:&$data,_:&DisplayHandle,$init:&mut DataInit<'_,Self>) $body
        }
    };
}
requests!(wl_compositor::WlCompositor, (), |_s, _o, r, _d, init| {
    if let wl_compositor::Request::CreateSurface { id } = r {
        init.init(id, ());
    }
});
requests!(wl_shm::WlShm, (), |_s, _o, r, _d, init| {
    if let wl_shm::Request::CreatePool { id, fd, .. } = r {
        init.init(id, Arc::new(File::from(fd)));
    }
});
requests!(
    wl_shm_pool::WlShmPool,
    Arc<File>,
    |_s, _o, r, file, init| {
        if let wl_shm_pool::Request::CreateBuffer {
            id,
            offset,
            width,
            height,
            stride,
            ..
        } = r
        {
            assert_eq!((offset, stride), (0, width * 4));
            init.init(
                id,
                Image {
                    file: file.clone(),
                    width,
                    height,
                },
            );
        }
    }
);
requests!(wl_buffer::WlBuffer, Image, |_s, _o, _r, _d, _i| {});
requests!(xdg_wm_base::XdgWmBase, (), |s, _o, r, _d, init| {
    match r {
        xdg_wm_base::Request::GetXdgSurface { id, surface } => {
            s.surface = Some(surface);
            s.shell = Some(init.init(id, ()));
        }
        xdg_wm_base::Request::Pong { serial: 10 } => s.pong = true,
        _ => {}
    }
});
requests!(xdg_surface::XdgSurface, (), |s, _o, r, _d, init| {
    match r {
        xdg_surface::Request::GetToplevel { id } => s.top = Some(init.init(id, ())),
        xdg_surface::Request::AckConfigure { serial } => s.ack = serial,
        _ => {}
    }
});
requests!(xdg_toplevel::XdgToplevel, (), |_s, _o, _r, _d, _i| {});
requests!(wl_keyboard::WlKeyboard, (), |_s, _o, _r, _d, _i| {});
requests!(wl_pointer::WlPointer, (), |s, _o, r, _d, _i| {
    if let wl_pointer::Request::SetCursor {
        surface: Some(_),
        serial: 12,
        ..
    } = r
    {
        s.cursor = true;
    }
});
requests!(wl_seat::WlSeat, (), |s, _o, r, _d, init| {
    match r {
        wl_seat::Request::GetPointer { id } => s.pointer = Some(init.init(id, ())),
        wl_seat::Request::GetKeyboard { id } => {
            let keyboard = init.init(id, ());
            let ctx = xkb::Context::new(xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
            let map = xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, 0).unwrap();
            let text = map.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
            let mut file = tempfile::tempfile().unwrap();
            file.write_all(text.as_bytes()).unwrap();
            file.write_all(&[0]).unwrap();
            keyboard.keymap(
                wl_keyboard::KeymapFormat::XkbV1,
                file.as_fd(),
                text.len() as u32 + 1,
            );
            s.keyboard = Some(keyboard);
        }
        _ => {}
    }
});

requests!(wl_surface::WlSurface, (), |s, surface, r, _d, _i| {
    if s.surface.as_ref() != Some(surface) {
        return;
    }
    let top = s.top.as_ref().unwrap();
    let shell = s.shell.as_ref().unwrap();
    match r {
        wl_surface::Request::Attach { buffer, .. } => s.pending = buffer,
        wl_surface::Request::Commit if s.ack == 0 => {
            assert!(s.pending.is_none());
            top.configure(0, 0, vec![]);
            shell.configure(11);
        }
        wl_surface::Request::Commit => {
            let buffer = s.pending.take().unwrap();
            let image = buffer.data::<Image>().unwrap();
            if s.ack == 11 {
                assert_eq!((image.width, image.height), (320, 350));
                top.configure(400, 380, vec![]);
                shell.configure(15);
            } else {
                assert_eq!(s.ack, 15);
                assert_eq!((image.width, image.height), (400, 380));
                if !s.sent {
                    let p = s.pointer.as_ref().unwrap();
                    p.enter(12, surface, 70., 102.);
                    p.button(13, 1, 0x110, wl_pointer::ButtonState::Pressed);
                    p.button(14, 2, 0x110, wl_pointer::ButtonState::Released);
                    p.frame();
                    let k = s.keyboard.as_ref().unwrap();
                    k.enter(16, surface, vec![]);
                    k.modifiers(17, 0, 0, 0, 0);
                    k.key(18, 3, 28, wl_keyboard::KeyState::Pressed);
                    k.key(19, 4, 28, wl_keyboard::KeyState::Released);
                    s.sent = true;
                } else {
                    let mut pixels = vec![0u32; 400 * 380];
                    image
                        .file
                        .read_exact_at(bytemuck::cast_slice_mut(&mut pixels), 0)
                        .unwrap();
                    if pixels
                        .iter()
                        .flat_map(|v| [(v >> 16) as u8, (v >> 8) as u8, *v as u8])
                        .eq(s.expected.iter().copied())
                    {
                        s.matched = true;
                        top.close();
                    }
                }
            }
            buffer.release();
        }
        _ => {}
    }
});

#[test]
fn counter_window_matches_replay() {
    let Some(compiler) = std::env::var_os("CERUNE") else {
        return;
    };
    let font = std::env::var_os("CERUNE_GUI_TEST_FONT").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let socket = dir.join("test-display");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut display = Display::<Server>::new().unwrap();
    let mut handle = display.handle();
    handle.create_global::<Server, wl_compositor::WlCompositor, _>(4, ());
    handle.create_global::<Server, wl_shm::WlShm, _>(1, ());
    handle.create_global::<Server, wl_seat::WlSeat, _>(5, ());
    handle.create_global::<Server, xdg_wm_base::XdgWmBase, _>(1, ());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune-gui"));
    cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
        .env_remove("WAYLAND_SOCKET")
        .env_remove("DISPLAY")
        .env("WAYLAND_DISPLAY", &socket)
        .env("XDG_RUNTIME_DIR", dir)
        .arg("--font")
        .arg(font)
        .arg("--program")
        .arg(compiler);
    let run = ["--", "run", "examples/gui/counter.ceru"];
    let script = dir.join("steps");
    fs::write(&script, "click 1\nenter\nexpect 2\nsave two\n").unwrap();
    let out = dir.join("out");
    let result = Command::new(cmd.get_program())
        .current_dir(cmd.get_current_dir().unwrap())
        .args(cmd.get_args())
        .args(["--size", "400x380", "--replay"])
        .arg(script)
        .arg("--out")
        .arg(&out)
        .args(run)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut reader = png::Decoder::new(BufReader::new(File::open(out.join("two.png")).unwrap()))
        .read_info()
        .unwrap();
    let mut server = Server {
        expected: vec![0; 400 * 380 * 3],
        ..Server::default()
    };
    reader.next_frame(&mut server.expected).unwrap();
    let mut child = cmd
        .args(["--size", "320x350", "--display", "wayland", "--observe"])
        .args(run)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            break;
        }
        if let Ok((stream, _)) = listener.accept() {
            handle.insert_client(stream, Arc::new(())).unwrap();
        }
        display.dispatch_clients(&mut server).unwrap();
        display.flush_clients().unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    let result = child.wait_with_output().unwrap();
    let trace = String::from_utf8_lossy(&result.stderr);
    assert!(
        result.status.success() && server.pong && server.cursor && server.matched,
        "{trace}"
    );
    assert_eq!(trace.matches("event A target 1").count(), 2, "{trace}");
    assert_eq!(trace.matches("event R target 0").count(), 1, "{trace}");
}
