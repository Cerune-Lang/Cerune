use super::*;
use crate::project::read_targets;
use serde_json::json;
use std::path::Path;

const OPTIONAL_BYTE: &str = include_str!("../../../../experiments/images/optional_byte.ceru");

#[test]
fn bundled_import_keeps_its_definition_and_the_callers_source() {
    let app = crate::modules::from_source(OPTIONAL_BYTE).unwrap();
    let program = app.to_ir().unwrap();
    let limit = NonZeroU32::new(4).unwrap();
    let a = save_ir_with_sources(&program, &app.sources, limit).unwrap();
    let b = save_vm_with_sources(&program, &app.sources, limit).unwrap();
    let hir = load_ir(&a[..]).unwrap();
    let vm = load_vm(&b[..]).unwrap();
    for map in [hir.sources(), vm.sources()] {
        assert_eq!(map.files().count(), app.sources.files().count());
        for (loaded, original) in map.files().zip(app.sources.files()) {
            assert_eq!(loaded.id(), original.id());
            assert_eq!(loaded.kind(), original.kind());
            assert_eq!(loaded.name(), original.name());
            assert_eq!(loaded.text(), original.text());
        }
    }
    assert_eq!(hir.program(), &program);
    let option = hir
        .program()
        .type_definitions
        .iter()
        .find(|d| d.generic_origin.is_some())
        .unwrap();
    let origin = option.generic_origin.as_ref().unwrap();
    assert_eq!(origin.definition.source_id().index(), 2);
    assert_eq!(origin.calls[0].span.source_id().index(), 1);
    assert_eq!(vm.generic_origin(&option.name), Some(origin));
    assert_eq!(
        ir_executor::run_with_call_limit(hir.program(), limit).unwrap(),
        "0\n255\n-1\n"
    );
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), "0\n255\n-1\n");

    for (bytes, key, version) in [(a, "format_version", 32), (b, "vm_format_version", 27)] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(image[key], version);
        let bundled = &image["imports"][0];
        assert_eq!(bundled["name"], "std:option");
        assert_eq!(bundled["standard_version"], 1);
        let text = bundled["text"].as_str().unwrap();
        let mut unmarked = bundled.clone();
        unmarked.as_object_mut().unwrap().remove("standard_version");
        let mut duplicate = bundled.clone();
        duplicate["id"] = json!(3);
        reject_edits(
            &image,
            &[
                (&format!("/{key}"), json!(version - 1)),
                ("/imports/0/id", json!(1)),
                ("/imports/0/name", json!("std:unknown")),
                ("/imports/0/name", json!("std:result")),
                ("/imports/0/name", json!("option.ceru")),
                ("/imports/0/standard_version", json!(2)),
                ("/imports/0/standard_version", Json::Null),
                ("/imports/0/text", json!(text.replace("Some", "Else"))),
                ("/imports", json!([unmarked])),
                ("/imports", json!([bundled, duplicate])),
            ],
        );
    }
}

#[test]
fn bundled_text_uses_the_old_format_until_the_combined_limit_is_exceeded() {
    let code = r#"import "std:option" as a; import "std:option" as b; print(1);"#;
    let app = crate::modules::from_source(code).unwrap();
    assert_eq!(app.sources.files().count(), 2);
    let used: usize = app.sources.files().map(|s| s.text().len()).sum();
    let exact = format!("{code}{}", " ".repeat(MAX_SOURCE_BYTES - used));
    let limit = NonZeroU32::new(4).unwrap();
    let app = crate::modules::from_source(&exact).unwrap();
    let program = app.to_ir().unwrap();
    let excess = format!("{exact} ");
    let extended = crate::modules::from_source(&excess).unwrap();
    let extended_ir = extended.to_ir().unwrap();
    assert_eq!(extended.sources.files().count(), 2);
    for (index, save) in [save_ir_with_sources, save_vm_with_sources]
        .into_iter()
        .enumerate()
    {
        let (key, old, new) = [("format_version", 32, 42), ("vm_format_version", 27, 36)][index];
        let bytes = save(&program, &app.sources, limit).unwrap();
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(image[key], old);
        reject_edits(
            &image,
            &[
                ("/source_text", json!(excess)),
                (&format!("/{key}"), json!(new)),
            ],
        );
        let bytes = save(&extended_ir, &extended.sources, limit).unwrap();
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(image[key], new);
        assert_eq!(image["imports"].as_array().unwrap().len(), 1);
        let text = image["imports"][0]["text"].as_str().unwrap();
        reject_edits(
            &image,
            &[
                ("/source_text", json!(exact)),
                (&format!("/{key}"), json!(old)),
                ("/imports/0/standard_version", json!(2)),
                ("/imports/0/text", json!(text.replace("Some", "Else"))),
            ],
        );
    }
}

#[test]
fn user_files_keep_their_limit_and_bundled_reads_keep_their_identity() {
    let code = r#"import "std:option" as opt; const N:i64=1+2; sea:=N; print(sea);"#;
    let exact = format!("{code}{}", " ".repeat(MAX_SOURCE_BYTES - code.len()));
    let excess = format!("{exact} ");
    let (ir, vm) = save(&exact);
    let a = load_ir(&ir[..]).unwrap();
    let b = load_vm(&vm[..]).unwrap();
    for map in [a.sources(), b.sources()] {
        assert_eq!(map.files().next().unwrap().text(), exact);
        assert_eq!(map.files().count(), 2);
    }
    assert_eq!(ir_executor::run(a.program()).unwrap(), "3\n");
    assert_eq!(crate::run_bytecode(b.program()).unwrap(), "3\n");
    for bytes in [&ir, &vm] {
        let image: Json = serde_json::from_slice(bytes).unwrap();
        reject_edits(&image, &[("/source_text", json!(excess))]);
    }
    let too_large = crate::modules::from_source(&excess).unwrap();
    for save in [save_ir_with_sources, save_vm_with_sources] {
        assert_eq!(
            save(a.program(), &too_large.sources, NonZeroU32::new(4).unwrap()).unwrap_err(),
            "source too large"
        );
    }
    let image: Json = serde_json::from_slice(&ir).unwrap();
    assert_eq!(image["node_fields"], "id,file,start,end,op;read=id,name,ty");
    let path = "/entry/top_level/1/4/print_i64/4/read";
    let row = image.pointer(path).unwrap();
    assert_eq!(row[1], "sea");
    let named = json!({"id":row[0],"name":row[1],"ty":row[2]});
    // The same keys and colons counted by ImageNodes.lean.
    assert_eq!(
        serde_json::to_vec(&named).unwrap().len(),
        serde_json::to_vec(row).unwrap().len() + 17
    );
    reject_edits(
        &image,
        &[
            ("/node_fields", json!("id,file,start,end,op")),
            (
                "/node_fields",
                json!("id,file,start,end,op;read=name,id,ty"),
            ),
            (path, named),
            (path, json!([row[0], row[1]])),
            (path, json!([row[0], row[1], row[2], 0])),
            (path, json!([row[1], row[0], row[2]])),
            (path, json!([999, row[1], row[2]])),
            (path, json!([row[0], "sky", row[2]])),
            (path, json!([row[0], row[1], "bool"])),
        ],
    );
    let (legacy, _) = save(code);
    let legacy: Json = serde_json::from_slice(&legacy).unwrap();
    reject_edits(
        &legacy,
        &[("/entry/top_level/1/op/print_i64/op/read", row.clone())],
    );
}

#[test]
fn multi_file_read_ids_restore_the_local_declaration_and_keep_old_formats_strict() {
    let code = "flag := true; x: i64 = 7; print(x); flush();";
    let make = |extra: usize| {
        let mut sources = SourceMap::new();
        let id = sources.add("main.ceru", code);
        let file = sources.get(id).unwrap();
        let program = crate::compile_source_to_ir(file).unwrap();
        sources.add(
            "lib.ceru",
            " ".repeat(MAX_SOURCE_BYTES - code.len() + extra),
        );
        let limit = NonZeroU32::new(4).unwrap();
        let ir = save_ir_with_sources(&program, &sources, limit).unwrap();
        let vm = save_vm_with_sources(&program, &sources, limit).unwrap();
        let loaded = load_ir(&ir[..]).unwrap();
        assert_eq!(loaded.program(), &program);
        assert_eq!(ir_executor::run(loaded.program()).unwrap(), "7\n");
        assert_eq!(
            crate::run_bytecode(load_vm(&vm[..]).unwrap().program()).unwrap(),
            "7\n"
        );
        (
            serde_json::from_slice::<Json>(&ir).unwrap(),
            serde_json::from_slice::<Json>(&vm).unwrap(),
        )
    };
    let (small, old_vm) = make(0);
    let (large, vm) = make(1);
    assert_eq!(small["format_version"], IR_FLUSH);
    assert_eq!(old_vm["vm_format_version"], VM_FLUSH);
    assert_eq!(large["format_version"], IR_MULTI_FILE);
    assert_eq!(vm["vm_format_version"], VM_MULTI_FILE);
    let read = "/entry/top_level/2/4/print_i64/4/read";
    let flag = large.pointer("/entry/top_level/0/4/bind/0").unwrap();
    let id = large.pointer(read).unwrap();
    let old = small.pointer(read).unwrap();
    assert_eq!(id.as_u64(), old[0].as_u64());
    assert_ne!(flag, id);
    assert_eq!(old[1], "x");
    let file = "/imports/0/text";
    reject_edits(
        &small,
        &[
            (read, id.clone()),
            (file, large.pointer(file).unwrap().clone()),
        ],
    );
    reject_edits(
        &large,
        &[
            (read, old.clone()),
            (read, flag.clone()),
            (read, json!(65535)),
            ("/node_fields", small["node_fields"].clone()),
            ("/format_version", json!(IR_FLUSH)),
            (file, small.pointer(file).unwrap().clone()),
        ],
    );
    reject_edits(&old_vm, &[(file, vm.pointer(file).unwrap().clone())]);
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_FLUSH)),
            (file, old_vm.pointer(file).unwrap().clone()),
            (file, json!(" ".repeat(MAX_SOURCE_BYTES + 1))),
        ],
    );
}

#[test]
fn large_project_capacity_requires_a_wide_user_file_or_more_than_64_kib() {
    let code = "const N:i64=1+1; x:=N; print(x);";
    let mut sources = SourceMap::new();
    let id = sources.add("main.ceru", code);
    let mut program = crate::compile_source_to_ir(sources.get(id).unwrap()).unwrap();
    let depth = NonZeroU32::new(4).unwrap();
    sources.add("a.ceru", " ".repeat(MAX_SOURCE_BYTES));
    sources.add("b.ceru", " ".repeat(MAX_SOURCE_BYTES - code.len()));
    let mut wide = SourceMap::new();
    wide.add("main.ceru", code);
    wide.add("a.ceru", " ".repeat(MAX_SOURCE_BYTES + 1));
    for (old, version, key) in [
        (
            save_ir_with_sources(&program, &sources, depth).unwrap(),
            IR_LARGE_PROJECT,
            "/format_version",
        ),
        (
            save_vm_with_sources(&program, &sources, depth).unwrap(),
            VM_LARGE_PROJECT,
            "/vm_format_version",
        ),
    ] {
        let legacy: Json = serde_json::from_slice(&old).unwrap();
        assert_eq!(legacy.pointer(key).unwrap(), version - 1);
        reject_edits(&legacy, &[(key, json!(version))]);
    }
    sources.add("c.ceru", " ");
    program.constant_definitions[0].initializer.id = NodeId(131_071);
    for (map, test_size) in [(&sources, false), (&wide, true)] {
        let ir = save_ir_with_sources(&program, map, depth).unwrap();
        let vm = save_vm_with_sources(&program, map, depth).unwrap();
        assert_eq!(load_ir(ir.as_slice()).unwrap().program(), &program);
        assert_eq!(
            load_vm(vm.as_slice()).unwrap().constants(),
            program.constant_definitions
        );
        for (bytes, version, key) in [
            (ir, IR_LARGE_PROJECT, "/format_version"),
            (vm, VM_LARGE_PROJECT, "/vm_format_version"),
        ] {
            let mut image: Json = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(image.pointer(key).unwrap(), version);
            reject_edits(
                &image,
                &[
                    (key, json!(version - 1)),
                    ("/constants/0/expression/0", json!(131_072)),
                    (
                        "/imports/0/text",
                        json!(" ".repeat(MAX_PROJECT_FILE_BYTES + 1)),
                    ),
                ],
            );
            if test_size {
                let check = |bytes: &[u8]| {
                    if version == IR_LARGE_PROJECT {
                        load_ir(bytes).err()
                    } else {
                        load_vm(bytes).err()
                    }
                };
                let mut padded = serde_json::to_vec(&image).unwrap();
                padded.resize(MAX_BYTES, b' ');
                assert_eq!(check(&padded), None);
                padded.push(b' ');
                assert_eq!(check(&padded), Some("image too large"));
                *image.pointer_mut(key).unwrap() = json!(version - 1);
                let mut forged = serde_json::to_vec(&image).unwrap();
                forged.resize(COMPACT_BYTES + 1, b' ');
                assert_eq!(check(&forged), Some("image too large"));
            }
        }
    }
}

#[test]
fn indexed_reads_bound_the_total_size_of_restored_names() {
    let mut sources = SourceMap::new();
    let file = sources.add("main.ceru", "x:=1; print(x);");
    let program = crate::compile_source_to_ir(sources.get(file).unwrap()).unwrap();
    sources.add("lib.ceru", " ".repeat(MAX_SOURCE_BYTES));
    let bytes = save_ir_with_sources(&program, &sources, NonZeroU32::new(1).unwrap()).unwrap();
    let mut image: Json = serde_json::from_slice(&bytes).unwrap();
    let body = image["entry"]["top_level"].as_array_mut().unwrap();
    let op = body[1].clone();
    body[0][4]["bind"][1] = json!("x".repeat(MAX_SOURCE_BYTES));
    for index in 1..=MAX_READ_NAME_BYTES / MAX_SOURCE_BYTES {
        let mut extra = op.clone();
        extra[0] = json!(2 * index + 2);
        extra[4]["print_i64"][0] = json!(2 * index + 3);
        body.push(extra);
    }
    let edited = serde_json::to_vec(&image).unwrap();
    assert_eq!(
        load_ir(edited.as_slice()).err(),
        Some("expanded binding names too large")
    );
}

fn package_images() -> (Json, Json) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project_dependencies");
    let manifest = root.join("Cerune.toml");
    let app = read_targets(&manifest)
        .unwrap()
        .load_application(&manifest, &root, "report")
        .unwrap();
    let ir = app.to_ir().unwrap();
    let limit = NonZeroU32::new(4).unwrap();
    let a = save_ir_with_sources(&ir, &app.sources, limit).unwrap();
    let b = save_vm_with_sources(&ir, &app.sources, limit).unwrap();
    let hir = load_ir(&a[..]).unwrap();
    let vm = load_vm(&b[..]).unwrap();
    for sources in [hir.sources(), vm.sources()] {
        let files: Vec<_> = sources
            .files()
            .map(|s| (s.id().index(), s.name()))
            .collect();
        assert_eq!(
            files,
            [
                (1, "src/main.ceru"),
                (2, "packages/temperature/src/degrees.ceru"),
                (3, "packages/temperature/src/scale.ceru")
            ]
        );
    }
    assert_eq!(hir.program(), &ir);
    assert_eq!(
        crate::ir_executor::run_with_call_limit(hir.program(), limit).unwrap(),
        "68\n"
    );
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), "68\n");
    (
        serde_json::from_slice(&a).unwrap(),
        serde_json::from_slice(&b).unwrap(),
    )
}

#[test]
fn dependencies_keep_their_own_file_numbers_and_spans() {
    let (ir, vm) = package_images();
    assert_eq!(ir["format_version"], 19);
    assert_eq!(vm["vm_format_version"], 14);
    for image in [&ir, &vm] {
        let mut marked = image["imports"][0].clone();
        marked["standard_version"] = Json::Null;
        reject_edits(image, &[("/imports/0", marked)]);
        reject_edits(
            image,
            &[
                ("/source_id", json!(0)),
                ("/imports", json!([])),
                ("/imports/0/id", json!(1)),
                ("/imports/1/id", json!(4)),
                ("/imports/0/name", json!("src/main.ceru")),
                ("/imports/1/name", json!("../other.ceru")),
                ("/source_name", json!("D:/outside.ceru")),
                ("/imports/1/name", json!("std:env")),
                ("/imports/1/text", json!("")),
                ("/source_text", json!("x".repeat(MAX_SOURCE_BYTES))),
            ],
        );
    }
    // The declaration starts at byte 0. Move it into a multibyte character
    // without changing the length of the file or any instruction.
    for (image, key) in [(&ir, "span"), (&vm, "declaration")] {
        let mut copy = image.clone();
        let text = copy["imports"][1]["text"].as_str().unwrap();
        copy["imports"][1]["text"] = json!(format!("月{}", &text[3..]));
        copy["functions"][2][key]["start"] = json!(1);
        let data = serde_json::to_vec(&copy).unwrap();
        let error = if key == "span" {
            load_ir(&data[..]).err()
        } else {
            load_vm(&data[..]).err()
        };
        assert_eq!(error, Some("invalid source reference or UTF-8 span"));
    }
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(18)),
            ("/functions/0/span/file", json!(2)),
            ("/functions/1/span/file", json!(4)),
            ("/functions/1/signature/parameters/0/span/file", json!(1)),
            ("/functions/1/body/0/file", json!(3)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(13)),
            ("/functions/0/declaration/file", json!(2)),
            ("/functions/1/declaration/file", json!(4)),
            ("/functions/1/body/instructions/0/origin/1/file", json!(3)),
        ],
    );
}
