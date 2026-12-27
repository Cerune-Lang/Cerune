use super::*;
use serde_json::json;

#[test]
fn binding_rows_preserve_names_flags_and_initializers() {
    let code = r#"import "std:option" as opt; const N:i64=1+2; mut sea:=N; sea=sea+1; print(sea);"#;
    let text = format!("{code}{}", " ".repeat(MAX_SOURCE_BYTES - code.len()));
    let app = crate::modules::from_source(&text).unwrap();
    let mut program = app.to_ir().unwrap();
    let limit = NonZeroU32::new(5).unwrap();
    let save = |p: &Program| save_ir_with_sources(p, &app.sources, limit).unwrap();
    let old = save(&program);
    let legacy: Json = serde_json::from_slice(&old).unwrap();
    assert_eq!(legacy["format_version"], 42);
    let path = "/entry/top_level/0/4/bind";
    let named = legacy.pointer(path).unwrap();
    assert_eq!(named["declaration"]["name"], "sea");

    // An ID gap changes no source offsets and must not be renumbered.
    program.statements[0].id = NodeId(32768);
    let ir = save(&program);
    let restored = load_ir(&ir[..]).unwrap();
    assert_eq!(restored.program(), &program);
    assert_eq!(ir_executor::run(restored.program()).unwrap(), "4\n");
    let image: Json = serde_json::from_slice(&ir).unwrap();
    assert_eq!(image["format_version"], 43);
    let row = image.pointer(path).unwrap();
    assert_eq!(&row[5], &named["value"]);
    assert_eq!(row[3], false);
    assert_eq!(row[4], true);
    // Key savings in ImageNodes.lean, excluding the one-time header.
    assert_eq!(
        serde_json::to_vec(named).unwrap().len(),
        serde_json::to_vec(row).unwrap().len() + 45
    );
    assert_eq!(
        ir.len() + 45,
        old.len() + 39 + 5 - legacy["entry"]["top_level"][0][0].to_string().len()
    );
    reject_edits(
        &image,
        &[
            ("/node_fields", legacy["node_fields"].clone()),
            ("/format_version", json!(42)),
            (path, named.clone()),
            (path, json!([row[0], row[1], row[2], false, true])),
            (
                path,
                json!([row[0], row[1], row[2], false, true, row[5], 0]),
            ),
            ("/entry/top_level/0/4/bind/0", json!(16384)),
            ("/entry/top_level/0/4/bind/1", json!("sky")),
            ("/entry/top_level/0/4/bind/2", json!("bool")),
            ("/entry/top_level/0/4/bind/3", json!(0)),
            ("/entry/top_level/0/4/bind/4", json!(false)),
        ],
    );
    reject_edits(&legacy, &[(path, row.clone())]);
    let mut borrowed: nodes::Bind = serde_json::from_value(named.clone()).unwrap();
    borrowed.borrowed = true;
    borrowed.mutable = false;
    let named_len = serde_json::to_vec(&borrowed).unwrap().len();
    borrowed.ordered = true;
    let encoded = serde_json::to_vec(&borrowed).unwrap();
    assert_eq!(named_len, encoded.len() + 62);
    let decoded: nodes::Bind = serde_json::from_slice(&encoded).unwrap();
    assert!(decoded.ordered && decoded.borrowed && !decoded.mutable);
    let vm = save_vm_with_sources(&app.to_ir().unwrap(), &app.sources, limit).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    assert_eq!(vm["vm_format_version"], 36);
    reject_edits(&vm, &[("/vm_format_version", json!(37))]);
}

#[test]
fn node_capacity_includes_constants_and_instruction_origins() {
    let map = SourceMap::with_anonymous("nodes.ceru", "const N:i64=1+1; print(N);print([1]==[1]);");
    let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let mut p = crate::compile_source_to_ir(file).unwrap();
    let depth = NonZeroU32::new(4).unwrap();
    for constant in [false, true] {
        for (n, expected) in [(32767, (39, 34)), (32768, (43, 37)), (65535, (43, 37))] {
            if constant {
                p.constant_definitions[0].initializer.id = NodeId(n);
            } else {
                p.statements[0].id = NodeId(n);
            }
            let ir = save_ir(&p, file, depth).unwrap();
            let vm = save_vm(&p, file, depth).unwrap();
            assert_eq!(load_ir(&ir[..]).unwrap().program(), &p);
            let machine = load_vm(&vm[..]).unwrap();
            assert_eq!(machine.constants(), p.constant_definitions);
            assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "2\ntrue\n");
            let a: Json = serde_json::from_slice(&ir).unwrap();
            let b: Json = serde_json::from_slice(&vm).unwrap();
            assert_eq!(a["format_version"], expected.0);
            assert_eq!(b["vm_format_version"], expected.1);
            if n == 65535 {
                let x = if constant {
                    "/constants/0/expression/0"
                } else {
                    "/entry/top_level/0/0"
                };
                assert_eq!(a.pointer(x), Some(&json!(n)));
                reject_edits(&a, &[(x, json!(65536))]);
                let origin = if constant {
                    "/constants/0/expression/0"
                } else {
                    "/entry/instructions/1/0/0"
                };
                assert_eq!(b.pointer(origin), Some(&json!(n)));
                reject_edits(&b, &[(origin, json!(65536))]);
            }
        }
        p = crate::compile_source_to_ir(file).unwrap();
    }
}

#[test]
fn a_high_binding_number_does_not_require_more_vm_slots() {
    let map = SourceMap::with_anonymous("bindings.ceru", "a:=9;print([1]==[1]);");
    let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let mut p = crate::compile_source_to_ir(file).unwrap();
    let depth = NonZeroU32::new(4).unwrap();
    for (n, version) in [(8191, 39), (8192, 43), (16383, 43)] {
        let StatementKind::Binding { id, .. } = &mut p.statements[0].kind else {
            panic!()
        };
        *id = BindingId(n);
        let ir = save_ir(&p, file, depth).unwrap();
        assert_eq!(load_ir(&ir[..]).unwrap().program(), &p);
        let a: Json = serde_json::from_slice(&ir).unwrap();
        assert_eq!(a["format_version"], version);
        let vm = save_vm(&p, file, depth).unwrap();
        assert!(vm.starts_with(br#"{"vm_format_version":34,"#));
        assert_eq!(
            crate::run_bytecode(load_vm(&vm[..]).unwrap().program()).unwrap(),
            "true\n"
        );
    }
}

#[test]
fn counts_source_and_generated_functions_together() {
    let map = SourceMap::with_anonymous("functions.ceru", "fn empty()->void{} print([1]==[1]);");
    let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let mut p = crate::compile_source_to_ir(file).unwrap();
    let depth = NonZeroU32::new(4).unwrap();
    let mut f = p.function_definitions[0].clone();
    for (count, versions) in [(1024, (39, 34)), (1025, (43, 37)), (2048, (43, 37))] {
        while p.function_definitions.len() < count {
            f.id.0 = p.function_definitions.len();
            f.name = format!("empty{}", f.id.0);
            p.function_definitions.push(f.clone());
        }
        let ir = save_ir(&p, file, depth).unwrap();
        let vm = save_vm(&p, file, depth).unwrap();
        assert_eq!(load_ir(&ir[..]).unwrap().program(), &p);
        let a: Json = serde_json::from_slice(&ir).unwrap();
        let b: Json = serde_json::from_slice(&vm).unwrap();
        assert_eq!(a["format_version"], versions.0);
        assert_eq!(b["vm_format_version"], versions.1);
        assert_eq!(load_vm(&vm[..]).unwrap().program().functions.len(), count);
        if count == 2048 {
            for (mut image, ir) in [(a, true), (b, false)] {
                let mut extra = image["functions"][0].clone();
                if ir {
                    extra["signature"]["id"] = json!(2048);
                    extra["signature"]["name"] = json!("extra");
                } else {
                    extra["name"] = json!("extra");
                }
                image["functions"].as_array_mut().unwrap().push(extra);
                let bytes = serde_json::to_vec(&image).unwrap();
                if ir {
                    assert_eq!(load_ir(&bytes[..]).err(), Some("invalid function id"));
                } else {
                    assert_eq!(load_vm(&bytes[..]).err(), Some("too many functions"));
                }
            }
        }
    }
}

#[test]
fn specializations_use_the_smallest_binding_encoding_that_fits() {
    // Each const argument adds another body without copying the source text.
    let term = ["factor_with_a_long_name"; 10].join("*");
    let mut code = format!(
        "print([1]==[1]);fn f<const N:i64>()->void{{factor_with_a_long_name:=N;{}}}",
        format!("print({term});").repeat(60)
    );
    for i in 1..=25 {
        code.push_str(&format!("f::<{i}>();"));
        if !matches!(i, 21 | 23 | 25) {
            continue;
        }
        let (ast, sources) =
            crate::modules::parse_inline_with_sources("repeat.ceru", &code).unwrap();
        let p = crate::ir::builder::build(&ast).unwrap();
        let (node, binding) = largest_ids(&p);
        assert!(node < 32768 && binding < 8192);
        let bytes = save_ir_with_sources(&p, &sources, NonZeroU32::new(4).unwrap()).unwrap();
        let loaded = load_ir(&bytes[..]).unwrap();
        let expected = match i {
            21 => IR_COMPACT,
            23 => IR_ORDERED_BINDINGS,
            _ => IR_DENSE_BINDINGS,
        };
        assert_eq!(loaded.format_version(), expected);
        assert_eq!(bytes.len() > COMPACT_BYTES, i == 25);
        assert_eq!(loaded.program(), &p);
    }
}
