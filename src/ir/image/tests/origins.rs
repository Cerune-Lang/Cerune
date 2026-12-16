use super::*;
use serde_json::json;

#[test]
fn writers_preserve_small_formats_and_both_limits_on_node_numbers() {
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
    let (over, _) = compiled(&"print(1);".repeat(65));
    let raw = serde_json::to_vec(&over).unwrap();
    assert!(matches!(
        load_ir(raw.as_slice()),
        Err("NodeId exceeds image format limit")
    ));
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
