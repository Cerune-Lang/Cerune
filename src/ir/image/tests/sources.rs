use super::*;
use crate::project::read_targets;
use serde_json::json;
use std::path::Path;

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
