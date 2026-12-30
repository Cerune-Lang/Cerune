use sha2::{Digest, Sha256};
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
fn send(message: string) -> void {
    print(message);
    flush();
}
send("ready");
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
fn saved_arguments_preserve_values_limits_and_stdin_permissions() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let list = include_str!("../../examples/arguments/list.ceru");
    std::fs::write(dir.join("list.ceru"), list).unwrap();
    let build = |route: &str, file: &str, name: &str| {
        let out = pipe(
            dir,
            &["build", route, file, "--include-sources", "-o", name],
            b"",
        );
        assert!(out.status.success(), "{out:?}");
        std::fs::read(dir.join(name)).unwrap()
    };
    let mixed = r#"import "std:env" as env;
import "std:io" as io;
print(env::arg_count());
print(io::read_line(4));
print(env::arg(0));"#;
    std::fs::write(dir.join("mixed.ceru"), mixed).unwrap();
    for route in ["ir", "vm"] {
        let image = build(route, "list.ceru", route);
        for (args, expected, code) in [
            (&[][..], "0\nend\n", ""),
            (&["--", ""], "1\n[\"\"]\n0\nend\n", ""),
            (
                &["--argument-byte-limit", "3", "--", "海"],
                "1\n[\"海\"]\n3\nend\n",
                "",
            ),
            (
                &["--", "--allow-stdin", "--", "--trace"],
                "3\n[\"--allow-stdin\"]\n13\n[\"--\"]\n2\n[\"--trace\"]\n7\nend\n",
                "",
            ),
            (
                &["--argument-count-limit", "1", "--", "a", "secret"],
                "",
                "count-limit-exceeded",
            ),
            (
                &["--argument-byte-limit", "2", "--", "海"],
                "",
                "byte-limit-exceeded",
            ),
        ] {
            let baseline = pipe(dir, &[&["run", "list.ceru"][..], args].concat(), b"");
            assert_eq!(baseline.status.success(), code.is_empty());
            assert_eq!(baseline.stdout, expected.as_bytes());
            assert!(String::from_utf8_lossy(&baseline.stderr).contains(code));
            let run = pipe(dir, &[&["run-image", route, route][..], args].concat(), b"");
            assert_eq!(run.status, baseline.status);
            assert_eq!(run.stdout, baseline.stdout);
            assert_eq!(run.stderr, baseline.stderr);
            if code.is_empty() {
                let piped = pipe(
                    dir,
                    &[&["run-image", route, "--image-stdin"][..], args].concat(),
                    &image,
                );
                assert!(piped.status.success() && piped.stderr.is_empty());
                assert_eq!(piped.stdout, baseline.stdout);
            }
        }
        assert_eq!(std::fs::read(dir.join(route)).unwrap(), image);
        let name = format!("mixed.{route}");
        build(route, "mixed.ceru", &name);
        let denied = pipe(
            dir,
            &[
                "run-image",
                route,
                &name,
                "--diagnostic-format",
                "runtime-v1",
                "--",
                "--allow-stdin",
            ],
            b"",
        );
        assert!(!denied.status.success());
        assert_eq!(denied.stdout, b"1\n");
        assert!(String::from_utf8_lossy(&denied.stderr).contains("code=unconfigured"));
        let connected = pipe(
            dir,
            &[
                "run-image",
                route,
                &name,
                "--allow-stdin",
                "--",
                "--allow-stdin",
            ],
            b"a\n",
        );
        assert!(connected.status.success() && connected.stderr.is_empty());
        assert_eq!(
            connected.stdout,
            b"1\nLine{text: \"a\\n\"}\nValue{text: \"--allow-stdin\"}\n"
        );
    }
}

#[test]
fn saved_argument_failures_keep_prior_output_location_and_trace() {
    for (index, code) in [(-1, "invalid-index"), (0, "budget-exceeded")] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let source = format!(
            r#"import "std:env" as env; print("before"); print(env::arg({index})); print("after");"#
        );
        std::fs::write(dir.join("read.ceru"), source).unwrap();
        let run = |args: &[&str], trace: bool| {
            let mut args = args.to_vec();
            if trace {
                args.extend(["--trace", "events"]);
            }
            args.extend(["--diagnostic-format", "runtime-v1", "--", "SECRET"]);
            let out = pipe(dir, &args, b"");
            assert!(!out.status.success());
            assert_eq!(out.stdout, b"before\n");
            let error = String::from_utf8(out.stderr).unwrap();
            assert!(
                error.contains(code) && error.contains("node=") && error.contains("bytes="),
                "{error}"
            );
            assert!(!error.contains("SECRET"));
            let log = trace.then(|| {
                let file = dir.join("events");
                let log = std::fs::read_to_string(&file).unwrap();
                std::fs::remove_file(file).unwrap();
                assert!(!log.contains("SECRET"));
                log
            });
            (out.status, error, log)
        };
        let baseline = run(&["run", "read.ceru", "--string-heap-limit", "5"], true);
        for route in ["ir", "vm"] {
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
                    route,
                ],
                b"",
            );
            assert!(build.status.success(), "{build:?}");
        }
        std::fs::remove_file(dir.join("read.ceru")).unwrap();
        for route in ["ir", "vm"] {
            let args = ["run-image", route, route];
            assert_eq!(run(&args, true), baseline);
            let plain = run(&args, false);
            assert_eq!((plain.0, &plain.1), (baseline.0, &baseline.1));
        }
    }
}

#[test]
fn pass_images_between_processes_without_files() {
    const CAPTURE: &str = include_str!("../../examples/runtime_capture.ceru");
    const CONDITIONS: &str = include_str!("../../examples/runtime_conditions.ceru");

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for (src, ok) in [
        (CAPTURE, true),
        (CONDITIONS, true),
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
            if [CAPTURE, CONDITIONS].contains(&src) {
                let checked = pipe(
                    dir,
                    &["inspect-image", route, "--image-stdin", "--json"],
                    &build.stdout,
                );
                assert!(
                    checked.status.success() && checked.stderr.is_empty(),
                    "{checked:?}"
                );
                let report: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
                assert_eq!(
                    report["format_version"],
                    if route == "ir" { 71 } else { 64 }
                );
                assert_eq!(report["operations"], serde_json::json!(["stdout.print"]));
                let files = &report["sources"]["files"];
                assert_eq!(files[0]["name"], "<stdin>");
                assert_eq!(files[1]["kind"]["module"], "std:runtime");
                assert_eq!(files[2]["kind"]["module"], "std:result");
            }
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
fn changed_standard_source_suggests_rebuilding_without_printing_image_data() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    for route in ["ir", "vm"] {
        let built = pipe(
            dir,
            &[
                "build",
                route,
                "--source-stdin",
                "--include-sources",
                "--stdout",
            ],
            br#"import "std:num" as num; print(num::parse_i64("33"));"#,
        );
        assert!(built.status.success(), "{:?}", built.stderr);
        let mut image: serde_json::Value = serde_json::from_slice(&built.stdout).unwrap();
        let module = &mut image["imports"][0];
        assert_eq!(module["name"], "std:num");
        // Keep every recorded call span valid so the VM checks the module text itself.
        let original = module["text"].as_str().unwrap();
        module["text"] = format!("{original}\n// PRIVATE_CONTENT").into();
        let changed = serde_json::to_vec(&image).unwrap();
        for command in ["run-image", "inspect-image"] {
            let args = [command, route, "--image-stdin"];
            let rejected = pipe(dir, &args, &changed);
            assert!(!rejected.status.success() && rejected.stdout.is_empty());
            let message = String::from_utf8(rejected.stderr).unwrap();
            assert!(message.contains("standard module version or text differs"));
            assert!(message.contains("Rebuild the image from trusted source files"));
            assert!(!message.contains("PRIVATE_CONTENT"));
            let valid = pipe(dir, &args, &built.stdout);
            assert!(valid.status.success() && valid.stderr.is_empty());
            if command == "run-image" {
                assert_eq!(valid.stdout, b"Value{value: 33}\n");
            }
        }
    }
}

#[test]
fn image_source_limits_do_not_mistake_a_split_character_for_invalid_utf8() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let limit = cerune_lang::ir::image::MAX_SOURCE_BYTES;
    for route in ["ir", "vm"] {
        let args = [
            "build",
            route,
            "--source-stdin",
            "--include-sources",
            "--stdout",
        ];
        let program = |length: usize| format!("//{}月", " ".repeat(length - 5));
        let exact = pipe(dir, &args, program(limit).as_bytes());
        assert!(
            exact.status.success() && !exact.stdout.is_empty(),
            "{:?}",
            exact.stderr
        );
        let too_long = pipe(dir, &args, program(limit + 2).as_bytes());
        assert!(!too_long.status.success() && too_long.stdout.is_empty());
        let diagnostic = String::from_utf8_lossy(&too_long.stderr);
        assert!(
            diagnostic.contains("source too large") && diagnostic.contains("32768"),
            "{diagnostic}"
        );
        let invalid = pipe(dir, &args, b"//\xff");
        assert!(!invalid.status.success() && invalid.stdout.is_empty());
        assert!(String::from_utf8_lossy(&invalid.stderr).contains("UTF-8"));
    }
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

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    output.stdout
}

#[path = "image_release.rs"]
mod image_release;
#[path = "inspect_image.rs"]
mod inspect_image;
