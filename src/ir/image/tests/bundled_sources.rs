use super::*;
use serde_json::json;

#[test]
fn large_bundled_imports_replay_with_and_without_process_tasks() {
    // The first set imports the same bundled modules as Repolarium's board.
    // Only the colour calculation runs, so neither case needs a child process.
    for (imports, tasks) in [
        (
            r#"import "std:env" as env;
               import "std:process::run" as child;
               import "std:process::task" as jobs;"#,
            true,
        ),
        (
            r#"import "std:gui::drag" as drag;
               import "std:draw::space" as space;"#,
            false,
        ),
    ] {
        let (ir, vm) = save(&format!(
            r#"import "std:gui" as ui;
               import "std:bytes" as scan;
               {imports}
               print(ui::rgb(0u8, 0u8, 42u8));"#
        ));
        let hir = load_ir(&ir[..]).unwrap();
        let machine = load_vm(&vm[..]).unwrap();
        assert_eq!(hir.format_version(), IR_WIDE_BUNDLE);
        assert_eq!(machine.format_version(), VM_WIDE_BUNDLE);
        assert_eq!(ir_executor::run(hir.program()).unwrap(), "42\n");
        assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "42\n");

        for map in [hir.sources(), machine.sources()] {
            let bundled: usize = map.files().skip(1).map(|file| file.text().len()).sum();
            assert!(bundled > MAX_SOURCE_BYTES);
            assert_eq!(super::super::process::has_task_wrapper(map), tasks);
        }
        for (bytes, key, previous, task_version) in [
            (ir, "/format_version", IR_PROJECT_IDS, IR_PROCESS_TASKS),
            (vm, "/vm_format_version", VM_PROJECT_IDS, VM_PROCESS_TASKS),
        ] {
            let image: Json = serde_json::from_slice(&bytes).unwrap();
            // Keep the byte count and every source offset intact.
            let text = image["imports"][0]["text"].as_str().unwrap();
            let changed = text.replacen(' ', "\t", 1);
            assert_ne!(changed, text);
            reject_edits(
                &image,
                &[
                    (key, json!(previous)),
                    (key, json!(task_version)),
                    ("/imports/0/text", json!(changed)),
                ],
            );
        }
    }
}

#[test]
fn small_task_import_cannot_claim_the_wide_bundle_format() {
    let (ir, vm) = save(r#"import "std:process::task" as jobs; print(1);"#);
    for (bytes, key, wide) in [
        (ir, "/format_version", IR_WIDE_BUNDLE),
        (vm, "/vm_format_version", VM_WIDE_BUNDLE),
    ] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        reject_edits(&image, &[(key, json!(wide))]);
    }
}
