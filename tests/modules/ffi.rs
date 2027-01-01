use super::Workspace;
use serde_json::json;
#[path = "../support/ffi.rs"]
pub(super) mod probe;

const ROUTES: &[(&str, &[&str])] = &[
    ("run", &[]),
    ("run-ir", &[]),
    ("run-mir", &[]),
    ("run-mir", &["--ssa"]),
    ("run-vm", &[]),
];

#[test]
fn extern_c_checks_calls_and_records_origins() {
    let w = Workspace::new();
    let lib = probe::build(&w.0);
    let program = w.put("main.ceru", include_str!("../../examples/ffi/mixed.ceru"));
    let entry = |name: &str, args: &[&str], result: &str| {
        json!({
            "name":name,"symbol":name,"library":lib,"abi":"C","parameters":args,"result":result
        })
    };
    let reg = |name: &str, ret: &str| {
        w.put(
            name,
            &json!({"schema":"cerune-ffi-v1","functions":[
                entry("count_calls",&[],"u64"),entry("mark",&[],"void"),
                entry("mixed",&["i8","u16","i32","u64","f32","f64"],ret)
            ]})
            .to_string(),
        )
    };
    let cfg = reg("functions.json", "f64");
    let bad = reg("mismatch.json", "f32");
    let mut expected_failure = None;
    let mut expected_events = None;
    for (index, &(route, flags)) in ROUTES.iter().enumerate() {
        let mut options = flags.to_vec();
        options.extend(["--ffi-config", cfg.to_str().unwrap()]);
        let output = w.cli(route, &program, &options);
        assert!(output.status.success(), "{route}: {output:?}");
        assert_eq!(
            std::str::from_utf8(&output.stdout).unwrap(),
            "0\n7.75\n2\n",
            "{route}"
        );
        let path = w.0.join(format!("trace-{index}.jsonl"));
        options.extend(["--trace", path.to_str().unwrap()]);
        let traced = w.cli(route, &program, &options);
        assert!(traced.status.success(), "{route}: {traced:?}");
        assert_eq!(traced.stdout, output.stdout);
        let trace = std::fs::read_to_string(path).unwrap();
        assert!(
            !trace.contains("7.75") && !trace.contains("probe."),
            "{trace}"
        );
        let events = trace
            .lines()
            .filter(|line| line.contains("mixed"))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert_eq!(events.len(), 2, "{trace}");
        assert_eq!(expected_events.get_or_insert(events.clone()), &events);
        let mut options = flags.to_vec();
        options.extend([
            "--ffi-config",
            bad.to_str().unwrap(),
            "--diagnostic-format",
            "runtime-v1",
        ]);
        let output = w.cli(route, &program, &options);
        assert!(!output.status.success(), "{route}");
        assert_eq!(output.stdout, b"0\n");
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(
            message.contains("ffi-signature-mismatch"),
            "{route}: {message}"
        );
        assert_eq!(expected_failure.get_or_insert(message.clone()), &message);
        let out = w.cli(route, &program, flags);
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("ffi-unconfigured"),
            "{route}: {out:?}"
        );
    }
    for command in [
        "emit-c",
        "emit-llvm",
        "emit-wat",
        "emit-qbe",
        "emit-lir",
        "emit-asm",
    ] {
        let flags = if command == "emit-wat" {
            &[][..]
        } else {
            &["--target", "x86_64-unknown-linux-gnu"][..]
        };
        let out = w.cli(command, &program, flags);
        assert!(!out.status.success() && out.stdout.is_empty(), "{command}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("cannot call registered C functions"),
            "{command}: {out:?}"
        );
    }
    for command in ["emit-ir", "emit-mir", "emit-bytecode"] {
        let out = w.cli(command, &program, &[]);
        assert!(out.status.success(), "{command}: {out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            text.contains("extern") && text.contains("mixed"),
            "{command}: {text}"
        );
    }
}

#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    any(
        windows,
        target_os = "macos",
        all(target_os = "linux", target_env = "gnu")
    )
))]
#[test]
fn os_process_id_matches_the_spawned_process_with_and_without_tracing() {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    #[cfg(windows)]
    let (source, binding, symbol, result, library) = (
        include_str!("../../examples/ffi/pid_windows.ceru"),
        "kernel32::GetCurrentProcessId",
        "GetCurrentProcessId",
        "u32",
        PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/kernel32.dll"),
    );
    #[cfg(unix)]
    let (source, binding, symbol, result) = (
        include_str!("../../examples/ffi/pid_posix.ceru"),
        "posix::getpid",
        "getpid",
        "i32",
    );
    #[cfg(target_os = "macos")]
    // dyld may serve this install name from its shared cache.
    let library = PathBuf::from("/usr/lib/libSystem.B.dylib");
    #[cfg(target_os = "linux")]
    let library = match std::env::var_os("CERUNE_TEST_LIBC") {
        Some(path) => {
            let path = PathBuf::from(path);
            assert!(
                path.is_absolute() && path.is_file(),
                "CERUNE_TEST_LIBC must be an absolute path to the system libc.so.6"
            );
            path
        }
        None => [
            PathBuf::from(format!("/lib/{}-linux-gnu", std::env::consts::ARCH)),
            PathBuf::from("/lib64"),
            PathBuf::from("/usr/lib"),
        ]
        .into_iter()
        .map(|dir| dir.join("libc.so.6"))
        .find(|file| file.is_file())
        .expect("set CERUNE_TEST_LIBC to the absolute path of the system libc.so.6"),
    };

    let w = Workspace::new();
    let entry = w.put("pid.ceru", source);
    #[cfg(windows)]
    let template = include_str!("../../examples/ffi/pid.windows.example.json");
    #[cfg(target_os = "linux")]
    let template = include_str!("../../examples/ffi/pid.linux.example.json");
    #[cfg(target_os = "macos")]
    let template = include_str!("../../examples/ffi/pid.macos.example.json");
    let mut registration: serde_json::Value = serde_json::from_str(template).unwrap();
    let function = &mut registration["functions"][0];
    assert_eq!(function["name"], binding);
    assert_eq!(function["symbol"], symbol);
    assert_eq!(function["parameters"], json!([]));
    assert_eq!(function["result"], result);
    // CI and local installations can have different Windows roots or libc paths.
    function["library"] = json!(library);
    let config = w.put("pid.json", &registration.to_string());
    let mut expected = None;
    for (index, &(route, flags)) in ROUTES.iter().enumerate() {
        let trace = w.0.join(format!("pid-{index}.jsonl"));
        for observe in [false, true] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
            cmd.current_dir(&w.0)
                .arg(route)
                .arg(&entry)
                .args(flags)
                .arg("--ffi-config")
                .arg(&config);
            if observe {
                cmd.arg("--trace").arg(&trace);
            }
            // Each invocation gets its own PID. Only the call site is shared.
            let (pid, out) = super::process::bounded_output_with_pid(
                &mut cmd,
                &w.0,
                route,
                Duration::from_secs(30),
                Stdio::null(),
            )
            .unwrap();
            assert!(
                out.status.success() && out.stderr.is_empty(),
                "{route}: {out:?}"
            );
            assert_eq!(out.stdout, format!("{pid}\n").as_bytes(), "{route}");
        }
        let events: Vec<_> = std::fs::read_to_string(trace)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str::<serde_json::Value>(s).unwrap())
            .filter(|e| e["event"] == "ffi")
            .collect();
        assert_eq!(events.len(), 1, "{route}");
        let call = &events[0];
        assert_eq!(call["status"], "ok");
        assert_eq!(call["binding"], 0);
        assert_eq!(call["argument_count"], 0);
        assert!(call["node"].is_number());
        let start = source.rfind(symbol).unwrap();
        assert_eq!(call["start"], start);
        assert_eq!(call["end"], start + symbol.len() + 2);
        assert_eq!(expected.get_or_insert(events.clone()), &events, "{route}");
    }
}

#[test]
fn extern_groups_keep_function_sites_and_exact_host_names() {
    let source = r#"extern "C" from "calc_2" {fn size()->u32;fn next(x:u32)->u32;}
from: u32 = size();
print(next(from));"#;
    let hir = cerune_lang::compile_to_ir(source).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
    let lowered = cerune_lang::mir::ssa::lower(&ssa).unwrap();
    let formatted = cerune_lang::format::format(source, Default::default()).unwrap();
    assert!(
        formatted
            .contains("from \"calc_2\" {\n    fn size() -> u32;\n    fn next(x: u32) -> u32;\n}"),
        "{formatted}"
    );
    assert_eq!(
        cerune_lang::format::format(&formatted, Default::default()).unwrap(),
        formatted
    );
    for (i, name) in ["size", "next"].iter().enumerate() {
        let f = &hir.function_definitions[i];
        let start = source.find(&format!("fn {name}")).unwrap();
        assert_eq!(f.span.start(), start);
        assert_eq!(f.span.end(), start + source[start..].find(';').unwrap() + 1);
        let registration = format!("calc_2::{name}");
        assert_eq!(f.external.as_ref(), Some(&registration));
        assert_eq!(lowered.program.functions[i].external, f.external);
        for text in [
            cerune_lang::compile_to_ir_text(source).unwrap(),
            cerune_lang::compile_to_bytecode_text(source).unwrap(),
        ] {
            assert!(text.contains(&registration), "{text}");
        }
    }
}

#[test]
fn extern_groups_reject_ambiguous_or_unregistrable_declarations() {
    let compile = cerune_lang::compile_to_ir;
    for source in [
        r#"extern "C" from posix { fn a() -> void; }"#,
        r#"extern "C" from "" { fn a() -> void; }"#,
        r#"extern "C" from "a::b" { fn a() -> void; }"#,
        r#"extern "C" from "../b" { fn a() -> void; }"#,
        r#"extern "C" from "1a" { fn a() -> void; }"#,
        r#"extern "C" from "bad\nname" { fn a() -> void; }"#,
        r#"extern "C" from "a" {}"#,
        r#"extern "C" from "a" { fn main() -> void; }"#,
        r#"extern "C" from "a" { fn f<T>(x: T) -> void; }"#,
        r#"extern "C" from "a" { fn f() -> void {} }"#,
        r#"extern "C" from "a" { fn f(x: string) -> u64; }"#,
        r#"extern "C" from "a" { fn f() -> void; fn f() -> void; }"#,
        r#"extern "C" from "a" { fn f() -> void; } extern "C" from "b" { fn f() -> void; }"#,
        r#"extern "C" from "a" { fn f() -> void;"#,
        r#"extern "C" from "a" { print(0); }"#,
    ] {
        assert!(compile(source).is_err(), "{source}");
    }
    let declaration = |n| {
        format!(
            r#"extern "C" from "{}" {{ fn x() -> void; }}"#,
            "g".repeat(n)
        )
    };
    assert!(compile(&declaration(253)).is_ok());
    assert!(compile(&declaration(254)).is_err());
}

#[test]
fn external_declarations_are_concrete_and_preserve_the_registration_name() {
    let w = Workspace::new();
    let lib = probe::build(&w.0);
    w.put("lib.ceru", r#"pub extern "C" fn identity(n: u64) -> u64;"#);
    let p = w.put(
        "main.ceru",
        r#"import "lib.ceru" as api;
        extern: u64 = 18446744073709551615u64;
        print(api::identity(extern));
        print(100u64 - api::identity(api::identity(7u64)));"#,
    );
    let cfg=w.put("aliases.json",&json!({
        "schema":"cerune-ffi-v1","functions":[{"name":"identity","symbol":"echo_u64","library":lib,
        "abi":"C","parameters":["u64"],"result":"u64"}]
    }).to_string());
    for &(route, flags) in ROUTES {
        let mut options = flags.to_vec();
        options.extend(["--ffi-config", cfg.to_str().unwrap()]);
        let out = w.cli(route, &p, &options);
        assert!(out.status.success(), "{route}: {out:?}");
        assert_eq!(out.stdout, b"18446744073709551615\n93\n");
    }
    for item in [
        r#"extern "C" fn main() -> void;"#,
        r#"extern "C" fn x<T>(n:T) -> T;"#,
        r#"extern "C" fn x(n:string)->i32;"#,
        r#"extern "C" fn x(n:f64)->bool;"#,
        r#"extern "C" fn x(n:i64)->i64 { return n; }"#,
        r#"extern "C" fn x(n:i32)->i32; print(x(1u32));"#,
        r#"extern "unknown" fn x()->void;"#,
    ] {
        assert!(cerune_lang::compile_to_ir(item).is_err(), "{item}");
    }
    let source = include_str!("../../examples/ffi/hypot.ceru");
    let program = cerune_lang::compile_to_ir(source).unwrap();
    let mir = cerune_lang::mir::lower(&program).unwrap();
    let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
    let lowered = cerune_lang::mir::ssa::lower(&ssa).unwrap();
    assert_eq!(
        lowered.program.functions[0].external.as_deref(),
        Some("hypot")
    );
    let formatted = cerune_lang::format::format(source, Default::default()).unwrap();
    assert!(formatted.contains("extern \"C\" fn hypot"), "{formatted}");
}

#[test]
fn dynamic_calls_share_grants_with_static_calls_and_keep_going() {
    let w = Workspace::new();
    let lib = probe::build(&w.0);
    let cfg=w.put("ffi.json",&json!({"schema":"cerune-ffi-v1","functions":[
        {"name":"integer","library":lib,"symbol":"echo_u64","parameters":["u64"],"result":"u64","abi":"C"},
        {"name":"count_calls","library":lib,"symbol":"count_calls","parameters":[],"result":"u64","abi":"C"},
        {"name":"mark","library":lib,"symbol":"mark","parameters":[],"result":"void","abi":"C"},
        {"name":"absent","library":lib,"symbol":"missing","parameters":[],"result":"void","abi":"C"},
        {"name":"load","library":w.0.join("gone.dll"),"symbol":"missing","parameters":[],"result":"void","abi":"C"}
    ]}).to_string());
    let source = r#"import "std:ffi" as ffi;
extern "C" fn count_calls() -> u64;
fn pick(borrow items: [ffi::Value]) -> ffi::Outcome {
    return ffi::call(concat("inte", "ger"), borrow items[0..1]);
}
values: = [ffi::Value::Void {}, ffi::Value::U64 {value: 18446744073709551615u64}, ffi::Value::I64 {value: 42i64}];
print(ffi::call("private_alias", borrow values[1..2]).status);
print(ffi::call("integer", borrow values[0..1]).status);
print(ffi::call("integer", borrow values[2..3]).status);
print(ffi::call("integer", borrow values[1..3]).status);
print(ffi::call("absent", borrow values[1..1]).status);
print(ffi::call("load", borrow values[3..3]).status);
print(count_calls());
selected: = array_copy(values);
print(pick(borrow selected[1..3]).value);
print(ffi::call("mark", borrow values[0..0]).value);
print(count_calls());
"#;
    let p = w.put("mixed.ceru", source);
    let mut expected = None;
    for (index, &(route, flags)) in ROUTES.iter().enumerate() {
        let mut options = flags.to_vec();
        options.extend(["--ffi-config", cfg.to_str().unwrap()]);
        let plain = w.cli(route, &p, &options);
        assert!(
            plain.status.success(),
            "{route}: {}",
            String::from_utf8_lossy(&plain.stderr)
        );
        assert_eq!(
            std::str::from_utf8(&plain.stdout).unwrap(),
            concat!(
                "Unregistered{}\nSignatureMismatch{}\nSignatureMismatch{}\nSignatureMismatch{}\n",
                "MissingSymbol{}\nLoadFailed{}\n0\nU64{value: 18446744073709551615}\nVoid{}\n2\n"
            ),
            "{route}"
        );
        let path = w.0.join(format!("dynamic-{index}.jsonl"));
        options.extend(["--trace", path.to_str().unwrap()]);
        let out = w.cli(route, &p, &options);
        assert!(out.status.success(), "{route}: {out:?}");
        assert_eq!(out.stdout, plain.stdout);
        let trace = std::fs::read_to_string(path).unwrap();
        assert!(
            !trace.contains("private_alias")
                && !trace.contains("18446744073709551615")
                && !trace.contains("probe."),
            "{trace}"
        );
        let events: Vec<_> = trace
            .lines()
            .map(|s| serde_json::from_str::<serde_json::Value>(s).unwrap())
            .filter(|e| e["event"] == "ffi")
            .collect();
        assert_eq!(events.len(), 10, "{trace}");
        assert_eq!(events[0]["status"], "ffi-unregistered");
        assert!(events[0]["binding"].is_null());
        assert_eq!(events[3]["argument_count"], 2);
        assert_eq!(events[7]["binding"], 0);
        assert_eq!(events[7]["status"], "ok");
        assert!(events[7]["node"].is_number());
        assert_eq!(events[7]["start"], source.find("ffi::call(concat").unwrap());
        assert_eq!(expected.get_or_insert(events.clone()), &events, "{route}");
    }
}

#[test]
fn dynamic_missing_configuration_is_an_observable_value() {
    let w = Workspace::new();
    let p = w.put(
        "dynamic.ceru",
        include_str!("../../examples/ffi/dynamic.ceru"),
    );
    for &(route, flags) in ROUTES {
        let mut options = flags.to_vec();
        options.extend(["--array-heap-limit", "0"]);
        let out = w.cli(route, &p, &options);
        assert!(out.status.success(), "{route}: {out:?}");
        assert_eq!(out.stdout, b"Unconfigured{}\nVoid{}\n");
    }
    for command in ["emit-ir", "emit-mir", "emit-bytecode"] {
        let out = w.cli(command, &p, &[]);
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("ffi.call"),
            "{command}"
        );
    }
}

#[test]
fn deferred_owned_output_reports_both_failures_before_the_next_cleanup() {
    let w = Workspace::new();
    let lib = probe::build(&w.0);
    let config = json!({"schema":"cerune-ffi-v1","functions":[
        {"name":"release_only","abi":"cerune-owned-v1","library":lib,"symbol":"copy_owned","release":"release_error","context":"private_context"},
        {"name":"both","abi":"cerune-owned-v1","library":lib,"symbol":"copy_owned","release":"release_error","context":"partial"},
        {"name":"count_calls","abi":"C","library":lib,"symbol":"count_calls","parameters":[],"result":"u64"},
        {"name":"count_releases","abi":"C","library":lib,"symbol":"count_releases","parameters":[],"result":"u64"}
    ]});
    let cfg = w.put("cleanup.json", &config.to_string());
    let source = r#"import "std:ffi" as ffi;
extern "C" fn count_calls() -> u64;
extern "C" fn count_releases() -> u64;
fn counts() -> void { print(count_calls()); print(count_releases()); }
fn inspect(name: string) -> void {
    bytes: = [80u8, 0u8, 255u8, 65u8];
    result: = ffi::call_bytes(name, borrow bytes, 4u64);
    print(result.status);
    print(result.code);
    print(result.release_called);
    print(result.release_code);
    print(array_len(result.bytes));
}
fn run(name: string) -> void {
    defer counts();
    defer inspect(name);
    counts();
}
run("release_only");
run("both");"#;
    let entry = w.put("cleanup.ceru", source);
    let mut baseline = None;
    for (i, &(route, flags)) in ROUTES.iter().enumerate() {
        let trace = w.0.join(format!("cleanup-{i}.jsonl"));
        let mut args = flags.to_vec();
        args.extend(["--ffi-config", cfg.to_str().unwrap()]);
        for traced in [false, true] {
            if traced {
                args.extend(["--trace", trace.to_str().unwrap()]);
            }
            let out = w.cli(route, &entry, &args);
            assert!(
                out.status.success(),
                "{route}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                String::from_utf8(out.stdout).unwrap(),
                "0\n0\nReleaseFailed{}\n0\ntrue\n-9\n4\n1\n1\n1\n1\nCallFailed{}\n-7\ntrue\n-9\n2\n2\n2\n"
            );
        }
        let text = std::fs::read_to_string(trace).unwrap();
        assert!(!text.contains("private_context") && !text.contains("probe."));
        let events: Vec<_> = text
            .lines()
            .map(|s| serde_json::from_str::<serde_json::Value>(s).unwrap())
            .filter(|e| e["event"] == "ffi-bytes")
            .collect();
        assert_eq!(events.len(), 2);
        for (event, (code, copied)) in events.iter().zip([(0, 4), (-7, 2)]) {
            assert_eq!(event["code"], code);
            assert_eq!(event["copied"], copied);
            assert_eq!(
                event["status"],
                if code == 0 {
                    "ffi-release-failed"
                } else {
                    "ffi-call-failed"
                }
            );
            assert_eq!(event["release_code"], -9);
            assert_eq!(event["start"], source.find("ffi::call_bytes").unwrap());
        }
        assert_eq!(baseline.get_or_insert(events.clone()), &events);
    }
}

#[test]
fn byte_calls_report_progress_and_lifetime_without_exposing_input() {
    let w = Workspace::new();
    let lib = probe::build(&w.0);
    let config = json!({"schema":"cerune-ffi-v1","functions":[
        {"name":"full","abi":"cerune-buffer-v1","library":lib,"symbol":"copy_buffer","context":"private_context"},
        {"name":"partial","abi":"cerune-owned-v1","library":lib,"symbol":"copy_owned","release":"release_output","context":"partial"},
        {"name":"count_calls","abi":"C","library":lib,"symbol":"count_calls","parameters":[],"result":"u64"},
        {"name":"count_releases","abi":"C","library":lib,"symbol":"count_releases","parameters":[],"result":"u64"}
    ]});
    let cfg = w.put("bytes.json", &config.to_string());
    let source = concat!(
        include_str!("../../examples/ffi/bytes.ceru"),
        r#"
extern "C" fn count_calls() -> u64;
extern "C" fn count_releases() -> u64;
print(count_calls());
print(count_releases());
"#
    );
    let p = w.put("bytes.ceru", source);
    let mut expected = None;
    for (index, &(route, flags)) in ROUTES.iter().enumerate() {
        let denied = w.0.join(format!("no-space-{index}.jsonl"));
        let mut limited = flags.to_vec();
        limited.extend([
            "--ffi-config",
            cfg.to_str().unwrap(),
            "--array-heap-limit",
            "31",
            "--trace",
            denied.to_str().unwrap(),
            "--diagnostic-format",
            "runtime-v1",
        ]);
        let stopped = w.cli(route, &p, &limited);
        assert!(!stopped.status.success() && stopped.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&stopped.stderr).contains("allocation-limit-exceeded"),
            "{route}: {stopped:?}"
        );
        assert!(
            !std::fs::read_to_string(denied)
                .unwrap()
                .contains("ffi-bytes")
        );
        let path = w.0.join(format!("bytes-{index}.jsonl"));
        let mut options = flags.to_vec();
        options.extend([
            "--ffi-config",
            cfg.to_str().unwrap(),
            "--array-heap-limit",
            "32",
        ]);
        let plain = w.cli(route, &p, &options);
        assert!(
            plain.status.success(),
            "{route}: {}",
            String::from_utf8_lossy(&plain.stderr)
        );
        assert_eq!(
            std::str::from_utf8(&plain.stdout).unwrap(),
            "Ok{}\nCerune{}\n0\n4\n[0, 255, 13, 10]\nfalse\nCallFailed{}\nC{}\n-7\n2\n[0, 255]\ntrue\n2\n1\n"
        );
        options.extend(["--trace", path.to_str().unwrap()]);
        let out = w.cli(route, &p, &options);
        assert!(out.status.success(), "{route}: {out:?}");
        assert_eq!(out.stdout, plain.stdout);
        let trace = std::fs::read_to_string(path).unwrap();
        assert!(
            !trace.contains("private_context")
                && !trace.contains("probe.")
                && !trace.contains("[0,255"),
            "{trace}"
        );
        let events: Vec<_> = trace
            .lines()
            .map(|s| serde_json::from_str::<serde_json::Value>(s).unwrap())
            .filter(|e| e["event"] == "ffi-bytes")
            .collect();
        assert_eq!(events.len(), 2, "{trace}");
        for (i, e) in events.iter().enumerate() {
            assert_eq!(e["binding"], i);
            assert_eq!(e["capacity"], 4);
            assert_eq!(e["input"], 4);
            assert_eq!(e["written"], if i == 0 { 4 } else { 2 });
            assert_eq!(e["copied"], e["written"]);
            assert_eq!(e["processed"], e["written"]);
            assert!(e["node"].is_number());
            assert_eq!(e["start"], source.find("ffi::call_bytes").unwrap());
        }
        assert_eq!(events[0]["owner"], "cerune");
        assert!(events[0]["release_code"].is_null());
        assert_eq!(events[1]["owner"], "c");
        assert_eq!(events[1]["release_code"], 0);
        assert_eq!(events[1]["code"], -7);
        assert_eq!(expected.get_or_insert(events.clone()), &events);
    }
}
