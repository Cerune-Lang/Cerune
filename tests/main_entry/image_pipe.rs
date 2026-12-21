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
fn saved_line_input_requires_a_runtime_connection_and_matches_source() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let source = r#"import "std:io" as io;
print("ready");
print(io::read_line(6));
print(io::read_line(6));
print(io::read_line(6));
"#;
    std::fs::write(dir.join("read.ceru"), source).unwrap();
    let diagnostic = ["--diagnostic-format", "runtime-v1"];
    let run = |args: &[&str], input: &[u8], record: bool| {
        let mut flags = args.to_vec();
        flags.extend(diagnostic);
        if record {
            flags.extend(["--trace", "events"]);
        }
        let out = pipe(dir, &flags, input);
        let events = record.then(|| {
            let file = dir.join("events");
            let data = std::fs::read(&file).unwrap();
            std::fs::remove_file(file).unwrap();
            data
        });
        (out.status, out.stdout, out.stderr, events)
    };
    for route in ["ir", "vm"] {
        let build = pipe(
            dir,
            &[
                "build",
                route,
                "read.ceru",
                "--include-sources",
                "-o",
                route,
            ],
            b"",
        );
        assert!(build.status.success(), "{build:?}");
        let image = std::fs::read(dir.join(route)).unwrap();
        let denied = run(&["run-image", route, route], b"", true);
        assert!(!denied.0.success());
        assert_eq!(denied.1, b"ready\n");
        assert!(
            String::from_utf8_lossy(&denied.2).contains("code=unconfigured limit=6 consumed=0")
        );
        assert_eq!(
            run(&["run-image", route, "--image-stdin"], &image, true),
            denied
        );
        for args in [
            &["run-image", route, "--image-stdin", "--allow-stdin"][..],
            &["run-image", route, route, "--allow-stdin", "--allow-stdin"],
        ] {
            let out = pipe(dir, args, b"");
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(String::from_utf8_lossy(&out.stderr).contains("--allow-stdin"));
        }
    }
    for (data, output, reason) in [
        (b"".as_slice(), "End{}\nEnd{}\nEnd{}\n", ""),
        (b"\n", "Line{text: \"\\n\"}\nEnd{}\nEnd{}\n", ""),
        (
            "海\0\r\nX".as_bytes(),
            "Line{text: \"海\\0\\r\\n\"}\nLine{text: \"X\"}\nEnd{}\n",
            "",
        ),
        (b"abcdef", "Line{text: \"abcdef\"}\nEnd{}\nEnd{}\n", ""),
        (b"abcde\r\n", "", "code=limit-exceeded limit=6 consumed=7"),
        (
            b"ok\nhide\xff",
            "Line{text: \"ok\\n\"}\n",
            "code=invalid-utf8 limit=6 consumed=5",
        ),
    ] {
        let expected = run(&["run", "read.ceru"], data, true);
        assert_eq!(expected.0.success(), reason.is_empty());
        assert_eq!(expected.1, format!("ready\n{output}").as_bytes());
        assert!(String::from_utf8_lossy(&expected.2).contains(reason));
        assert!(!String::from_utf8_lossy(&expected.2).contains("hide"));
        for route in ["ir", "vm"] {
            let args = ["run-image", route, route, "--allow-stdin"];
            assert_eq!(run(&args, data, true), expected);
            let plain = run(&args, data, false);
            assert_eq!(
                (&plain.0, &plain.1, &plain.2),
                (&expected.0, &expected.1, &expected.2)
            );
        }
    }
    let expected = run(&["run", "read.ceru", "--string-heap-limit", "5"], b"", true);
    assert!(!expected.0.success());
    assert!(
        String::from_utf8_lossy(&expected.2).contains("code=budget-exceeded limit=6 consumed=0")
    );
    for route in ["ir", "vm"] {
        let path = format!("{route}.small");
        let build = pipe(
            dir,
            &[
                "build",
                route,
                "read.ceru",
                "--include-sources",
                "--string-heap-limit",
                "5",
                "-o",
                &path,
            ],
            b"",
        );
        assert!(build.status.success(), "{build:?}");
        assert_eq!(
            run(&["run-image", route, &path, "--allow-stdin"], b"", true),
            expected
        );
    }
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
