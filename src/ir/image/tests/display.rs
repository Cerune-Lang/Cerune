use super::*;
use serde_json::json;

#[test]
fn readers_check_fragment_types_quoting_and_display_signatures() {
    for (src, quoted) in [("print([1,2]);", false), (r#"print(["a","b"]);"#, true)] {
        let (a, b) = images(src);
        assert_eq!(a["format_version"], 17);
        assert_eq!(b["vm_format_version"], 12);
        reject_edits(
            &a,
            &[
                ("/format_version", json!(16)),
                ("/functions/0/signature/helper", json!("release")),
                ("/functions/0/body/0/op/write/quoted", json!(true)),
                (
                    "/functions/0/body/1/op/for/body/1/op/write/quoted",
                    json!(!quoted),
                ),
            ],
        );
        reject_edits(
            &b,
            &[
                ("/vm_format_version", json!(11)),
                ("/functions/0/helper", json!("release")),
                (
                    "/functions/0/body/instructions/1/op/write/quoted",
                    json!(true),
                ),
                (
                    "/functions/0/body/instructions/17/op/write/quoted",
                    json!(!quoted),
                ),
            ],
        );
    }
}

#[test]
fn ordinary_print_cannot_be_replaced_with_a_display_fragment() {
    let (mut a, mut b) = images(r#"print("x");"#);
    a["format_version"] = json!(17);
    b["vm_format_version"] = json!(12);
    let value = &a["entry"]["top_level"][0]["op"]["print_string"];
    assert!(value.is_object());
    reject_edits(
        &a,
        &[(
            "/entry/top_level/0/op",
            json!({"write":{"value":value,"quoted":false}}),
        )],
    );
    reject_edits(
        &b,
        &[(
            "/entry/instructions/1/op",
            json!({"write":{"ty":"string","quoted":false}}),
        )],
    );
}
