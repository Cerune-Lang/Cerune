#![cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{fs, path::Path, process::Command};

fn gui() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cerune-gui"));
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    #[cfg(target_os = "linux")]
    command
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("XDG_RUNTIME_DIR");
    command
}

#[cfg(target_os = "linux")]
#[test]
fn linux_checks_replay_and_font_before_starting_the_program() {
    let temp = tempfile::tempdir().unwrap();
    let bad = temp.path().join("bad.ttf");
    fs::write(&bad, b"not a font").unwrap();
    let script = temp.path().join("input.txt");
    fs::write(&script, b"save test\n").unwrap();
    let out = temp.path().join("frames");
    let result = gui()
        .arg("--display")
        .arg("wayland")
        .arg("--replay")
        .arg(&script)
        .arg("--program")
        .arg(temp.path().join("absent"))
        .arg("--")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("choose --replay"));
    for (with_script, with_font, message) in [
        (false, true, "--replay"),
        (true, false, "--font"),
        (true, true, "invalid --font data"),
    ] {
        let mut cmd = gui();
        if with_script {
            cmd.arg("--replay").arg(&script);
        }
        if with_font {
            cmd.arg("--font").arg(&bad);
        }
        let result = cmd
            .arg("--program")
            .arg(temp.path().join("absent"))
            .arg("--out")
            .arg(&out)
            .arg("--")
            .output()
            .unwrap();
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(message), "{error}");
        assert!(!out.exists());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn no_display_fallback_or_program_start_on_a_connection_error() {
    let Some(font) = std::env::var_os("CERUNE_GUI_TEST_FONT") else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    for display in ["unknown", "wayland", "x11"] {
        let out = gui()
            .args(["--display", display, "--font"])
            .arg(&font)
            .env("XDG_RUNTIME_DIR", temp.path())
            .env("WAYLAND_DISPLAY", temp.path().join("missing-socket"))
            .arg("--program")
            .arg("/bin/true")
            .arg("--")
            .output()
            .unwrap();
        assert!(!out.status.success(), "{display}");
        assert!(!out.stderr.is_empty());
    }
}

#[test]
fn replay_the_same_actions_and_compare_the_pixels() {
    let Some(program) = std::env::var_os("CERUNE") else {
        eprintln!("Set CERUNE to the compiler path to run CLI comparisons");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let temp = tempfile::tempdir().unwrap();
    for (source, size, images) in [
        ("koi", "680x620", &["koi"][..]),
        (
            "cut",
            "680x490",
            &["original", "swapped", "cut", "cancelled"][..],
        ),
        ("halo", "680x620", &["halo"][..]),
        ("studio", "680x620", &["studio", "night"][..]),
        ("cube", "520x540", &["prism", "wire", "reset"][..]),
        ("ink", "520x590", &["ink", "single"][..]),
        ("orbit", "420x550", &["orbit-native"][..]),
    ] {
        let start = std::time::Instant::now();
        eprintln!("GUI replay: {source}");
        let mut reference = None;
        let mut selection = None;
        let mut actions = None;
        let mut preferences = None;
        let linker = if cfg!(target_os = "macos") {
            None
        } else {
            std::env::var_os("CERUNE_GUI_LINKER")
        };
        let folder = if matches!(source, "studio" | "koi" | "halo" | "cut") {
            "gallery"
        } else {
            "gui"
        };
        let source_path = format!("examples/{folder}/{source}.ceru");
        let mut routes = vec![
            ("run", &[][..]),
            ("run", &[]), // Repeat HIR with observation enabled and fresh settings.
            ("run-mir", &[]),
            ("run-mir", &["--ssa"]),
            ("run-vm", &[]),
        ];
        let build = temp.path().join(format!("{source}-build"));
        if let Some(linker) = linker {
            let mut compiler = Command::new(&program);
            #[cfg(windows)]
            compiler.creation_flags(0x08000000);
            let result = compiler
                .current_dir(&root)
                .args([
                    "build",
                    "native",
                    &source_path,
                    "--target",
                    if cfg!(windows) {
                        "x86_64-pc-windows-msvc"
                    } else {
                        "x86_64-unknown-linux-gnu"
                    },
                    "--linker",
                ])
                .arg(linker)
                .arg("-o")
                .arg(&build)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{source}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            routes.push(("native", &[]));
        }
        for (index, (route, flags)) in routes.into_iter().enumerate() {
            let dir = temp.path().join(format!("{source}-{index}"));
            let settings = dir.join("prefs.json");
            let observe = index != 0;
            let mut events = Vec::new();
            let mut replay = |script: &Path, out: &Path, store: &Path| {
                let mut command = gui();
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                command.arg("--font").arg(
                    std::env::var_os("CERUNE_GUI_TEST_FONT")
                        .expect("set CERUNE_GUI_TEST_FONT to a TrueType file"),
                );
                if observe {
                    command.arg("--observe");
                }
                command
                    .current_dir(&root)
                    .arg("--replay")
                    .arg(script)
                    .arg("--out")
                    .arg(out)
                    .arg("--settings")
                    .arg(store)
                    .args(["--size", size, "--program"]);
                if route == "native" {
                    command
                        .arg(build.join(if cfg!(windows) {
                            "program.exe"
                        } else {
                            "program"
                        }))
                        .arg("--");
                } else {
                    command
                        .arg(&program)
                        .args(["--", route, &source_path])
                        .args(flags);
                }
                let result = command.output().unwrap();
                assert!(
                    result.status.success(),
                    "{source} {index}: {}",
                    String::from_utf8_lossy(&result.stderr)
                );
                assert_eq!(
                    String::from_utf8_lossy(&result.stderr).contains("frame 1 commands "),
                    observe
                );
                assert!(result.stdout.is_empty());
                let trace = String::from_utf8_lossy(&result.stderr);
                assert!(
                    !trace.contains("studio.night")
                        && !trace.contains("prefs.json")
                        && !trace.contains("🌙")
                );
                if observe {
                    events.push(result.stderr);
                } else {
                    assert!(result.stderr.is_empty());
                }
            };
            replay(
                Path::new(&format!("examples/{folder}/{source}.txt")),
                &dir,
                &settings,
            );
            if source == "studio" {
                let saved = fs::read(&settings).unwrap();
                assert_eq!(preferences.get_or_insert_with(|| saved.clone()), &saved);
                let doc: serde_json::Value = serde_json::from_slice(&saved).unwrap();
                assert_eq!(doc["values"], serde_json::json!({"studio.night":1}));
                let script = dir.join("restart.txt");
                fs::write(
                    &script,
                    concat!(
                        "expect Restored Night\nclick 4\ntype 月🌙光\nkey left\nsave caret\nkey shift-left\n",
                        "save selection\nkey cut\nkey home\nkey paste\nenter\nexpect 🌙月光\n",
                        "key select-all\nkey copy\nkey end\nkey paste\nenter\nexpect 🌙月光🌙月光\n",
                        "move 4\nphase hover 4\nleave\nphase idle 0\n",
                        "down 4 1 12\nphase pressed 4\nmove-to 820 400\nphase dragging 4\n",
                        "resize 720 660\nphase dragging 4\nup-at 820 400\nphase released 4\n",
                        "type 曇\nenter\nexpect 曇\ndown 4\nblur\nphase cancelled 4\n",
                        "up-at -10 -10\nphase cancelled 4\n"
                    ),
                )
                .unwrap();
                replay(&script, &dir.join("restored"), &settings);
                let marked = fs::read(dir.join("restored/selection.png")).unwrap();
                assert!(fs::read(dir.join("restored/caret.png")).unwrap() != marked);
                assert!(*selection.get_or_insert_with(|| marked.clone()) == marked);
                assert_eq!(fs::read(&settings).unwrap(), saved);
                fs::write(
                    &script,
                    "click 2\nclick 3\nexpect Check the settings path.\nclick 1\nexpect Preview\n",
                )
                .unwrap();
                let missing = dir.join("missing");
                replay(
                    &script,
                    &dir.join("failed-write"),
                    &missing.join("prefs.json"),
                );
                assert!(!missing.exists());
                fs::write(&settings, b"{}").unwrap();
                fs::write(&script, "expect Cannot read settings. Using Day.\nclick 3\nexpect Check the settings path.\n").unwrap();
                replay(&script, &dir.join("failed-read"), &settings);
                assert_eq!(fs::read(&settings).unwrap(), b"{}");
            }
            if observe {
                assert!(
                    *actions.get_or_insert_with(|| events.clone()) == events,
                    "{source} {route} {flags:?}: frame counts or input order changed"
                );
            }
            let captures: Vec<_> = images
                .iter()
                .map(|name| fs::read(dir.join(format!("{name}.png"))).unwrap())
                .collect();
            if captures.len() > 1 {
                assert!(captures[0] != captures[1]);
            }
            if captures.len() == 3 {
                assert!(captures[0] == captures[2]);
            }
            assert!(
                *reference.get_or_insert_with(|| captures.clone()) == captures,
                "{source} {index}"
            );
        }
        eprintln!("GUI elapsed: {source} {:?}", start.elapsed());
    }
}

#[test]
fn pulse_renders_96_frames_with_the_same_pixels_when_observed() {
    let Some(compiler) = std::env::var_os("CERUNE") else {
        return;
    };
    #[cfg(not(windows))]
    let Some(font) = std::env::var_os("CERUNE_GUI_TEST_FONT") else {
        return;
    };
    // A file lets the host read the full command stream while we drain its RGB output.
    let temp = tempfile::tempdir().unwrap();
    let stream = temp.path().join("pulse.gui");
    let mut vm = Command::new(compiler);
    #[cfg(windows)]
    vm.creation_flags(0x08000000);
    let result = vm
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
        .args(["run-vm", "examples/gallery/pulse.ceru"])
        .stdout(fs::File::create(&stream).unwrap())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let render = |observe| {
        let mut cmd = gui();
        cmd.args(["--film", "64x36", "--smooth"]);
        #[cfg(not(windows))]
        cmd.arg("--font").arg(&font);
        if observe {
            cmd.arg("--observe");
        }
        let out = cmd
            .stdin(fs::File::open(&stream).unwrap())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    };
    let plain = render(false);
    let observed = render(true);
    let bytes = 64 * 36 * 3;
    assert_eq!(plain.stdout.len(), 96 * bytes);
    assert!(plain.stdout[..bytes] != plain.stdout[23 * bytes..24 * bytes]);
    assert!(plain.stdout == observed.stdout);
    assert!(plain.stderr.is_empty());
    let trace = String::from_utf8(observed.stderr).unwrap();
    assert_eq!(trace.lines().count(), 96);
    for (i, line) in trace.lines().enumerate() {
        assert_eq!(line, format!("frame {i} commands 388 pixels 2304"));
    }
}

#[test]
fn film_outputs_only_complete_rgb_frames() {
    use std::{io::Write, process::Stdio};
    let run = |stream: &str, options: &[&str]| {
        let mut cmd = gui();
        cmd.args(["--film", "2x1"]).args(options);
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        cmd.arg("--font")
            .arg(std::env::var_os("CERUNE_GUI_TEST_FONT").unwrap());
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stream.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if std::env::var_os("CERUNE_GUI_TEST_FONT").is_none() {
        return;
    }
    let red = "[100,0,0,0,0,0,0,0,0]\n\n[20,0,2,1,0,0,0,0,0]\n\n[21,0,0,1,1,0,0,16711680,0]\n\n[11,0,0,0,0,0,0,0,0]\n\n[101,0,0,0,0,0,0,0,0]\n\n";
    let first = [255, 0, 0, 0, 0, 0];
    let second = red
        .replace("16711680", "258")
        .replace("[100,0,", "[100,66051,");
    let stream = format!("{red}{second}");
    let partial = &red[..red.len() - 1];
    for observe in [false, true] {
        let flags: &[&str] = if observe { &["--observe"] } else { &[] };
        let out = run(&stream, flags);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, [first, [0, 1, 2, 1, 2, 3]].concat());
        let trace = String::from_utf8(out.stderr).unwrap();
        let expected = if observe {
            "frame 0 commands 5 pixels 2\nframe 1 commands 5 pixels 2\n"
        } else {
            ""
        };
        assert_eq!(trace, expected);

        let out = run(&format!("{red}{partial}"), flags);
        assert!(!out.status.success());
        assert_eq!(out.stdout, first);
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(
            error.contains("frame 1: incomplete payload or line feed"),
            "{error}"
        );
        assert_eq!(error.contains("frame 0 commands"), observe);
        assert!(!error.contains("frame 1 commands"));
    }
    for bad in [
        String::new(),
        partial.to_owned(),
        red.replace("[20,0,2", "[20,1,2"),
        red.replace("[20,0,2", "[20,0,3"),
        red.replace("[101,", "[18,1,20,0,0,0,0,0,0]\n\n[101,"),
        red.replace(
            "[101,",
            "[20,0,2,1,0,0,0,0,0]\n\n[11,0,0,0,0,0,0,0,0]\n\n[101,",
        ),
        "[100,0,0,0,0,0,0,0,0]\n\n[19,1,0,0,0,0,0,0,1]\na\n[101,0,0,0,0,0,0,0,0]\n\n".into(),
    ] {
        let out = run(&bad, &[]);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    for options in [["--observe", "--observe"], ["--smooth", "--smooth"]] {
        let out = run("", &options);
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("invalid film option"));
    }
}
