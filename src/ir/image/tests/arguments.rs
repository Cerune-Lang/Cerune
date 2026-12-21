use super::*;
use crate::runtime::arguments::{Arguments, Limits};
use serde_json::json;

fn save(source: &str) -> (Vec<u8>, Vec<u8>) {
    let app = crate::modules::from_source(source).unwrap();
    let program = app.to_ir().unwrap();
    let depth = NonZeroU32::new(128).unwrap();
    let ir = save_ir_with_sources(&program, &app.sources, depth).unwrap();
    let vm = save_vm_with_sources(&program, &app.sources, depth).unwrap();
    assert_eq!(load_ir(&ir[..]).unwrap().program(), &program);
    (ir, vm)
}

#[test]
fn validate_argument_sources_and_index_before_execution() {
    let (ir, vm) = save("import \"std:env\" as env; print(7);");
    for (bytes, machine) in [(ir, false), (vm, true)] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        let (key, version) = if machine {
            ("vm_format_version", 32)
        } else {
            ("format_version", 37)
        };
        assert_eq!(image[key], version);
        assert_eq!(image["imports"][0]["name"], "std:env");
        reject_edits(
            &image,
            &[
                (&format!("/{key}"), json!(version - 1)),
                ("/imports/0/standard_version", json!(999)),
                ("/imports/0/text", json!("")),
                ("/imports/0/name", json!("std:io")),
            ],
        );
        let functions = image["functions"].as_array().unwrap();
        let mut checked = 0;
        for (id, f) in functions.iter().enumerate() {
            let path = format!("/functions/{id}/body");
            if machine {
                let steps = format!("{path}/instructions");
                if f.pointer("/body/instructions/0/op")
                    .is_some_and(|op| op == "argument_count")
                {
                    reject_edits(&image, &[(&format!("{steps}/0/origin/1/start"), json!(0))]);
                } else if f
                    .pointer("/body/instructions/5/op")
                    .is_some_and(|op| op == "argument_get")
                {
                    reject_edits(
                        &image,
                        &[
                            (&format!("{steps}/5/origin/1/start"), json!(0)),
                            (&format!("{steps}/4/op/load"), json!(1)),
                            (&format!("{steps}/2/op/load"), json!(1)),
                            (&format!("{path}/slots/3/mutable"), json!(true)),
                        ],
                    );
                } else {
                    continue;
                }
            } else if f
                .pointer("/body/0/op/return/op")
                .is_some_and(|op| op == "argument_count")
            {
                reject_edits(&image, &[(&format!("{path}/0/op/return/start"), json!(0))]);
            } else if f.pointer("/body/2/op/bind/value/op/argument_get").is_some() {
                let bind = format!("{path}/2/op/bind");
                let tag = f["body"][0]["op"]["bind"]["declaration"].clone();
                reject_edits(
                    &image,
                    &[
                        (&format!("{bind}/value/start"), json!(0)),
                        (
                            &format!("{bind}/value/op/argument_get/op/read"),
                            tag.clone(),
                        ),
                        (&format!("{path}/1/op/bind/value/op/read"), tag),
                        (&format!("{bind}/mutable"), json!(true)),
                    ],
                );
            } else {
                continue;
            }
            checked += 1;
        }
        assert_eq!(checked, 2);
    }
}

#[test]
fn same_loaded_program_accepts_fresh_arguments_and_distinguishes_no_connection() {
    let (ir, vm) = save(include_str!("../../../../examples/arguments/list.ceru"));
    let hir = load_ir(&ir[..]).unwrap();
    let code = load_vm(&vm[..]).unwrap();
    let run = |args: &Arguments| {
        let a = ir_executor::run_with_arguments(hir.program(), args);
        let b = crate::vm::run_with_arguments(code.program(), args);
        (a, b)
    };
    let (a, b) = run(&Arguments::unconfigured());
    assert!(matches!(
        a.unwrap_err().kind(),
        ir_executor::ErrorKind::Arguments(_)
    ));
    assert!(matches!(
        b.unwrap_err().kind(),
        crate::vm::VmErrorKind::Arguments(_)
    ));
    for (values, expected) in [
        (&[][..], "0\nend\n"),
        (&[b"".as_slice()], "1\n[\"\"]\n0\nend\n"),
        (
            &["海".as_bytes(), b"--"],
            "2\n[\"海\"]\n3\n[\"--\"]\n2\nend\n",
        ),
    ] {
        let (a, b) = run(&Arguments::capture(values, Limits::default()).unwrap());
        assert_eq!(a.unwrap(), expected);
        assert_eq!(b.unwrap(), expected);
    }
}

#[test]
fn direct_decimal_byte_reads_require_a_bundled_call_site() {
    let (ir, vm) = save(r#"import "std:num" as n; print(n::parse_i64("12"));"#);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    // The first check reads the optional minus sign. Shift only the start
    // of its call span by one ASCII byte, keeping both offsets in the file.
    let operands = "/functions/0/body/2/op/bind/value/op/binary/operands/0";
    let lookup = ir.pointer(operands).unwrap();
    assert!(lookup["op"]["lookup"].is_array());
    let steps = vm["functions"][0]["body"]["instructions"]
        .as_array()
        .unwrap();
    let pc = steps.iter().position(|s| s["op"] == "byte_at").unwrap();
    let start = lookup["start"].as_u64().unwrap();
    assert_eq!(steps[pc]["origin"][1]["start"], start);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(36)),
            (&format!("{operands}/start"), json!(start + 1)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(31)),
            (
                &format!("/functions/0/body/instructions/{pc}/origin/1/start"),
                json!(start + 1),
            ),
        ],
    );
}

#[test]
fn parse_decimal_arguments_and_literals_with_the_same_digit_checks() {
    for (source, args, expected) in [
        (
            include_str!("../../../../examples/arguments/seed.ceru"),
            &[b"1337".as_slice(), b"3"][..],
            "64538327\n1478294467\n18110394\n",
        ),
        (
            r#"import "std:num" as n;
print(n::parse_i64("-9223372036854775808"));
print(n::parse_i64("9223372036854775808"));
print(n::parse_i64("321x"));"#,
            &[][..],
            "Value{value: -9223372036854775808}\nOutOfRange{}\nInvalidFormat{}\n",
        ),
    ] {
        let (ir, vm) = save(source);
        let args = Arguments::capture(args, Limits::default()).unwrap();
        assert_eq!(
            ir_executor::run_with_arguments(load_ir(&ir[..]).unwrap().program(), &args).unwrap(),
            expected
        );
        assert_eq!(
            crate::vm::run_with_arguments(load_vm(&vm[..]).unwrap().program(), &args).unwrap(),
            expected
        );
    }
}
