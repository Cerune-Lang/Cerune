//! Present one of the operator's PNGs at offsets chosen by a program.
//! Disk and process names come only from the launch arguments.
#[path = "sprite/pixels.rs"]
mod pixels;
#[cfg(windows)]
#[path = "sprite/windows.rs"]
mod windows;

use pixels::Image;
use std::{
    env,
    ffi::OsString,
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const USAGE: &str = "cerune-sprite (--window [--signals] | --replay EVENTS NEW.png) IMAGE.png ... -- PROGRAM [ARG ...]";

#[derive(Debug, Copy, Clone, PartialEq)]
struct Frame {
    slot: usize,
    x: i32,
    y: i32,
}

impl Frame {
    fn parse(line: &str, count: usize) -> Result<Self> {
        let mut parts = line.split_ascii_whitespace();
        let mut number = || -> Result<i32> { Ok(parts.next().ok_or("short frame")?.parse()?) };
        let slot = usize::try_from(number()?)?;
        let x = number()?;
        let y = number()?;
        if parts.next().is_some()
            || slot >= count
            || x.unsigned_abs() > 2048
            || y.unsigned_abs() > 2048
        {
            return Err("invalid sprite frame".into());
        }
        Ok(Self { slot, x, y })
    }
}

struct Player {
    images: Vec<Image>,
    child: Child,
    replies: Receiver<String>,
}
impl Player {
    fn start(images: Vec<Image>, program: &[OsString]) -> Result<Self> {
        let (exe, args) = program.split_first().ok_or(USAGE)?;
        let mut child = Command::new(exe)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (send, replies) = mpsc::sync_channel(1);
        let player = Self {
            images,
            child,
            replies,
        };
        thread::Builder::new().spawn(move || {
            loop {
                let mut line = String::new();
                if stdout.by_ref().take(64).read_line(&mut line).is_err()
                    || !line.ends_with('\n')
                    || send.send(line).is_err()
                {
                    break;
                }
            }
        })?;
        Ok(player)
    }

    fn step(&mut self, event: &str) -> Result<Frame> {
        match event {
            "start" | "tick" | "hold" | "release" | "cancel" | "tap" => (),
            _ if signal(event) => (),
            _ => return Err("invalid sprite input".into()),
        }
        writeln!(
            self.child.stdin.as_mut().ok_or("sprite input closed")?,
            "{event}"
        )?;
        let line = self.replies.recv_timeout(Duration::from_secs(3))?;
        Frame::parse(&line, self.images.len())
    }

    fn finish(&mut self) -> Result<()> {
        drop(self.child.stdin.take());
        for _ in 0..200 {
            if let Some(status) = self.child.try_wait()? {
                if !status.success() {
                    return Err(format!("sprite program exited with {status}").into());
                }
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err("sprite program did not exit on EOF".into())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn signal(event: &str) -> bool {
    event
        .strip_prefix("signal ")
        .is_some_and(|s| s.parse::<u8>().is_ok_and(|v| v.to_string() == s))
}

fn replay(player: &mut Player, events: PathBuf, output: PathBuf) -> Result<()> {
    let mut source = String::new();
    File::open(events)?
        .take(65537)
        .read_to_string(&mut source)?;
    if source.len() > 65536 || source.lines().count() > 4096 {
        return Err("sprite replay too long".into());
    }
    let mut frame = player.step("start")?;
    println!("start\t{}\t{}\t{}", frame.slot, frame.x, frame.y);
    for event in source.lines() {
        if event == "start" {
            return Err("duplicate start".into());
        }
        frame = player.step(event)?;
        println!("{event}\t{}\t{}\t{}", frame.slot, frame.x, frame.y);
    }
    player.finish()?;
    player.images[frame.slot].save(&output)
}

fn main() -> Result<()> {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let stop = args.iter().position(|s| s == "--").ok_or(USAGE)?;
    let mut opts = args[..stop].iter();
    let mode = opts.next().ok_or(USAGE)?;
    let script = if mode == "--replay" {
        Some((
            PathBuf::from(opts.next().ok_or(USAGE)?),
            PathBuf::from(opts.next().ok_or(USAGE)?),
        ))
    } else if mode == "--window" && cfg!(windows) {
        None
    } else {
        return Err(USAGE.into());
    };
    #[cfg(windows)]
    let signals = mode == "--window" && opts.as_slice().first().is_some_and(|s| s == "--signals");
    #[cfg(windows)]
    if signals {
        use std::io::IsTerminal;
        if std::io::stdin().is_terminal() {
            return Err("send signals over a pipe".into());
        }
        opts.next();
    }
    if !(1..=16).contains(&opts.len()) {
        return Err(USAGE.into());
    }
    let images = opts
        .map(|path| Image::load(path.as_ref()))
        .collect::<Result<Vec<_>>>()?;
    let mut player = Player::start(images, &args[stop + 1..])?;
    if let Some((events, out)) = script {
        return replay(&mut player, events, out);
    }
    #[cfg(windows)]
    {
        windows::show(&mut player, signals)?;
        player.finish()
    }
    #[cfg(not(windows))]
    Err(USAGE.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_indices_offsets_and_signals_are_bounded() {
        assert_eq!(
            Frame::parse("1 -2048 4\r\n", 2).unwrap(),
            Frame {
                slot: 1,
                x: -2048,
                y: 4
            }
        );
        for bad in [
            "2 0 0",
            "-1 0 0",
            "0 -2147483648 1",
            "0 1 2049",
            "1 0 1 extra",
            "0",
        ] {
            assert!(Frame::parse(bad, 2).is_err());
        }
        assert!(signal("signal 255"));
        for bad in ["signal 256", "signal +5", "signal 6\ntick", "signal 01"] {
            assert!(!signal(bad));
        }
    }
}
