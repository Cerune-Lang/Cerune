use super::*;
use serde_json::json;

const SAMPLE: &str = include_str!("../../../../experiments/images/utf8_slice.ceru");

const MANAGED: &str = r#"enum E{A{x:string},B} v:=E::A{x:concat("s","ky")}; print(v);"#;

#[test]
fn utf8_counts_generated_functions_when_choosing_capacity() {
    let helpers = crate::compile_to_ir(MANAGED)
        .unwrap()
        .function_definitions
        .len();
    for (count, versions) in [(512, (35, 30)), (513, (43, 37))] {
        let mut source = String::new();
        for n in helpers..count {
            source.push_str(&format!("fn task{n}()->void{{}}"));
        }
        source.push_str(MANAGED);
        let (ir, vm) = save(&source);
        let decoded = load_vm(&vm[..]).unwrap();
        assert_eq!(decoded.program().functions.len(), count);
        let expected = "A{x: \"sky\"}\n";
        let loaded = load_ir(&ir[..]).unwrap();
        assert_eq!(ir_executor::run(loaded.program()).unwrap(), expected);
        assert_eq!(crate::run_bytecode(decoded.program()).unwrap(), expected);
        let ir: Json = serde_json::from_slice(&ir).unwrap();
        let vm: Json = serde_json::from_slice(&vm).unwrap();
        assert_eq!(ir["format_version"], versions.0);
        assert_eq!(vm["vm_format_version"], versions.1);
    }
}

#[test]
fn utf8_capacity_follows_the_ids_saved_on_each_route() {
    let map =
        SourceMap::with_anonymous("high.ceru", format!("const N:i64=1+1; spare:=N; {MANAGED}"));
    let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let original = crate::compile_source_to_ir(file).unwrap();
    let depth = NonZeroU32::new(4).unwrap();
    for (binding, statement, constant, ir_version, vm_version) in [
        (4095, 16383, 1000, 35, 30),
        (4096, 16383, 1000, 43, 30),
        (4095, 16384, 1000, 43, 37),
        (4095, 1000, 16384, 43, 37),
        (16383, 65535, 1000, 43, 37),
        (16384, 65535, 1000, 60, 37),
        (4095, 65536, 1000, 60, 53),
        (4095, 1000, 65536, 60, 53),
    ] {
        let mut p = original.clone();
        let StatementKind::Binding { id, .. } = &mut p.statements[0].kind else {
            panic!()
        };
        *id = BindingId(binding);
        p.statements[0].id = NodeId(statement);
        p.constant_definitions[0].initializer.id = NodeId(constant);
        let ir = save_ir(&p, file, depth).unwrap();
        let vm = save_vm(&p, file, depth).unwrap();
        assert_eq!(load_ir(&ir[..]).unwrap().program(), &p);
        let loaded = load_vm(&vm[..]).unwrap();
        assert_eq!(loaded.constants(), p.constant_definitions);
        let ir: Json = serde_json::from_slice(&ir).unwrap();
        let vm: Json = serde_json::from_slice(&vm).unwrap();
        assert_eq!(ir["format_version"], ir_version);
        assert_eq!(vm["vm_format_version"], vm_version);
        if constant == 16384 || constant == 65536 {
            // Lowering the only high ID removes the reason for the extended format.
            let lower_id = |mut image: Json| {
                *image.pointer_mut("/constants/0/expression/0").unwrap() = json!(1001);
                serde_json::to_vec(&image).unwrap()
            };
            assert_eq!(
                load_ir(&lower_id(ir)[..]).err(),
                Some(if constant == 65536 {
                    "IR format exceeds the required capacity"
                } else {
                    "data or source table does not match IR format"
                })
            );
            assert_eq!(
                load_vm(&lower_id(vm)[..]).err(),
                Some("VM format exceeds the required capacity")
            );
        }
    }
}

#[test]
fn utf8_ranges_and_module_origins_are_checked_before_execution() {
    let app = crate::modules::from_source(SAMPLE).unwrap();
    let program = app.to_ir().unwrap();
    let depth = NonZeroU32::new(3).unwrap();
    let ir = save_ir_with_sources(&program, &app.sources, depth).unwrap();
    let vm = save_vm_with_sources(&program, &app.sources, depth).unwrap();
    assert_eq!(load_ir(&ir[..]).unwrap().program(), &program);
    for (mut bytes, machine) in [(ir, false), (vm, true)] {
        assert!(bytes.len() > LARGE_BYTES);
        let check = |data: &[u8]| {
            if machine {
                load_vm(data).err()
            } else {
                load_ir(data).err()
            }
        };
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        let (key, version) = if machine {
            ("vm_format_version", 30)
        } else {
            ("format_version", 35)
        };
        assert_eq!(image[key], version);
        reject_edits(&image, &[(&format!("/{key}"), json!(version - 1))]);
        // Locate both forms by their operations. Helper IDs change with std:string.
        let mut checked = 0;
        for (id, f) in image["functions"].as_array().unwrap().iter().enumerate() {
            let path = format!("/functions/{id}/body");
            if machine {
                let steps = f["body"]["instructions"].as_array().unwrap();
                let Some(pc) = steps.iter().position(|s| s["op"] == "decode_utf8") else {
                    continue;
                };
                let start = &steps[pc - 2]["op"];
                reject_edits(
                    &image,
                    &[
                        (&format!("{path}/instructions/{}/op", pc - 1), start.clone()),
                        (
                            &format!("{path}/instructions/{pc}/origin/1/start"),
                            json!(0),
                        ),
                    ],
                );
            } else {
                let ops = f["body"].as_array().unwrap();
                let Some(pc) = ops
                    .iter()
                    .position(|s| s.pointer("/op/bind/value/op/decode_utf8").is_some())
                else {
                    continue;
                };
                let value = format!("{path}/{pc}/op/bind/value");
                let args = format!("{value}/op/decode_utf8");
                let mut reversed = image.pointer(&args).unwrap().clone();
                reversed.as_array_mut().unwrap().swap(1, 2);
                reject_edits(
                    &image,
                    &[(&args, reversed), (&format!("{value}/start"), json!(0))],
                );
            }
            checked += 1;
        }
        // try_from_utf8, try_from_utf8_slice, from_utf8, slice and join.
        assert_eq!(checked, 5);
        // Each table also has a limit independent of the serialized byte count.
        let mut extra = image.clone();
        let functions = extra["functions"].as_array_mut().unwrap();
        let index = functions.len();
        let mut helper = functions
            .iter()
            .min_by_key(|f| serde_json::to_vec(f).unwrap().len())
            .unwrap()
            .clone();
        for id in index..=512 {
            if machine {
                helper["name"] = json!(format!("extra{id}"));
            } else {
                helper["signature"]["name"] = json!(format!("extra{id}"));
                helper["signature"]["id"] = json!(id);
            }
            functions.push(helper.clone());
        }
        let oversized = serde_json::to_vec(&extra).unwrap();
        assert!(oversized.len() < UTF8_BYTES);
        assert_eq!(
            check(&oversized),
            Some(if machine {
                "too many functions"
            } else {
                "invalid function id"
            })
        );
        bytes.resize(UTF8_BYTES, b' ');
        assert_eq!(check(&bytes), None);
        bytes.push(b' ');
        assert_eq!(check(&bytes), Some("image too large"));
    }
}

#[test]
fn enum_managers_check_tag_order_jump_and_every_string_field() {
    let (ir, vm) =
        images(r#"enum E{A{x:string,y:string},B} v:=E::A{x:concat("s","ky"),y:"!"}; print(v);"#);
    let ir_id = ir["functions"]
        .as_array()
        .unwrap()
        .iter()
        .position(|f| f["signature"]["helper"] == "release")
        .unwrap();
    let vm_id = vm["functions"]
        .as_array()
        .unwrap()
        .iter()
        .position(|f| f["helper"] == "release")
        .unwrap();
    let branch = format!("/functions/{ir_id}/body/0/op/if");
    let steps = format!("/functions/{vm_id}/body/instructions");
    let then_body = format!("{branch}/then_body");
    let mut fields = ir.pointer(&then_body).unwrap().clone();
    fields.as_array_mut().unwrap().reverse();
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(34)),
            (
                &format!("{branch}/condition/op/binary/operands/1/op/i64"),
                json!(1),
            ),
            (&then_body, fields),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(29)),
            (&format!("{steps}/2/op/i64"), json!(1)),
            (&format!("{steps}/4/op/jump_if_false"), json!(8)),
            (&format!("{steps}/6/op/field/field"), json!(1)),
            (&format!("{steps}/7/op"), json!("retain")),
        ],
    );
}

#[test]
fn utf8_examples_can_use_more_ir_bytes_without_changing_vm_format() {
    for (source, output) in [
        (
            include_str!("../../../../examples/packet_fields.ceru"),
            "港\ninvalid name length\nshort header\n",
        ),
        (
            include_str!("../../../../examples/path_record.ceru"),
            "12\nsrc/星.ceru\nnone\n星.ceru\nceru\ntrue\ntrue\ntrue\n",
        ),
    ] {
        let (ir, vm) = save(source);
        let loaded = load_ir(&ir[..]).unwrap();
        let machine = load_vm(&vm[..]).unwrap();
        assert_eq!(loaded.format_version(), IR_DENSE_UTF8);
        assert_eq!(machine.format_version(), VM_UTF8);
        assert_eq!(ir_executor::run(loaded.program()).unwrap(), output);
        assert_eq!(crate::run_bytecode(machine.program()).unwrap(), output);
        let mut doc: Json = serde_json::from_slice(&ir).unwrap();
        let node = "/entry/top_level/0/id";
        *doc.pointer_mut(node).unwrap() = json!(16383);
        load_ir(&serde_json::to_vec(&doc).unwrap()[..]).unwrap();
        reject_edits(
            &doc,
            &[("/format_version", json!(IR_UTF8)), (node, json!(16384))],
        );
    }
}

#[test]
fn utf8_dense_ir_uses_the_encoded_length_and_retains_both_cutoffs() {
    let source = format!(r#"print("x"); {MANAGED}"#);
    let sources = SourceMap::with_anonymous("example.ceru", source);
    let file = sources.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let mut program = crate::compile_source_to_ir(file).unwrap();
    let mut image = |len| {
        // The managed enum enables ownership lowering, which binds the
        // literal before printing. Only the literal length changes here.
        let StatementKind::Binding {
            value,
            borrowed: true,
            ..
        } = &mut program.statements[0].kind
        else {
            panic!("expected the borrowed string literal");
        };
        value.kind = ExprKind::String("x".repeat(len));
        save_ir(&program, file, NonZeroU32::new(4).unwrap())
    };
    let overhead = image(1).unwrap().len() - 1;
    for (n, format) in [
        (UTF8_BYTES, IR_UTF8),
        (UTF8_BYTES + 1, IR_DENSE_UTF8),
        (COMPACT_BYTES, IR_DENSE_UTF8),
    ] {
        let data = image(n - overhead).unwrap();
        assert_eq!(data.len(), n);
        assert_eq!(load_ir(&data[..]).unwrap().format_version(), format);
        if n == COMPACT_BYTES {
            // Omitting a field with a default can make the input fit even
            // when the restored representation is one byte too large.
            let mut doc: Json = serde_json::from_slice(&data).unwrap();
            doc.as_object_mut().unwrap().remove("source_id").unwrap();
            let expanded = serde_json::to_string(&doc)
                .unwrap()
                .replacen("xxxx", "xxxxx", 1);
            assert!(expanded.len() < COMPACT_BYTES);
            assert_eq!(load_ir(expanded.as_bytes()).err(), Some("image too large"));
        }
    }
    assert_eq!(
        image(COMPACT_BYTES + 1 - overhead).err(),
        Some("image too large")
    );
    let data = image(UTF8_BYTES - overhead).unwrap();
    let mut doc: Json = serde_json::from_slice(&data).unwrap();
    doc["format_version"] = json!(IR_DENSE_UTF8);
    let text = serde_json::to_string(&doc).unwrap();
    for padded in [format!("{text} "), text.replacen("xxxx", "\\u0078xxx", 1)] {
        assert!(padded.len() > UTF8_BYTES);
        assert_eq!(
            load_ir(padded.as_bytes()).err(),
            Some("image fits the smaller project format")
        );
    }
    let mut data = image(UTF8_BYTES + 1 - overhead).unwrap();
    data.resize(COMPACT_BYTES + 1, b' ');
    assert_eq!(load_ir(&data[..]).err(), Some("image too large"));
}
