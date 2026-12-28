use super::{Path, Workspace};

const LINUX: &str = "x86_64-unknown-linux-gnu";

fn check(out: std::process::Output, reason: &str, site: &str) {
    let message = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{message}");
    assert!(
        message.contains(reason) && message.contains(site),
        "{message}"
    );
}

#[test]
fn emitters_locate_the_users_call_even_when_the_module_calls_a_private_helper() {
    let w = Workspace::new();
    let source = w.put(
        "main.ceru",
        "import \"std:net::tcp::task\" as jobs;\nresult: = jobs::poll(17u64);\n",
    );
    for command in [
        "emit-c",
        "emit-llvm",
        "emit-qbe",
        "emit-wat",
        "emit-lir",
        "emit-asm",
        "emit-obj",
        "observe",
    ] {
        let mut flags = vec!["-o", "out"];
        if command != "emit-wat" {
            flags.extend(["--target", LINUX]);
        }
        check(
            w.cli(command, &source, &flags),
            "cannot execute asynchronous tasks",
            "main.ceru:2:11",
        );
        assert!(!w.0.join("out").exists());
    }
}

#[test]
fn native_checks_executor_calls_before_requesting_or_opening_archives() {
    let w = Workspace::new();
    for (source, site, reason) in [
        (
            "network/scoped_receive.ceru",
            "scoped_receive.ceru:18:18",
            "asynchronous tasks",
        ),
        (
            "network/async_echo.ceru",
            "async_echo.ceru:10:9",
            "asynchronous tasks",
        ),
        (
            "process_execution/async_registered.ceru",
            "async_registered.ceru:8:15",
            "asynchronous tasks",
        ),
        (
            "ffi/dynamic.ceru",
            "dynamic.ceru:5:11",
            "registered C functions",
        ),
        ("ffi/hypot.ceru", "at 4:11", "registered C functions"),
        ("ffi/pid_posix.ceru", "at 6:11", "registered C functions"),
        ("ffi/pid_windows.ceru", "at 6:11", "registered C functions"),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(source);
        let out = w.cli(
            "build",
            Path::new("native"),
            &[
                path.to_str().unwrap(),
                "--target",
                LINUX,
                "--linker",
                env!("CARGO_BIN_EXE_cerune"),
                "--tcp-runtime",
                "missing.a",
                "--ssa",
                "-o",
                "unused",
            ],
        );
        check(out, reason, site);
        assert!(!w.0.join("unused").exists());
    }
}

#[test]
fn top_level_extern_call_retains_its_own_location() {
    let w = Workspace::new();
    let file = w.put(
        "direct.ceru",
        "extern \"C\" fn hypot(x: f64, y: f64) -> f64;\nprint(hypot(3.0f64, 4.0f64));\n",
    );
    check(
        w.cli("emit-asm", &file, &["--target", LINUX]),
        "registered C functions",
        "at 2:7",
    );
}

#[test]
fn unused_import_keeps_the_primitive_location() {
    let w = Workspace::new();
    let source = w.put(
        "main.ceru",
        "import \"std:net::tcp::task\" as jobs;\nprint(false);\n",
    );
    check(
        w.cli("emit-c", &source, &[]),
        "cannot execute asynchronous tasks",
        "std:net::tcp::task:",
    );
}
