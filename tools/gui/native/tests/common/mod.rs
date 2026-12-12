use std::{
    fs::{self, File},
    io::BufReader,
    path::Path,
    process::Command,
};

pub fn counter(dir: &Path, display: &str) -> (Command, Vec<u8>, Vec<u8>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune-gui"));
    cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
        .env_remove("WAYLAND_SOCKET")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env("XDG_RUNTIME_DIR", dir)
        .arg("--font")
        .arg(std::env::var_os("CERUNE_GUI_TEST_FONT").unwrap())
        .arg("--program")
        .arg(std::env::var_os("CERUNE").unwrap());
    let run = ["--", "run", "examples/gui/counter.ceru"];
    let script = dir.join("steps");
    fs::write(&script, "save zero\nclick 1\nenter\nexpect 2\nsave two\n").unwrap();
    let out = dir.join("out");
    let result = Command::new(cmd.get_program())
        .current_dir(cmd.get_current_dir().unwrap())
        .env_remove("WAYLAND_SOCKET")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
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
    let pixels = |name: &str| {
        let mut reader = png::Decoder::new(BufReader::new(File::open(out.join(name)).unwrap()))
            .read_info()
            .unwrap();

        let mut expected = vec![0; 400 * 380 * 3];
        reader.next_frame(&mut expected).unwrap();
        expected
    };
    cmd.args(["--size", "320x350", "--display", display, "--observe"])
        .args(run);
    (cmd, pixels("zero.png"), pixels("two.png"))
}

pub fn check_trace(trace: &str) {
    let events = trace
        .lines()
        .filter_map(|line| line.split_once(" event ").map(|(_, event)| event))
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        ["R target 0", "A target 1", "A target 1"],
        "{trace}"
    );
}
