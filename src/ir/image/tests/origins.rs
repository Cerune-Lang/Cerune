use super::*;
use serde_json::json;

#[test]
fn writers_preserve_small_formats_and_expand_for_larger_node_numbers() {
    // Each print has a statement and a value with consecutive node IDs.
    let (short_ir, short_vm) = images(&"print(1);".repeat(32));
    assert_eq!(short_ir["format_version"], 6);
    assert_eq!(short_vm["vm_format_version"], 1);
    for count in [33, 64] {
        let (a, b) = images(&"print(1);".repeat(count));
        assert_eq!(a["format_version"], 14);
        assert_eq!(b["vm_format_version"], 9);
        reject_edits(
            &a,
            &[
                ("/format_version", json!(13)),
                ("/entry/top_level/0/id", json!(128)),
                ("/entry/top_level/0/id", json!(64)),
            ],
        );
        reject_edits(
            &b,
            &[
                ("/vm_format_version", json!(8)),
                ("/entry/instructions/0/origin/0", json!(128)),
                ("/entry/instructions/0/origin/0", json!(64)),
            ],
        );
    }
    let (a, b) = images(&"print(1);".repeat(65));
    assert_eq!(a["format_version"], IR_WIDE);
    assert_eq!(b["vm_format_version"], VM_WIDE);
    reject_edits(
        &a,
        &[
            ("/format_version", json!(14)),
            ("/entry/top_level/64/id", json!(1024)),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/vm_format_version", json!(9)),
            ("/entry/instructions/128/origin/0", json!(1024)),
        ],
    );
}

#[test]
fn wide_origins_do_not_expand_slots_or_array_lengths() {
    let code = format!(
        r#"a:[string;2]=["x","y"];print(a[1]);{}"#,
        "print(0);".repeat(31)
    );
    let (a, b) = images(&code);
    assert_eq!(a["format_version"], 14);
    assert_eq!(b["vm_format_version"], 9);
    reject_edits(
        &a,
        &[
            ("/entry/top_level/0/op/bind/declaration/id", json!(64)),
            (
                "/entry/top_level/0/op/bind/declaration/ty/length",
                json!(65),
            ),
        ],
    );
    let mut slots = b["entry"]["slots"].clone();
    slots
        .as_array_mut()
        .unwrap()
        .resize(65, b["entry"]["slots"][0].clone());
    reject_edits(
        &b,
        &[
            ("/entry/slots", slots),
            ("/entry/slots/0/ty/length", json!(65)),
        ],
    );
}

#[test]
fn wide_origins_preserve_the_checks_on_lifetime_and_byte_lookup() {
    let code = format!(r#"{}print(concat("a","b")[0]);"#, "print(0);".repeat(16));
    let (a, b) = images(&code);
    assert_eq!(a["format_version"], 14);
    assert_eq!(b["vm_format_version"], 9);
    let mut body = a["entry"]["top_level"].as_array().unwrap().clone();
    let release = body
        .iter()
        .position(|s| s["op"].get("release").is_some())
        .unwrap();
    let mut bad_range = body.clone();
    bad_range[release + 1]["op"]["bind"]["value"]["start"] = json!(0);
    body.remove(release);
    reject_edits(
        &a,
        &[
            ("/entry/top_level", Json::Array(body)),
            ("/entry/top_level", Json::Array(bad_range)),
        ],
    );
    let mut steps = b["entry"]["instructions"].as_array().unwrap().clone();
    let release = steps.iter().position(|s| s["op"] == "release").unwrap();
    let mut bad_load = steps.clone();
    bad_load[release + 1]["op"] = json!({"load":3});
    steps.drain(release - 1..=release);
    reject_edits(
        &b,
        &[
            ("/entry/instructions", Json::Array(steps)),
            ("/entry/instructions", Json::Array(bad_load)),
        ],
    );
}

#[test]
fn a_large_source_comment_changes_only_the_saved_byte_allowance() {
    let source = format!("//{}\nprint(1);", "a".repeat(MAX_SOURCE_BYTES - 14));
    let (a, b) = images(&source);
    assert_eq!(a["format_version"], IR_WIDE);
    assert_eq!(b["vm_format_version"], VM_WIDE);
    reject_edits(
        &a,
        &[
            ("/format_version", json!(6)),
            ("/format_version", json!(IR_DEFAULTS)),
            ("/source_text", json!("a".repeat(MAX_SOURCE_BYTES + 1))),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/vm_format_version", json!(1)),
            ("/vm_format_version", json!(VM_DEFAULTS)),
            ("/source_text", json!("a".repeat(MAX_SOURCE_BYTES + 1))),
        ],
    );
}

#[test]
fn global_binding_numbers_do_not_change_the_vm_slots_in_each_function() {
    let mut source = String::new();
    for i in 0..16 {
        source.push_str(&format!(
            "fn f{i}(a:i64,b:i64,c:i64,d:i64)->i64{{return d;}}"
        ));
    }
    let (ir, vm) = images(&source);
    assert_eq!(ir["format_version"], 6);
    assert_eq!(vm["vm_format_version"], 1);
    source.push_str("fn last(x:i64)->i64{return x;} print(last(7));");
    let (ir, vm) = images(&source);
    assert_eq!(ir["format_version"], IR_WIDE);
    assert_eq!(vm["vm_format_version"], 1);
    reject_edits(&ir, &[("/format_version", json!(6))]);
    let bytes = serde_json::to_vec(&vm).unwrap();
    assert_eq!(
        crate::run_bytecode(load_vm(&bytes[..]).unwrap().program()).unwrap(),
        "7\n"
    );
}

#[test]
fn vm_tracks_each_slot_above_63_even_with_a_record_table() {
    for n in [65, 128, 256] {
        let mut source = String::from("type Tag { value:i64 }");
        for i in 0..n {
            source.push_str(&format!("x{i}:={i};"));
        }
        source.push_str(&format!("print(Tag{{value:x{}}}.value);", n - 1));
        let (ir, vm) = images(&source);
        assert_eq!(ir["format_version"], IR_RECORDS);
        assert_eq!(vm["vm_format_version"], VM_WIDE);
        let bytes = serde_json::to_vec(&vm).unwrap();
        assert_eq!(
            crate::run_bytecode(load_vm(&bytes[..]).unwrap().program()).unwrap(),
            format!("{}\n", n - 1)
        );
        let mut slots = vm["entry"]["slots"].clone();
        slots
            .as_array_mut()
            .unwrap()
            .resize(MAX_BINDINGS + 1, vm["entry"]["slots"][0].clone());
        reject_edits(
            &vm,
            &[
                ("/vm_format_version", json!(VM_RECORDS)),
                ("/entry/instructions/2/op", json!({"load":n-1})),
                ("/entry/slots", slots),
                ("/records/0/fields/0/ty", json!("bool")),
            ],
        );
    }
}
