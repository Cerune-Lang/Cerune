//! Read files emitted by the v0.12.0 kit (1cd4dd3a), even when a
//! checkout has no other compiler or network connection.
use super::{Workspace, process};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    time::Duration,
};

const NEW: &str = env!("CARGO_BIN_EXE_cerune");
const HOURS: [(&str, u64, &[u8]); 2] = [
    (
        "ir",
        26,
        include_bytes!("../fixtures/images/hours.ir26.json"),
    ),
    (
        "vm",
        21,
        include_bytes!("../fixtures/images/hours.vm21.json"),
    ),
];

fn run(w: &Workspace, bin: &Path, args: &[&str]) -> Output {
    process::bounded_output(
        Command::new(bin).args(args).current_dir(&w.0),
        &w.0,
        "v012-image",
        Duration::from_secs(30),
    )
    .unwrap()
}

fn success(w: &Workspace, bin: &Path, args: &[&str]) -> Vec<u8> {
    let out = run(w, bin, args);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{args:?}: {out:?}"
    );
    out.stdout
}

fn save(w: &Workspace, bin: &Path, route: &str, input: &str, file: &str) {
    success(
        w,
        bin,
        &["build", route, input, "--include-sources", "-o", file],
    );
}

fn check_hours(bin: &Path, recreate: bool) {
    for (route, version, bytes) in HOURS {
        let w = Workspace::new();
        if recreate {
            // Both the release and a development build can print "0.12.0".
            // Check the actual writer against the published kit's output.
            let raw: Value = serde_json::from_slice(bytes).unwrap();
            let src = w.put("hours.ceru", raw["source_text"].as_str().unwrap());
            save(&w, bin, route, "hours.ceru", "hours.json");
            fs::remove_file(src).unwrap();
            assert_eq!(fs::read(w.0.join("hours.json")).unwrap(), bytes);
        } else {
            fs::write(w.0.join("hours.json"), bytes).unwrap();
            let inspection = success(&w, bin, &["inspect-image", route, "hours.json", "--json"]);
            let report: Value = serde_json::from_slice(&inspection).unwrap();
            assert_eq!(report["format_version"], version);
            assert_eq!(report["route"], route);
            assert_eq!(report["image_bytes"], bytes.len());
        }
        for observe in [false, true] {
            let mut args = vec![
                "run-image",
                route,
                "hours.json",
                "--diagnostic-format",
                "runtime-v1",
            ];
            if observe {
                args.extend(["--trace", "hours.jsonl"]);
            }
            let out = run(&w, bin, &args);
            assert_eq!(out.status.code(), Some(1), "{route}: {out:?}");
            assert_eq!(out.stdout, "朝\0\r\n\n8\n9\n".as_bytes());
            assert_eq!(
                out.stderr,
                b"cerune: runtime-v1 code=array-index-out-of-bounds node=4 bytes=84..97\n"
            );
            let trace = w.0.join("hours.jsonl");
            if observe {
                assert_eq!(
                    fs::read(trace).unwrap(),
                    include_bytes!("../fixtures/images/hours.jsonl")
                );
            } else {
                assert!(!trace.exists());
            }
        }
    }
}

#[test]
fn old_images_keep_copy_semantics_output_and_failure_origin() {
    check_hours(Path::new(NEW), false);
}

// The v0.12.0 kit can run an image packaged by a later Cerune when the
// original format is preserved. Only the development build reads the inventory.
fn check_packaged_next(old: &Path, new: &Path) {
    for (route, version, bytes) in [
        (
            "ir",
            6,
            include_bytes!("../fixtures/images/next.ir6.json").as_slice(),
        ),
        (
            "vm",
            1,
            include_bytes!("../fixtures/images/next.vm1.json").as_slice(),
        ),
    ] {
        let sender = Workspace::new();
        let raw: Value = serde_json::from_slice(bytes).unwrap();
        sender.put("next.ceru", raw["source_text"].as_str().unwrap());
        success(
            &sender,
            old,
            &[
                "build",
                route,
                "next.ceru",
                "--call-depth-limit",
                "3",
                "--include-sources",
                "-o",
                "next.json",
            ],
        );
        success(
            &sender,
            new,
            &[
                "release",
                route,
                "next.json",
                "--include-sources",
                "-o",
                "kit",
            ],
        );
        let receiver = Workspace::new();
        fs::rename(sender.0.join("kit"), receiver.0.join("kit")).unwrap();
        drop(sender);

        let image = format!("kit/program.{route}.json");
        assert_eq!(fs::read(receiver.0.join(&image)).unwrap(), bytes);
        let inspection = success(&receiver, new, &["inspect-release", route, "kit", "--json"]);
        let report: Value = serde_json::from_slice(&inspection).unwrap();
        assert_eq!(report["release"]["image"]["format_version"], version);
        for bin in [old, new] {
            let out = run(
                &receiver,
                bin,
                &[
                    "run-image",
                    route,
                    &image,
                    "--diagnostic-format",
                    "runtime-v1",
                ],
            );
            assert_eq!(out.status.code(), Some(1), "{route} {bin:?}: {out:?}");
            assert_eq!(out.stdout, b"7\n", "{route} {bin:?}");
            assert_eq!(
                out.stderr, b"cerune: runtime-v1 code=integer-overflow node=1 bytes=55..60\n",
                "{route} {bin:?}"
            );
        }
    }
}

fn examples() -> Vec<(&'static str, String)> {
    let mut digest = Sha256::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let inputs = [
        ("experiments/images/changed.ceru", "37\n40\n-21\n"),
        ("experiments/images/channel.ceru", "0\n5\n7\n"),
        (
            "experiments/images/display.ceru",
            "[\"月曜\", \"火曜\"]\n[\"月曜\", \"風\\n雨\"]\n",
        ),
        ("experiments/images/joined.ceru", "Cerune\nCerune!\n"),
        (
            "experiments/images/label.ceru",
            "桜\0\r\n\n6\n161\ntrue\ntrue\nfalse\n",
        ),
        ("experiments/images/labels.ceru", "雲\n青空!\n"),
        (
            "experiments/images/levels.ceru",
            "255\ntrue\n18446744073709551615\n",
        ),
        ("experiments/images/sky.ceru", "青空\n雲\n青空\n"),
        ("experiments/images/triangular.ceru", "0\n55\n"),
        (
            "examples/packet_counter.ceru",
            "packet counter\n9223372036854775808\n9223372036854775809\n1\n3\ntrue\n9\ntrue\n受信\0\r\n\n",
        ),
    ];
    let cases = inputs
        .into_iter()
        .map(|(path, expected)| {
            let text = fs::read_to_string(root.join(path))
                .unwrap()
                .replace("\r\n", "\n");
            digest.update(path);
            digest.update([0]);
            digest.update(&text);
            digest.update([0]);
            (expected, text)
        })
        .collect();
    assert_eq!(
        digest
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
        "3dd164751896053d255081b1447f0b354dbfca122c03663bbc3a8d13e428dc4e",
        "keep the inputs from v0.12.0"
    );
    cases
}

#[test]
#[ignore = "requires the released v0.12.0 compiler at CERUNE_V012_BIN"]
fn released_images_and_rebuilds_match_the_source() {
    let old = std::path::PathBuf::from(std::env::var_os("CERUNE_V012_BIN").unwrap());
    let new = Path::new(NEW);
    assert!(old.is_absolute() && old.is_file());
    assert_ne!(old.canonicalize().unwrap(), new.canonicalize().unwrap());
    assert_eq!(
        success(&Workspace::new(), &old, &["--version"]),
        b"cerune 0.12.0\n"
    );
    check_hours(&old, true);
    check_packaged_next(&old, new);
    for (expected, source) in examples() {
        let w = Workspace::new();
        let file = w.put("sample.ceru", &source);
        let replay = |bin: &Path, args: &[&str]| {
            let mut flags = args.to_vec();
            flags.extend(["--trace", "events.jsonl"]);
            assert_eq!(
                success(&w, bin, &flags),
                expected.as_bytes(),
                "{args:?} {source}"
            );
            let events = w.0.join("events.jsonl");
            let data = fs::read(&events).unwrap();
            fs::remove_file(events).unwrap();
            data
        };
        let trace = replay(&old, &["run", "sample.ceru"]);
        assert_eq!(replay(new, &["run", "sample.ceru"]), trace);
        for route in ["ir", "vm"] {
            save(&w, &old, route, "sample.ceru", &format!("old.{route}"));
            save(&w, new, route, "sample.ceru", &format!("new.{route}"));
        }
        fs::remove_file(file).unwrap();
        for route in ["ir", "vm"] {
            for (bin, writer) in [(old.as_path(), "old"), (new, "old"), (new, "new")] {
                assert_eq!(
                    replay(bin, &["run-image", route, &format!("{writer}.{route}")]),
                    trace,
                    "{route} {writer} {source}"
                );
            }
        }
    }
}
