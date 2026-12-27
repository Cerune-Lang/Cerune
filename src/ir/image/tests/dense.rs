use super::*;
use serde_json::json;

fn save_pair(payload: usize) -> (Vec<u8>, Vec<u8>) {
    let mut sources = SourceMap::new();
    let id = sources.add("app.ceru", r#"print("x");"#);
    let mut program = crate::compile_source_to_ir(sources.get(id).unwrap()).unwrap();
    sources.add("lib.ceru", " ".repeat(MAX_SOURCE_BYTES));
    // Vary only the size of one generated operand. Source spans stay fixed.
    let StatementKind::Print { value } = &mut program.statements[0].kind else {
        panic!("expected print");
    };
    value.kind = ExprKind::String("x".repeat(payload));
    let depth = NonZeroU32::new(4).unwrap();
    (
        save_ir_with_sources(&program, &sources, depth).unwrap(),
        save_vm_with_sources(&program, &sources, depth).unwrap(),
    )
}

fn error(bytes: &[u8], vm: bool) -> Option<&'static str> {
    if vm {
        load_vm(bytes).err()
    } else {
        load_ir(bytes).err()
    }
}

fn version(bytes: &[u8], vm: bool) -> u16 {
    if vm {
        load_vm(bytes).unwrap().format_version()
    } else {
        load_ir(bytes).unwrap().format_version()
    }
}

#[test]
fn dense_project_images_keep_their_operations_and_enforce_the_previous_cutoff() {
    let (small_ir, small_vm) = save_pair(1);
    for (vm, base, small, dense) in [
        (false, small_ir.len(), IR_MULTI_FILE, IR_DENSE_PROJECT),
        (true, small_vm.len(), VM_MULTI_FILE, VM_DENSE_PROJECT),
    ] {
        let at = COMPACT_BYTES - base + 1;
        let image = |n| {
            let (ir, bytecode) = save_pair(n);
            if vm { bytecode } else { ir }
        };
        let fits = image(at);
        assert_eq!(fits.len(), COMPACT_BYTES);
        assert_eq!(version(&fits, vm), small);
        let mut over = image(at + 1);
        assert_eq!(over.len(), COMPACT_BYTES + 1);
        assert_eq!(version(&over, vm), dense);
        // More space for instructions still requires the original source sizes.
        reject_edits(
            &serde_json::from_slice(&over).unwrap(),
            &[
                ("/imports/0/text", json!(" ".repeat(MAX_SOURCE_BYTES + 1))),
                ("/imports/0/text", json!("")),
            ],
        );
        let text = if vm {
            crate::run_bytecode(load_vm(&over[..]).unwrap().program()).unwrap()
        } else {
            ir_executor::run(load_ir(&over[..]).unwrap().program()).unwrap()
        };
        assert_eq!(text, format!("{}\n", "x".repeat(at + 1)));

        let header = if vm {
            "vm_format_version"
        } else {
            "format_version"
        };
        let downgraded = String::from_utf8(over.clone()).unwrap().replacen(
            &format!("\"{header}\":{dense}"),
            &format!("\"{header}\":{small}"),
            1,
        );
        assert_eq!(error(downgraded.as_bytes(), vm), Some("image too large"));
        over.resize(MAX_BYTES, b' ');
        assert_eq!(version(&over, vm), dense);
        over.push(b' ');
        assert_eq!(error(&over, vm), Some("image too large"));
    }
}

#[test]
fn padding_and_escapes_cannot_promote_a_small_image() {
    let (ir, vm) = save_pair(COMPACT_BYTES / 5);
    for (vm, data, header, dense) in [
        (false, ir, "format_version", IR_DENSE_PROJECT),
        (true, vm, "vm_format_version", VM_DENSE_PROJECT),
    ] {
        let mut doc: Json = serde_json::from_slice(&data).unwrap();
        doc[header] = dense.into();
        let text = serde_json::to_string(&doc).unwrap();
        let expected = Some("image fits the smaller project format");
        assert_eq!(error(text.as_bytes(), vm), expected);
        let escaped = text.replace(&"x".repeat(100), &"\\u0078".repeat(100));
        assert!(escaped.len() > COMPACT_BYTES);
        assert_eq!(error(escaped.as_bytes(), vm), expected);
        let mut padded = text.into_bytes();
        padded.resize(COMPACT_BYTES + 1, b' ');
        assert_eq!(error(&padded, vm), expected);
    }
}

#[test]
fn source_names_obey_the_same_limits_on_save_and_load() {
    for size in [1, COMPACT_BYTES] {
        let (ir, vm) = save_pair(size);
        for (vm, bytes) in [(false, ir), (true, vm)] {
            let mut doc: Json = serde_json::from_slice(&bytes).unwrap();
            doc["source_name"] = json!("a".repeat(WIDE_BYTES));
            doc["imports"][0]["name"] = json!("b".repeat(LEGACY_BYTES));
            assert_eq!(error(&serde_json::to_vec(&doc).unwrap(), vm), None);
            reject_edits(
                &doc,
                &[
                    ("/source_name", json!("a".repeat(WIDE_BYTES + 1))),
                    ("/imports/0/name", json!("b".repeat(LEGACY_BYTES + 1))),
                ],
            );
        }
    }
}
