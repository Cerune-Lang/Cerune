use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn pipe(dir: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cerune"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn pass_images_between_processes_without_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for (src, ok) in [
        (include_str!("../../experiments/images/display.ceru"), true),
        (
            include_str!("../../experiments/images/optional_byte.ceru"),
            true,
        ),
        (
            "a: [string] = array_copy([concat(\"青\", \"空\")]);\nprint(a);\nprint(a[1]);\n",
            false,
        ),
    ] {
        let baseline = pipe(
            dir,
            &["run", "--source-stdin", "--diagnostic-format", "runtime-v1"],
            src.as_bytes(),
        );
        assert_eq!(baseline.status.success(), ok);
        if !ok {
            assert_eq!(baseline.stdout, "[\"青空\"]\n".as_bytes());
            assert!(
                String::from_utf8_lossy(&baseline.stderr).contains("array-index-out-of-bounds")
            );
        }
        for route in ["ir", "vm"] {
            let build = pipe(
                dir,
                &[
                    "build",
                    route,
                    "--source-stdin",
                    "--include-sources",
                    "--stdout",
                ],
                src.as_bytes(),
            );
            assert!(
                build.status.success() && build.stderr.is_empty(),
                "{:?}",
                build.stderr
            );
            let image: serde_json::Value = serde_json::from_slice(&build.stdout).unwrap();
            assert_eq!(image["source_text"], src);
            let args = [
                "run-image",
                route,
                "--image-stdin",
                "--diagnostic-format",
                "runtime-v1",
            ];
            let run = pipe(dir, &args, &build.stdout);
            assert_eq!(run.status, baseline.status);
            assert_eq!(run.stdout, baseline.stdout);
            assert_eq!(run.stderr, baseline.stderr);
            let mut invalid = build.stdout;
            invalid.push(b'x');
            let bad = pipe(dir, &args, &invalid);
            assert!(!bad.status.success() && bad.stdout.is_empty());
        }
    }
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
}

#[test]
fn pipe_modes_require_explicit_source_sharing_and_bounded_input() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let args = [
        "build",
        "vm",
        "--source-stdin",
        "--include-sources",
        "--stdout",
    ];
    let max = cerune_lang::ir::image::MAX_SOURCE_BYTES;
    for (flags, input) in [
        (&args[..], vec![b' '; max + 1]),
        (&args[..], vec![0xff]),
        (&["build", "vm", "--source-stdin", "--stdout"][..], vec![]),
        (
            &[
                "build",
                "ir",
                "--source-stdin",
                "--include-sources",
                "-o",
                "image",
            ][..],
            vec![],
        ),
        (&["run-image", "ir", "--image-stdin", "image"][..], vec![]),
    ] {
        let result = pipe(dir, flags, &input);
        assert!(
            !result.status.success() && result.stdout.is_empty(),
            "{flags:?}"
        );
    }
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
}
