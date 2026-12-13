#![cfg(target_os = "linux")]
mod common;
use std::{
    env,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use x11rb::{connection::Connection, protocol::xproto::*, rust_connection::RustConnection};

#[test]
#[ignore = "requires xvfb-run, Xvfb and xauth"]
fn counter_on_xvfb() {
    // Start the test process under a new Xvfb with its own Xauthority cookie.
    if env::var_os("CERUNE_XVFB_CHILD").is_none() {
        let status = Command::new("xvfb-run")
            .arg("-a")
            .arg(env::current_exe().unwrap())
            .args(["--ignored", "--exact", "counter_on_xvfb", "--nocapture"])
            .env_remove("DISPLAY")
            .env_remove("XAUTHORITY")
            .env("CERUNE_XVFB_CHILD", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    assert!(env::var("XAUTHORITY").unwrap().contains("xvfb-run."));
    let dir = tempfile::tempdir().unwrap();
    let (mut cmd, initial, expected) = common::counter(dir.path(), "x11");
    let (conn, index) = x11rb::connect(None).unwrap();
    let root = conn.setup().roots[index].root;
    assert!(
        conn.query_tree(root)
            .unwrap()
            .reply()
            .unwrap()
            .children
            .is_empty()
    );
    let mut child = cmd
        .env("DISPLAY", env::var_os("DISPLAY").unwrap())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let wait = || {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "Xvfb window timeout"
        );
        thread::sleep(Duration::from_millis(10));
    };
    let window = loop {
        let tree = conn.query_tree(root).unwrap().reply().unwrap();
        if let [id] = tree.children.as_slice() {
            let attrs = conn.get_window_attributes(*id).unwrap().reply().unwrap();
            if attrs.map_state == MapState::VIEWABLE {
                break *id;
            }
        }
        wait();
    };
    let atom = |name: &[u8]| conn.intern_atom(false, name).unwrap().reply().unwrap().atom;
    let name = atom(b"_NET_WM_NAME");
    while conn
        .get_property(false, window, name, AtomEnum::ANY, 0, 32)
        .unwrap()
        .reply()
        .unwrap()
        .value
        != b"Counter"
    {
        wait();
    }
    conn.configure_window(window, &ConfigureWindowAux::new().width(400).height(380))
        .unwrap()
        .check()
        .unwrap();
    while !matches_replay(&conn, window, &initial) {
        wait();
    }
    // Send synthetic messages only to the Counter window in this private server.
    let down = ButtonPressEvent {
        response_type: BUTTON_PRESS_EVENT,
        detail: 1,
        root,
        event: window,
        event_x: 70,
        event_y: 102,
        same_screen: true,
        ..Default::default()
    };
    conn.send_event(false, window, EventMask::BUTTON_PRESS, down)
        .unwrap();
    conn.send_event(
        false,
        window,
        EventMask::BUTTON_RELEASE,
        ButtonReleaseEvent {
            response_type: BUTTON_RELEASE_EVENT,
            ..down
        },
    )
    .unwrap();
    let keys = conn.get_keyboard_mapping(36, 1).unwrap().reply().unwrap();
    assert_eq!(keys.keysyms[0], xkbcommon::xkb::keysyms::KEY_Return);
    conn.send_event(
        false,
        window,
        EventMask::KEY_PRESS,
        KeyPressEvent {
            response_type: KEY_PRESS_EVENT,
            detail: 36,
            root,
            event: window,
            same_screen: true,
            ..Default::default()
        },
    )
    .unwrap();
    conn.flush().unwrap();
    while !matches_replay(&conn, window, &expected) {
        wait();
    }
    // Invalidate the contents. Repainting must not enqueue an application event.
    conn.clear_area(true, window, 0, 0, 400, 380)
        .unwrap()
        .check()
        .unwrap();
    while !matches_replay(&conn, window, &expected) {
        wait();
    }
    let close = ClientMessageEvent::new(
        32,
        window,
        atom(b"WM_PROTOCOLS"),
        [atom(b"WM_DELETE_WINDOW"), 0, 0, 0, 0],
    );
    conn.send_event(false, window, EventMask::NO_EVENT, close)
        .unwrap()
        .check()
        .unwrap();
    while child.try_wait().unwrap().is_none() {
        wait();
    }
    let result = child.wait_with_output().unwrap();
    let trace = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{trace}");
    common::check_trace(&trace);
}

fn matches_replay(conn: &RustConnection, window: u32, expected: &[u8]) -> bool {
    let image = conn
        .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, 400, 380, u32::MAX)
        .unwrap()
        .reply()
        .unwrap();
    image
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|bytes| {
            let v = u32::from_ne_bytes(*bytes);
            [(v >> 16) as u8, (v >> 8) as u8, v as u8]
        })
        .eq(expected.iter().copied())
}
