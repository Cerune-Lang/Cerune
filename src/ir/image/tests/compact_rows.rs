use super::*;
use serde_json::json;

fn fixture() -> (Program, SourceMap) {
    // Use one unused literal as a byte counter. Each flush costs a few
    // more bytes in the VM, so its independent limit can be reached too.
    let mut code = String::from(
        r#"fn first(borrow xs: [i64]) -> i64 { return xs[0]; }
           fn spare() -> void { print("x");"#,
    );
    code.push_str(&"flush();".repeat(350));
    code.push_str(
        "} mut total:=4; a:[i64;3]=[10,20,30]; total=total+first(borrow a[1..3]); print(total);",
    );
    let mut sources = SourceMap::new();
    let id = sources.add("rows.ceru", code);
    let mut program = crate::compile_source_to_ir(sources.get(id).unwrap()).unwrap();
    // Lowering this to 65,535 leaves the named JSON size unchanged, but
    // removes the only ID requiring the extra capacity.
    program.function_definitions[1].body[0].id = NodeId(65_536);
    (program, sources)
}

fn set_payload(program: &mut Program, bytes: usize) {
    let StatementKind::Binding {
        value,
        borrowed: true,
        ..
    } = &mut program.function_definitions[1].body[0].kind
    else {
        panic!("expected the spare literal");
    };
    value.kind = ExprKind::String("x".repeat(bytes));
}

fn read_error(vm: bool, bytes: &[u8]) -> Option<&'static str> {
    if vm {
        load_vm(bytes).err()
    } else {
        load_ir(bytes).err()
    }
}

// Header and row validation runs before size justification. Exercise those
// failures on a short payload and check which validation rejected the input.
fn reject_rows(image: &Json, edits: &[(&str, Json, &str)]) {
    for (path, value, expected) in edits {
        let mut edited = image.clone();
        *edited.pointer_mut(path).unwrap() = value.clone();
        let bytes = serde_json::to_vec(&edited).unwrap();
        assert_eq!(
            read_error(image.get("vm_format_version").is_some(), &bytes),
            Some(*expected),
            "{path}"
        );
    }
}

fn check_parameters(named: &Json, compact: &mut Json) {
    let origin = "/functions/1/body/0/0";
    assert_eq!(compact.pointer(origin), Some(&json!(65_536)));
    reject_edits(
        compact,
        &[
            (origin, json!(65_535)),
            ("/functions/0/signature/parameters/0/0/1", json!(0)),
            ("/functions/0/signature/parameters/0/4/0", json!(999)),
        ],
    );
    *compact
        .pointer_mut("/functions/1/body/0/4/bind/5/4/string")
        .unwrap() = json!("x");
    assert_eq!(compact["parameter_fields"], "borrow,id,name,ty,span");
    let path = "/functions/0/signature/parameters/0";
    let old = named.pointer(path).unwrap();
    let param = compact.pointer(path).unwrap();
    let range = |r: &Json| json!([r["file"], r["start"], r["end"]]);
    let binding = &old["binding"];
    assert_eq!(
        param,
        &json!([
            range(&old["borrow"]),
            binding["id"],
            "xs",
            binding["ty"],
            range(&old["span"])
        ])
    );
    assert_eq!(
        compact.pointer("/functions/0/signature/parameters/1/0"),
        Some(&Json::Null)
    );
    reject_edits(named, &[(path, param.clone())]);
    reject_rows(
        compact,
        &[
            ("/format_version", json!(60), "invalid parameter fields"),
            (
                "/parameter_fields",
                json!("id,name,ty,span"),
                "invalid parameter fields",
            ),
            (path, old.clone(), "invalid parameter layout"),
            (path, json!([null, 0, "xs", "i64"]), "invalid image"),
        ],
    );
}

fn check_slots(named: &Json, compact: &mut Json) {
    let origin = "/functions/1/body/instructions/1/0/0";
    assert_eq!(compact.pointer(origin), Some(&json!(65_536)));
    reject_edits(
        compact,
        &[
            (origin, json!(65_535)),
            ("/functions/0/body/slots/0/2", json!(false)),
            ("/entry/slots/0/2", json!(true)),
        ],
    );
    *compact
        .pointer_mut("/functions/1/body/instructions/0/2/string")
        .unwrap() = json!("x");
    assert_eq!(compact["slot_fields"], "name,ty,borrowed,mutable");
    let path = "/functions/0/body/slots/0";
    let old = named.pointer(path).unwrap();
    let slot = compact.pointer(path).unwrap();
    assert_eq!(slot, &json!(["xs", old["ty"], true, false]));
    let local = &named["entry"]["slots"][0];
    assert_eq!(
        compact["entry"]["slots"][0],
        json!(["total", local["ty"], false, true])
    );
    reject_edits(named, &[(path, slot.clone())]);
    reject_rows(
        compact,
        &[
            ("/vm_format_version", json!(53), "invalid slot fields"),
            (
                "/slot_fields",
                json!("name,ty,mutable,borrowed"),
                "invalid slot fields",
            ),
            (path, old.clone(), "invalid slot layout"),
            ("/entry/slots/0", local.clone(), "invalid slot layout"),
            (
                path,
                json!(["xs", old["ty"], true, false, 0]),
                "invalid VM image",
            ),
        ],
    );
}

#[test]
fn parameter_and_slot_rows_are_used_only_when_named_images_exceed_eight_mib() {
    let (mut program, sources) = fixture();
    let depth = NonZeroU32::new(8).unwrap();
    for vm in [false, true] {
        let save = if vm {
            save_vm_with_sources
        } else {
            save_ir_with_sources
        };
        let (version, fields, old, new) = if vm {
            ("vm_format_version", "slot_fields", 53, 54)
        } else {
            ("format_version", "parameter_fields", 60, 61)
        };
        set_payload(&mut program, 1);
        let small = save(&program, &sources, depth).unwrap();
        let named: Json = serde_json::from_slice(&small).unwrap();
        assert_eq!(named[version], old);
        assert!(named.get(fields).is_none());

        let at = MAX_BYTES - small.len() + 1;
        set_payload(&mut program, at);
        let fits = save(&program, &sources, depth).unwrap();
        assert_eq!(fits.len(), MAX_BYTES);
        if vm {
            assert_eq!(load_vm(&fits[..]).unwrap().format_version(), old);
        } else {
            assert_eq!(load_ir(&fits[..]).unwrap().format_version(), old);
        }
        drop(fits);

        set_payload(&mut program, at + 1);
        let bytes = save(&program, &sources, depth).unwrap();
        assert!(bytes.len() < MAX_BYTES);
        if vm {
            let loaded = load_vm(&bytes[..]).unwrap();
            assert_eq!(loaded.format_version(), new);
            assert_eq!(crate::run_bytecode(loaded.program()).unwrap(), "24\n");
        } else {
            let loaded = load_ir(&bytes[..]).unwrap();
            assert_eq!(loaded.format_version(), new);
            assert!(loaded.program() == &program);
            assert_eq!(ir_executor::run(loaded.program()).unwrap(), "24\n");
        }
        let mut compact: Json = serde_json::from_slice(&bytes).unwrap();
        let too_large = at + 1 + (MAX_BYTES - bytes.len()) + 1;
        drop(bytes);
        set_payload(&mut program, too_large);
        assert_eq!(
            save(&program, &sources, depth).err(),
            Some("image too large")
        );
        set_payload(&mut program, 1);
        let (fits, missing) = if vm {
            check_slots(&named, &mut compact);
            ("image fits the named slot format", "invalid slot fields")
        } else {
            check_parameters(&named, &mut compact);
            (
                "image fits the named parameter format",
                "invalid parameter fields",
            )
        };

        // Padding the input cannot justify compact rows.
        let mut padded = serde_json::to_vec(&compact).unwrap();
        padded.resize(MAX_BYTES, b' ');
        assert_eq!(read_error(vm, &padded), Some(fits));
        compact.as_object_mut().unwrap().remove(fields);
        assert_eq!(
            read_error(vm, &serde_json::to_vec(&compact).unwrap()),
            Some(missing)
        );
    }
}
