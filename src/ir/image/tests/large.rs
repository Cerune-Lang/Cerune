use super::*;
use serde_json::json;

#[test]
fn all_functions_count_towards_the_image_limit() {
    let functions = |count| {
        (1..=count)
            .map(|n| format!("fn task{n}() -> void {{}}\n"))
            .collect::<String>()
    };
    let (ir, vm) = images(&functions(64));
    assert_eq!(ir["format_version"], 6);
    assert_eq!(vm["vm_format_version"], 1);
    reject_edits(&ir, &[("/format_version", json!(34))]);
    reject_edits(&vm, &[("/vm_format_version", json!(29))]);
    for n in [65, 128] {
        let (ir, mut vm) = images(&functions(n));
        assert_eq!(ir["format_version"], 34);
        assert_eq!(vm["vm_format_version"], 29);
        reject_edits(&ir, &[("/format_version", json!(IR_WIDE))]);
        reject_edits(&vm, &[("/vm_format_version", json!(VM_WIDE))]);
        if n == 128 {
            // Append to the original named encoding to exercise the old reader.
            let mut ir = ir;
            let mut extra = ir["functions"][0].clone();
            extra["signature"]["id"] = json!(128);
            extra["signature"]["name"] = json!("task129");
            ir["functions"].as_array_mut().unwrap().push(extra);
            assert_eq!(
                load_ir(&serde_json::to_vec(&ir).unwrap()[..]).err(),
                Some("invalid function id")
            );
            let mut extra = vm["functions"][0].clone();
            extra["name"] = json!("task129");
            vm["functions"].as_array_mut().unwrap().push(extra);
            assert_eq!(
                load_vm(&serde_json::to_vec(&vm).unwrap()[..]).err(),
                Some("too many functions")
            );
        }
    }
    let (ir, vm) = images(&functions(129));
    assert_eq!(ir["format_version"], IR_EXPANDED_IDS);
    assert_eq!(vm["vm_format_version"], VM_EXPANDED_IDS);
    reject_edits(&ir, &[("/format_version", json!(IR_LARGE))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_LARGE))]);
}

#[test]
fn node_numbers_include_constants_and_stop_at_4095() {
    let code = "const N:i64=1+1; print(N);";
    let map = SourceMap::with_anonymous("high.ceru", code);
    let source = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let depth = NonZeroU32::new(3).unwrap();
    for is_constant in [true, false] {
        let mut program = crate::compile_source_to_ir(source).unwrap();
        if is_constant {
            program.constant_definitions[0].initializer.id = NodeId(4095);
        } else {
            program.statements[0].id = NodeId(4095);
        }
        let ir = save_ir(&program, source, depth).unwrap();
        let vm = save_vm(&program, source, depth).unwrap();
        assert_eq!(load_ir(&ir[..]).unwrap().program(), &program);
        let loaded = load_vm(&vm[..]).unwrap();
        assert_eq!(loaded.constants(), program.constant_definitions);
        assert_eq!(crate::run_bytecode(loaded.program()).unwrap(), "2\n");
        for (bytes, key, origin, version, old) in [
            (ir, "format_version", "/entry/top_level/0/id", 34, 27),
            (
                vm,
                "vm_format_version",
                "/entry/instructions/1/origin/0",
                29,
                22,
            ),
        ] {
            let image: Json = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(image[key], version);
            let pointer = if is_constant {
                "/constants/0/expression/id"
            } else {
                origin
            };
            assert_eq!(image.pointer(pointer), Some(&json!(4095)));
            reject_edits(
                &image,
                &[(pointer, json!(4096)), (&format!("/{key}"), json!(old))],
            );
        }
    }
}

#[test]
fn global_binding_ids_and_local_vm_slots_have_independent_limits() {
    let mut code = String::new();
    for n in 0..=256 {
        code.push_str(&format!("x{n}:={n};"));
    }
    let (mut ir, _) = compiled(&code);
    assert_eq!(ir.format_version, 34);
    let mut saved = serde_json::to_value(&ir).unwrap();
    let last = "/entry/top_level/256/op/bind/declaration/id";
    *saved.pointer_mut(last).unwrap() = json!(1023);
    load_ir(&serde_json::to_vec(&saved).unwrap()[..]).unwrap();
    reject_edits(&saved, &[(last, json!(1024))]);
    ir.format_version = IR_WIDE;
    assert!(load(&serde_json::to_vec(&ir).unwrap()[..]).is_err());
    // A single body with 257 locals still exceeds the VM limit.
    let map = SourceMap::with_anonymous("locals.ceru", code);
    let source = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let program = crate::compile_source_to_ir(source).unwrap();
    let depth = NonZeroU32::new(3).unwrap();
    assert_eq!(
        save_vm(&program, source, depth).unwrap_err(),
        "invalid VM body size"
    );
    assert_eq!(
        save_vm_with_sources(&program, &map, depth).unwrap_err(),
        "invalid VM body size"
    );
    assert_eq!(
        save_vm_with_sources_detailed(&program, &map, depth).unwrap_err(),
        VmSaveError::BodySize {
            function: None,
            slots: 257,
            slot_limit: 256,
            instructions: 515,
            instruction_limit: 2050,
        }
    );
}

#[test]
fn vm_entry_accepts_both_exact_limits() {
    let locals = (0..256).map(|i| format!("x{i}:={i};")).collect::<String>();
    let (_, vm) = images(&format!("{locals}{}flush();", "print(1);".repeat(768)));
    assert_eq!(vm["entry"]["slots"].as_array().unwrap().len(), 256);
    assert_eq!(vm["entry"]["instructions"].as_array().unwrap().len(), 2050);
}

#[test]
fn large_images_keep_the_vm_instruction_limit_per_body() {
    let (_, vm) = images(&"print(1);".repeat(1024));
    let mut steps = vm["entry"]["instructions"].as_array().unwrap().clone();
    assert_eq!(steps.len(), 2049);
    steps.splice(0..0, steps[0..2].to_vec());
    let mut changed = vm;
    changed["entry"]["instructions"] = json!(steps);
    let bytes = serde_json::to_vec(&changed).unwrap();
    assert_eq!(load_vm(&bytes[..]).err(), Some("invalid VM body size"));
}

#[test]
fn large_source_name_and_image_sizes_are_checked_independently() {
    let code = "print(1);";
    let map = SourceMap::with_anonymous("a".repeat(WIDE_BYTES), code);
    let source = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let program = crate::compile_source_to_ir(source).unwrap();
    let depth = NonZeroU32::new(3).unwrap();
    for (mut bytes, vm) in [
        (save_ir(&program, source, depth).unwrap(), false),
        (save_vm(&program, source, depth).unwrap(), true),
    ] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        if vm {
            assert_eq!(image["vm_format_version"], 29);
        } else {
            assert_eq!(image["format_version"], 34);
        }
        reject_edits(
            &image,
            &[("/source_name", json!("a".repeat(WIDE_BYTES + 1)))],
        );
        let check = |data: &[u8]| {
            if vm {
                load_vm(data).err()
            } else {
                load_ir(data).err()
            }
        };
        bytes.resize(512 * 1024, b' ');
        assert_eq!(check(&bytes), None);
        bytes.push(b' ');
        assert_eq!(check(&bytes), Some("image too large"));
    }
}
