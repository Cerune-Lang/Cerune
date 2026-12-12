#![cfg(windows)]
use std::{fs, os::windows::process::CommandExt, path::Path, process::Command};

#[test]
fn replay_the_same_actions_and_compare_the_pixels() {
    let Some(program) = std::env::var_os("CERUNE") else {
        eprintln!("Set CERUNE to the compiler path to run CLI comparisons");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let temp = tempfile::tempdir().unwrap();
    for (source, size, images) in [
        ("studio", "680x620", &["studio", "night"][..]),
        ("cube", "520x540", &["prism", "wire", "reset"][..]),
        ("ink", "520x590", &["ink", "single"][..]),
        ("orbit", "420x550", &["orbit-native"][..]),
    ] {
        let mut reference = None;
        let linker = std::env::var_os("CERUNE_GUI_LINKER");
        let folder = if source == "studio" { "gallery" } else { "gui" };
        let source_path = format!("examples/{folder}/{source}.ceru");
        let mut routes = vec![
            ("run", &[][..]),
            ("run-mir", &[]),
            ("run-mir", &["--ssa"]),
            ("run-vm", &[]),
        ];
        let build = temp.path().join(format!("{source}-build"));
        if let Some(linker) = linker {
            let result = Command::new(&program)
                .current_dir(&root)
                .creation_flags(0x08000000)
                .args([
                    "build",
                    "native",
                    &source_path,
                    "--target",
                    "x86_64-pc-windows-msvc",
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
            let mut command = Command::new(env!("CARGO_BIN_EXE_cerune-gui"));
            command
                .current_dir(&root)
                .creation_flags(0x08000000)
                .args([
                    "--replay",
                    &format!("examples/{folder}/{source}.txt"),
                    "--out",
                ])
                .arg(&dir)
                .arg("--settings")
                .arg(dir.join("prefs.json"))
                .args(["--size", size, "--program"]);
            if route == "native" {
                command.arg(build.join("program.exe")).arg("--");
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
    }
}
