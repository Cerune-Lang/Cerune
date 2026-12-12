use super::Workspace;
use serde_json::json;
#[path = "../support/ffi.rs"]
mod probe;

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
