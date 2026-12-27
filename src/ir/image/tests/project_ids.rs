use super::*;
use serde_json::json;

fn project(code: &str) -> (Program, SourceMap) {
    let mut sources = SourceMap::new();
    let id = sources.add("app.ceru", code);
    let program = crate::compile_source_to_ir(sources.get(id).unwrap()).unwrap();
    sources.add("other.ceru", " ".repeat(MAX_SOURCE_BYTES));
    (program, sources)
}

#[test]
fn multi_file_ids_follow_the_declarations_and_origins_stored_on_each_route() {
    let (original, sources) = project("const N:i64=1+1; spare:=N; print(N);");
    let depth = NonZeroU32::new(4).unwrap();
    for (binding, statement, constant, ir_version, vm_version) in [
        (16_383, 65_535, 1000, 46, 40),
        (16_384, 65_535, 1000, 50, 40),
        (16_383, 65_536, 1000, 50, 44),
        (16_383, 1000, 65_536, 50, 44),
        (32_767, 131_071, 131_070, 50, 44),
    ] {
        let mut p = original.clone();
        let StatementKind::Binding { id, .. } = &mut p.statements[0].kind else {
            panic!()
        };
        *id = BindingId(binding);
        p.statements[0].id = NodeId(statement);
        p.constant_definitions[0].initializer.id = NodeId(constant);
        let ir = save_ir_with_sources(&p, &sources, depth).unwrap();
        let vm = save_vm_with_sources(&p, &sources, depth).unwrap();
        let loaded = load_ir(&ir[..]).unwrap();
        assert_eq!(loaded.format_version(), ir_version);
        assert_eq!(loaded.program(), &p);
        assert_eq!(ir_executor::run(loaded.program()).unwrap(), "2\n");
        let loaded = load_vm(&vm[..]).unwrap();
        assert_eq!(loaded.format_version(), vm_version);
        assert_eq!(loaded.constants(), p.constant_definitions);
        assert_eq!(crate::run_bytecode(loaded.program()).unwrap(), "2\n");
        for (bytes, key, version, small, wide) in [
            (ir, "/format_version", ir_version, 46, 50),
            (vm, "/vm_format_version", vm_version, 40, 44),
        ] {
            let image: Json = serde_json::from_slice(&bytes).unwrap();
            let other = if version == small { wide } else { small };
            reject_edits(&image, &[(key, json!(other))]);
            if constant == 65_536 {
                // A lowered constant is now within the old limit. The source size
                // and the larger ID capacity must both justify the header.
                reject_edits(
                    &image,
                    &[
                        ("/constants/0/expression/0", json!(1001)),
                        ("/constants/0/expression/0", json!(131_072)),
                        ("/imports/0/text", json!(" ")),
                        ("/imports/0/text", json!(" ".repeat(MAX_SOURCE_BYTES + 1))),
                    ],
                );
            }
            if binding == 32_767 && version == IR_PROJECT_IDS {
                reject_edits(&image, &[("/entry/top_level/0/4/bind/0", json!(32_768))]);
            }
        }
    }
}

#[test]
fn generated_helpers_count_even_when_multi_file_sources_fit_in_64_kib() {
    let (mut p, sources) = project("fn empty()->void{} print([1]==[1]);");
    assert!(p.function_definitions.iter().any(|f| f.lowering.is_some()));
    let depth = NonZeroU32::new(4).unwrap();
    let mut f = p
        .function_definitions
        .iter()
        .find(|f| f.name == "empty")
        .unwrap()
        .clone();
    for (count, ir_version, vm_version) in [(2048, 46, 40), (2049, 50, 44), (4096, 50, 44)] {
        while p.function_definitions.len() < count {
            f.id.0 = p.function_definitions.len();
            f.name = format!("empty{}", f.id.0);
            p.function_definitions.push(f.clone());
        }
        let ir = save_ir_with_sources(&p, &sources, depth).unwrap();
        let vm = save_vm_with_sources(&p, &sources, depth).unwrap();
        let loaded = load_ir(&ir[..]).unwrap();
        assert_eq!(loaded.format_version(), ir_version);
        assert_eq!(loaded.program(), &p);
        let loaded = load_vm(&vm[..]).unwrap();
        assert_eq!(loaded.format_version(), vm_version);
        assert_eq!(loaded.program().functions.len(), count);
        assert_eq!(crate::run_bytecode(loaded.program()).unwrap(), "true\n");
        if count == 4096 {
            for (bytes, machine) in [(ir, false), (vm, true)] {
                let mut image: Json = serde_json::from_slice(&bytes).unwrap();
                let functions = image["functions"].as_array_mut().unwrap();
                let mut extra = functions.last().unwrap().clone();
                if machine {
                    extra["name"] = json!("extra");
                } else {
                    extra["signature"]["name"] = json!("extra");
                    extra["signature"]["id"] = json!(count);
                }
                functions.push(extra);
                let changed = serde_json::to_vec(&image).unwrap();
                if machine {
                    assert_eq!(load_vm(&changed[..]).err(), Some("too many functions"));
                } else {
                    assert_eq!(load_ir(&changed[..]).err(), Some("invalid function id"));
                }
            }
        }
    }
}
