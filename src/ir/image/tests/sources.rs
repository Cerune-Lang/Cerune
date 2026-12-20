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
fn bundled_text_is_counted_once_in_the_total_source_limit() {
    let code = r#"import "std:option" as a; import "std:option" as b; print(1);"#;
    let app = crate::modules::from_source(code).unwrap();
    assert_eq!(app.sources.files().count(), 2);
    let used: usize = app.sources.files().map(|s| s.text().len()).sum();
    let exact = format!("{code}{}", " ".repeat(MAX_SOURCE_BYTES - used));
    let limit = NonZeroU32::new(4).unwrap();
    let app = crate::modules::from_source(&exact).unwrap();
    let program = app.to_ir().unwrap();
    let excess = format!("{exact} ");
    for save in [save_ir_with_sources, save_vm_with_sources] {
        let bytes = save(&program, &app.sources, limit).unwrap();
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        reject_edits(&image, &[("/source_text", json!(excess))]);
        let too_large = crate::modules::from_source(&excess).unwrap();
        assert_eq!(
            save(&program, &too_large.sources, limit).unwrap_err(),
            "source too large"
        );
    }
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
