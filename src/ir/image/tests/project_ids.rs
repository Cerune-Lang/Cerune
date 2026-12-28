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
        (32_768, 1000, 1001, 60, 40),
        (65_535, 131_071, 131_070, 60, 44),
        (16_383, 131_072, 1000, 60, 53),
        (16_383, 1000, 131_072, 60, 53),
        (16_383, 262_143, 1000, 60, 53),
        (16_383, 1000, 262_143, 60, 53),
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
        for (bytes, key, version, versions) in [
            (ir, "/format_version", ir_version, [46, 50, 60]),
            (vm, "/vm_format_version", vm_version, [40, 44, 53]),
        ] {
            let image: Json = serde_json::from_slice(&bytes).unwrap();
            for other in versions {
                if other != version {
                    reject_edits(&image, &[(key, json!(other))]);
                }
            }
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
            if constant == 131_072 || constant == 262_143 {
                // Only the initializer requires the extra IDs. Lowering its ID
                // must also lower the format, even when the VM inlines its value.
                let node = "/constants/0/expression/0";
                assert_eq!(image.pointer(node), Some(&json!(constant)));
                reject_edits(&image, &[(node, json!(131_071)), (node, json!(262_144))]);
            }
            if statement == 262_143 {
                let node = if version == 60 {
                    "/entry/top_level/0/0"
                } else {
                    "/entry/instructions/1/0/0"
                };
                assert_eq!(image.pointer(node), Some(&json!(statement)));
                reject_edits(&image, &[(node, json!(131_071)), (node, json!(262_144))]);
            }
            if binding == 65_535 && version == 60 {
                let id = "/entry/top_level/0/4/bind/0";
                reject_edits(&image, &[(id, json!(32_767)), (id, json!(65_536))]);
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
    for (count, ir_version, vm_version) in [
        (2048, 46, 40),
        (2049, 50, 44),
        (4096, 50, 44),
        (4097, 60, 53),
        (8192, 60, 53),
    ] {
        while p.function_definitions.len() < count {
            f.id.0 = p.function_definitions.len();
            f.name = format!("empty{}", f.id.0);
            p.function_definitions.push(f.clone());
        }
        // Keep only one route's image in memory while checking the largest cases.
        for machine in [false, true] {
            let bytes = if machine {
                let vm = save_vm_with_sources(&p, &sources, depth).unwrap();
                let loaded = load_vm(&vm[..]).unwrap();
                assert_eq!(loaded.format_version(), vm_version);
                assert_eq!(loaded.program().functions.len(), count);
                assert_eq!(crate::run_bytecode(loaded.program()).unwrap(), "true\n");
                vm
            } else {
                let ir = save_ir_with_sources(&p, &sources, depth).unwrap();
                let loaded = load_ir(&ir[..]).unwrap();
                assert_eq!(loaded.format_version(), ir_version);
                assert_eq!(loaded.program(), &p);
                ir
            };
            if count == 4096 || count == 8192 {
                let mut image: Json = serde_json::from_slice(&bytes).unwrap();
                drop(bytes);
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
                drop(image);
                if machine {
                    assert_eq!(load_vm(&changed[..]).err(), Some("too many functions"));
                } else {
                    assert_eq!(load_ir(&changed[..]).err(), Some("invalid function id"));
                }
            }
        }
    }
    f.id.0 = p.function_definitions.len();
    f.name = format!("empty{}", f.id.0);
    p.function_definitions.push(f);
    for result in [
        save_ir_with_sources(&p, &sources, depth),
        save_vm_with_sources(&p, &sources, depth),
    ] {
        assert_eq!(result.err(), Some("too many functions"));
    }
}

#[test]
fn short_source_with_many_ownership_helpers_uses_the_next_available_capacity() {
    let mut code = String::from("import \"std:io\" as io;");
    for n in 0..21 {
        code.push_str(&format!(
            "fn sub{n}()->void{{t:=concat(\"p\",\"q\");mut x:=1;"
        ));
        code.push_str(&"x=1;".repeat(100));
        code.push('}');
    }
    code.push_str("sub0();print(1);");
    let app = crate::modules::from_source(&code).unwrap();
    let program = app.to_ir().unwrap();
    assert!((2049..=4096).contains(&program.function_definitions.len()));
    let depth = NonZeroU32::new(4).unwrap();
    let ir = save_ir_with_sources(&program, &app.sources, depth).unwrap();
    let loaded = load_ir(&ir[..]).unwrap();
    assert_eq!(loaded.format_version(), IR_EXPANDED_IDS);
    assert_eq!(loaded.program(), &program);
    assert_eq!(ir_executor::run(loaded.program()).unwrap(), "1\n");
    let vm = save_vm_with_sources(&program, &app.sources, depth).unwrap();
    let loaded = load_vm(&vm[..]).unwrap();
    assert_eq!(loaded.format_version(), VM_EXPANDED_IDS);
    assert_eq!(crate::run_bytecode(loaded.program()).unwrap(), "1\n");
}

#[test]
fn typed_constant_reference_can_require_more_ids_than_its_value() {
    let (mut p, sources) = project("const A:bool=true; print(A);");
    let StatementKind::Print { value } = &mut p.statements[0].kind else {
        panic!();
    };
    // The VM records the read separately from the instructions that copy A.
    value.id = NodeId(131_072);
    let bytes = save_vm_with_sources(&p, &sources, NonZeroU32::MIN).unwrap();
    let vm = load_vm(&bytes[..]).unwrap();
    assert_eq!(vm.format_version(), VM_EXPANDED_IDS);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), "true\n");
    let image: Json = serde_json::from_slice(&bytes).unwrap();
    let id = "/entry/constant_uses/0/2";
    assert_eq!(image.pointer(id), Some(&json!(131_072)));
    reject_edits(&image, &[(id, json!(131_071)), (id, json!(262_144))]);
}
