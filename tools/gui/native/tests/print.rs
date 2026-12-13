//! A 24 x 16 reference tile includes both directions of the blue/teal crossing.
#![cfg(any(windows, target_os = "linux"))]
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{fs, path::Path, process::Command};

#[test]
fn depth_is_independent_of_ring_order_and_band_height() {
    let Some(program) = std::env::var_os("CERUNE") else {
        eprintln!("Set CERUNE to compare the four execution routes");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut reference = None;
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        let tile = |top: &str, height: &str, scene: &str| {
            let store = tempfile::tempdir().unwrap();
            let mut command = Command::new(&program);
            #[cfg(windows)]
            command.creation_flags(0x08000000);
            let result = command
                .current_dir(&root)
                .args([route, "examples/gallery/print.ceru"])
                .args(flags)
                .arg("--file-root")
                .arg(store.path())
                .args(["--", "24", "16", top, height, "1", scene])
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{route}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(
                result.stdout.is_empty(),
                "{route}: unexpected program output"
            );
            fs::read(store.path().join("tile.rgb")).unwrap()
        };
        let frame = tile("0", "16", "2");
        assert_eq!(frame.len(), 24 * 16 * 3);
        for (x, y, color) in [(10, 4, [0x36, 0x5f, 0x79]), (13, 11, [0x72, 0x90, 0xb2])] {
            let offset = (y * 24 + x) * 3;
            assert_eq!(frame[offset..offset + 3], color);
        }
        let reversed = [tile("0", "7", "3"), tile("7", "9", "3")].concat();
        assert!(frame == reversed, "{route} {flags:?}: order or band seam");
        assert!(
            *reference.get_or_insert_with(|| frame.clone()) == frame,
            "{route} {flags:?}"
        );
    }
}
