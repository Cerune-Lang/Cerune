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

#[test]
fn external_declarations_are_concrete_and_preserve_the_registration_name() {
    let w = Workspace::new();
    let lib = probe::build(&w.0);
    w.put("lib.ceru", r#"pub extern "C" fn identity(n: u64) -> u64;"#);
    let p = w.put(
        "main.ceru",
        r#"import "lib.ceru" as api;
        extern: u64 = 18446744073709551615u64;
        print(api::identity(extern));"#,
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
        assert_eq!(out.stdout, b"18446744073709551615\n");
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
