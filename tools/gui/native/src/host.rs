#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::font::Masks;
#[cfg(target_os = "linux")]
use crate::linux::Window;
#[cfg(target_os = "macos")]
use crate::macos::Window;
#[cfg(windows)]
use crate::win::{Masks, Window};
use crate::{Result, files};
use cerune_gui::{
    Input, Theme, Ui,
    frame::{Frame, Node},
};
use std::collections::VecDeque;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    env, fs,
    io::{BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

// Losing a diagnostic consumer must not interrupt event delivery.
macro_rules! trace {
    ($($arg:tt)*) => {{
        let _ = writeln!(std::io::stderr().lock(), $($arg)*);
    }};
}

struct View {
    renderer: crate::renderer::Renderer,
    index: u64,
    ui: Ui,
    fonts: Masks,
    theme: Theme,
    pixels: Vec<u32>,
    w: i32,
    h: i32,
    frame: Frame,
    dirty: bool,
    window: Option<Window>,
    deadline: Option<Instant>,
}
impl View {
    fn paint(&mut self) -> Result<()> {
        self.pixels.resize((self.w * self.h) as usize, 0);
        self.renderer.render(
            crate::renderer::Frame {
                index: self.index,
                w: self.w,
                h: self.h,
                bg: self.frame.root.args[0] as u32,
                smooth: self.ui.smooth,
            },
            &mut self.pixels,
            |surface| {
                self.ui
                    .draw(&mut self.frame.root, &self.theme, surface, &mut self.fonts);
            },
        )?;
        self.dirty = true;
        Ok(())
    }
    fn input(&mut self, event: Input) -> Result<Option<String>> {
        let was = self.ui.pointer_phase();
        let hovering = matches!(event, Input::Move(..) | Input::Leave) && self.ui.pressed == 0;
        let wire = self.ui.input(event, self.h);
        if wire.is_none() && (!hovering || was != self.ui.pointer_phase()) {
            self.paint()?
        }
        Ok(wire)
    }
    fn composing(&self) -> bool {
        #[cfg(windows)]
        {
            self.window.as_ref().is_some_and(Window::composing)
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
    fn tick(&self) -> Result<String> {
        Ok(format!(
            "F\n{}\n",
            self.frame.timer.ok_or("no pending timer")?.0
        ))
    }
    fn step(&mut self, line: &str, out: &Option<PathBuf>) -> Result<Option<String>> {
        let mut tokens = line.split_whitespace();
        let op = tokens.next().ok_or("empty command")?;
        let args = tokens.collect::<Vec<_>>();
        let event = match (op, args.as_slice()) {
            ("tick", []) if self.ui.pressed == 0 => return self.tick().map(Some),
            ("key", ["escape"]) => Input::Escape,
            ("cancel", []) => Input::Cancel,
            ("blur", []) => Input::Blur,
            ("leave", []) => Input::Leave,
            ("resize", [width, height]) => {
                let (w, h) = (width.parse()?, height.parse()?);
                if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
                    return Err("size out of range".into());
                }
                self.w = w;
                self.h = h;
                self.paint()?;
                return Ok(Some(format!("R\n{w}\n{h}\n")));
            }
            ("phase", [phase, id]) => {
                use cerune_gui::PointerPhase::*;
                let id = id.parse::<i32>()?;
                let expected = match *phase {
                    "idle" if id == 0 => Idle,
                    "hover" => Hover(id),
                    "pressed" => Pressed(id),
                    "dragging" => Dragging(id),
                    "released" => Released(id),
                    "cancelled" => Cancelled(id),
                    _ => return Err("invalid pointer phase".into()),
                };
                if self.ui.pointer_phase() != expected {
                    return Err(format!(
                        "expected {expected:?}, got {:?}",
                        self.ui.pointer_phase()
                    )
                    .into());
                }
                return Ok(None);
            }
            ("move-to", [x, y]) => Input::Move(x.parse()?, y.parse()?),
            ("up-at", [x, y]) => Input::Up(x.parse()?, y.parse()?),
            ("save", [name])
                if !name.is_empty()
                    && name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) =>
            {
                let dir = out.as_ref().ok_or("save needs --out")?;
                files::capture(
                    &dir.join(format!("{name}.png")),
                    &self.pixels,
                    self.w,
                    self.h,
                )?;
                return Ok(None);
            }
            ("expect", _) => {
                fn contains(n: &Node, s: &str) -> bool {
                    n.text == s || n.children.iter().any(|c| contains(c, s))
                }
                if !contains(&self.frame.root, &args.join(" ")) {
                    return Err("missing frame text".into());
                }
                return Ok(None);
            }
            ("key", ["select-all"]) => Input::SelectAll,
            ("key", ["shift-left"]) => Input::ExtendLeft,
            ("key", ["shift-right"]) => Input::ExtendRight,
            ("key", ["shift-home"]) => Input::ExtendHome,
            ("key", ["shift-end"]) => Input::ExtendEnd,
            ("key", ["copy"]) => Input::Copy,
            ("key", ["cut"]) => Input::Cut,
            ("key", ["paste"]) => Input::Paste,
            ("key", ["home"]) => Input::Home,
            ("key", ["end"]) => Input::End,
            ("key", ["delete"]) => Input::Delete,
            ("key", ["backspace"]) => Input::Back,
            ("key", ["pageup"]) => Input::Page(true),
            ("key", ["pagedown"]) => Input::Page(false),
            ("tab", []) => Input::Tab(false),
            ("enter", []) => Input::Enter,
            ("key", ["left"]) => Input::Arrow(1),
            ("key", ["right"]) => Input::Arrow(3),
            ("key", ["up"]) => Input::Arrow(2),
            ("key", ["down"]) => Input::Arrow(4),
            ("scroll", [n]) => Input::Wheel(n.parse()?),
            ("type", _) => {
                for ch in args.join(" ").chars() {
                    self.ui.input(Input::Char(ch), self.h);
                }
                self.paint()?;
                return Ok(None);
            }
            ("click" | "down" | "move" | "up", [id, coords @ ..]) => {
                let t = self.ui.target(id.parse()?).ok_or("missing target")?;
                let (x, y) = match coords {
                    [] => (t.r.w / 2, t.r.h / 2),
                    [x, y] => (x.parse()?, y.parse()?),
                    _ => return Err("expected target or target x y".into()),
                };
                if !(0..t.r.w).contains(&x) || !(0..t.r.h).contains(&y) {
                    return Err("outside target".into());
                }
                let (x, y) = (x + t.r.x, y + t.r.y);
                if !((0..self.w).contains(&x) && (0..self.h).contains(&y)) {
                    return Err("scroll target into view".into());
                }
                match op {
                    "click" => {
                        if t.op == 20 && t.d >= 2 {
                            return Err("use down and up".into());
                        }
                        self.input(Input::Down(x, y))?;
                        Input::Up(x, y)
                    }
                    "down" => Input::Down(x, y),
                    "move" => Input::Move(x, y),
                    _ => Input::Up(x, y),
                }
            }
            _ => return Err("invalid replay command".into()),
        };
        self.input(event)
    }
}

pub fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|arg| arg == "--film") {
        return crate::film::run(args.skip(1));
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let mut font = None;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let mut display = None;
    let mut replay = None;
    let mut out = None;
    let mut settings = None;
    let mut observe = false;
    let mut options = crate::renderer::Options::default();
    let mut ui = Ui::default();
    let mut theme = Theme::new();
    let mut program = env::var_os("CERUNE").unwrap_or_else(|| "cerune".into());
    let (mut w, mut h) = (1280, 850);
    loop {
        #[cfg(target_os = "macos")]
        let usage = "expected --font file (--display appkit | --replay file) [--smooth] [--renderer cpu|gpu|compare] [options] -- args";
        #[cfg(target_os = "linux")]
        let usage = "expected --font file (--display wayland | --display x11 | --replay file) [--smooth] [--renderer cpu|gpu|compare] [options] -- args";
        #[cfg(windows)]
        let usage = "expected [--replay file] [--out dir] [--style json] [--settings file] [--observe] [--smooth] [--renderer cpu|gpu|compare] [--gpu-api dx12|vulkan] [--size WxH] [--program exe] -- args";
        let option = args.next().ok_or(usage)?;
        if options.consume(&option, &mut args)? {
            continue;
        }
        match option.to_str() {
            Some("--") => break,
            Some("--program") => program = args.next().ok_or("program")?,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Some("--font") if font.is_none() => {
                font = Some(PathBuf::from(args.next().ok_or("font")?))
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Some("--display") if display.is_none() => {
                display = Some(args.next().ok_or("missing display type")?);
            }
            Some("--replay") => replay = Some(fs::read_to_string(args.next().ok_or("script")?)?),
            Some("--out") => out = Some(PathBuf::from(args.next().ok_or("output")?)),
            Some("--settings") => settings = Some(PathBuf::from(args.next().ok_or("settings")?)),
            Some("--style") => theme = files::theme(&PathBuf::from(args.next().ok_or("style")?))?,
            Some("--observe") => observe = true,
            Some("--smooth") => ui.smooth = true,
            Some("--size") => {
                (w, h) = files::dimensions(&args.next().ok_or("size")?)?;
            }
            _ => return Err("unknown option".into()),
        }
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let fonts = {
        if replay.is_some() == display.is_some() {
            #[cfg(target_os = "macos")]
            return Err("choose --replay FILE or --display appkit".into());
            #[cfg(target_os = "linux")]
            return Err("choose --replay FILE, --display wayland or --display x11".into());
        }
        Masks::load(&font.ok_or("expected --font FONT.ttf")?)?
    };
    #[cfg(windows)]
    let fonts = Masks::new()?;
    let renderer = options.open(observe)?;
    if let Some(dir) = &out {
        if replay.is_none() {
            return Err("--out needs --replay".into());
        }
        fs::create_dir(dir)?;
    }
    let mut script = replay.as_deref().map(|s| {
        s.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
    });
    let mut view = View {
        renderer,
        index: 0,
        ui,
        fonts,
        theme,
        pixels: vec![],
        w,
        h,
        frame: Frame::default(),
        dirty: false,
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        window: display.map(|kind| Window::new(&kind, w, h)).transpose()?,
        #[cfg(windows)]
        window: if replay.is_none() {
            Some(Window::new(w, h, true)?)
        } else {
            None
        },
        deadline: None,
    };
    let mut command = Command::new(program);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        loop {
            let msg = files::frame(&mut reader);
            let last = !matches!(msg, Ok(Some(_)));
            if tx.send(msg).is_err() || last {
                break;
            }
        }
    });
    let result = (|| -> Result<()> {
        let mut queue = VecDeque::new();
        let mut resize = false;
        #[cfg(windows)]
        let mut reported_dpi = 0;
        let mut ready = false;
        let mut index = 0;
        let mut since = Instant::now();
        loop {
            if let Some(window) = &mut view.window {
                let Some((w, h)) = window.poll(|ev| ev.enqueue(&mut queue))? else {
                    break;
                };
                #[cfg(windows)]
                if observe && reported_dpi != window.dpi() {
                    reported_dpi = window.dpi();
                    trace!("frame {index} display dpi {reported_dpi} layout {w}x{h}");
                }
                if w > 0 && h > 0 && (w.min(8192), h.min(8192)) != (view.w, view.h) {
                    view.w = w.min(8192);
                    view.h = h.min(8192);
                    resize = true;
                    if view.frame.root.op == 100 {
                        view.paint()?
                    }
                }
            }
            // A busy presenter retains its buffers. Retry the latest complete image.
            if view.dirty
                && let Some(window) = &mut view.window
            {
                view.dirty =
                    !window.present(&view.pixels, view.w, view.h, &view.frame.root.text)?;
            }
            let mut wire = None;
            if !ready {
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(result) => match result? {
                        Some(frame) => {
                            index += 1;
                            if observe {
                                trace!("frame {index} commands {}", frame.commands)
                            }
                            if let Some(n) = frame.setting {
                                wire = Some(files::setting(settings.as_deref(), &n));
                            } else {
                                view.index = index;
                                view.frame = frame;
                                view.paint()?;
                                view.deadline = view.frame.timer.map(|(_, ms)| {
                                    Instant::now() + Duration::from_millis(ms as u64)
                                });
                                ready = true;
                            }
                        }
                        None => {
                            if script.as_mut().and_then(|s| s.next()).is_some() {
                                return Err("early exit during replay".into());
                            }
                            break;
                        }
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if replay.is_some() && since.elapsed() > Duration::from_secs(30) {
                            return Err("frame timeout".into());
                        }
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            if ready && let Some(cancel) = view.ui.take_cancel() {
                wire = Some(cancel);
            } else if ready {
                // Passive motion updates the highlight without postponing a due tick.
                if view.ui.pressed == 0
                    && matches!(queue.front(), Some(Input::Move(..) | Input::Leave))
                {
                    view.input(queue.pop_front().unwrap())?;
                }
                if let Some(script) = &mut script {
                    let Some(line) = script.next() else { break };
                    wire = view.step(line, &out)?;
                } else if let Some(ev) = queue.pop_front() {
                    wire = view.input(ev)?
                } else if child.try_wait()?.is_some() {
                    break;
                } else if view.composing() {
                    // Keep the latest size. Resize precedes the next timer on commit.
                    thread::sleep(Duration::from_millis(8));
                } else if resize {
                    resize = false;
                    wire = Some(format!("R\n{}\n{}\n", view.w, view.h));
                } else if view.ui.pressed == 0 && view.deadline.is_some_and(|d| Instant::now() >= d)
                {
                    wire = Some(view.tick()?)
                } else {
                    thread::sleep(Duration::from_millis(8))
                }
            }
            if let Some(wire) = wire {
                if observe {
                    let mut fields = wire.lines();
                    let op = fields.next().unwrap();
                    let id = if op == "R" {
                        "0"
                    } else {
                        fields.next().unwrap()
                    };
                    if op == "C" {
                        trace!(
                            "frame {index} event C target {id} reason {}",
                            fields.next().unwrap()
                        );
                    } else {
                        trace!("frame {index} event {op} target {id}");
                    }
                }
                input.write_all(wire.as_bytes())?;
                since = Instant::now();
                ready = false;
            }
        }
        Ok(())
    })();
    drop(rx);
    let _ = input.write_all(b"Q\n");
    drop(input);
    let start = Instant::now();
    while child.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(10))
    }
    if child.try_wait()?.is_none() {
        let _ = child.kill();
    }
    let exit = child.wait()?;
    result?;
    if !exit.success() {
        return Err(format!("program exited with {exit}").into());
    }
    Ok(())
}
