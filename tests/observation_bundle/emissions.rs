use super::{BUDGETS, Scratch, TARGETS, cli, success};
use cerune_lang::bytecode::{self, InstructionOrigin};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn save(input: &Path, output: &Path, flags: &[&str]) -> Value {
    let mut options = flags.to_vec();
    options.extend(["-o", output.to_str().unwrap()]);
    let result = cli("observe", input, &options);
    success(&result);
    assert!(result.stdout.is_empty());
    let m: Value =
        serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(m["schema"], "cerune-observation-v11");
    assert_eq!(m["executed"], false);
    assert_eq!(m["argument_count_limit"], 4096);
    assert_eq!(m["argument_byte_limit"], 1_048_576);
    assert_eq!(
        fs::read_dir(output).unwrap().count(),
        1 + m["artifacts"].as_object().unwrap().len()
    );
    m
}

#[test]
fn additional_emissions_match_individual_commands_before_and_after_native_passes() {
    let scratch = Scratch::new();
    let input =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/ir_stages/constant_candidates.ceru");
    for &target in TARGETS {
        let mut options = vec!["--target", target, "--call-depth-limit", "17"];
        options.extend(BUDGETS);
        for name in ["qbe", "asm", "wat", "bytecode", "llvm", "c"] {
            options.extend(["--emit", name]);
        }
        let plain = scratch.0.join(target);
        let base = save(&input, &plain, &options);
        assert_eq!(
            base["emissions"],
            json!(["bytecode", "c", "llvm", "qbe", "wat", "asm"])
        );
        let changed = scratch.0.join(format!("{target}-optimized"));
        let passes = ["--ssa", "--pass", "ssa-const-fold-v1", "--reuse-registers"];
        options.extend(passes);
        options.push("--object");
        let optimized = save(&input, &changed, &options);
        assert_eq!(optimized["object_assembly"], "reused_assembly");
        assert_eq!(optimized["artifacts"]["ssa"], "program.ssa.txt");
        assert!(changed.join("program.o").is_file());

        for (key, file, route) in [
            ("bytecode", "program.cebc", "emit-bytecode"),
            ("c", "program.c", "emit-c"),
            ("llvm", "program.ll", "emit-llvm"),
            ("llvm_origins", "program.origins.ll", "emit-llvm"),
            ("qbe", "program.qbe.ssa", "emit-qbe"),
            ("wat", "program.wat", "emit-wat"),
        ] {
            let mut args = BUDGETS.to_vec();
            if route != "emit-bytecode" {
                args.extend(["--call-depth-limit", "17"]);
                if route != "emit-wat" {
                    args.extend(["--target", target]);
                }
            }
            if key == "llvm_origins" {
                args.push("--annotate-origins");
            }
            let emitted = cli(route, &input, &args);
            success(&emitted);
            for (out, m) in [(&plain, &base), (&changed, &optimized)] {
                assert_eq!(m["artifacts"][key], file);
                assert_eq!(m["artifact_inputs"][key], "hir");
                assert!(
                    fs::read(out.join(file)).unwrap() == emitted.stdout,
                    "{target} {file}"
                );
            }
        }
        for (dir, m, from, flags) in [
            (&plain, &base, "mir", &[][..]),
            (&changed, &optimized, "folded_lir", &passes[..]),
        ] {
            let mut args = vec!["--target", target, "--call-depth-limit", "17"];
            args.extend(BUDGETS);
            args.extend(flags);
            let asm = cli("emit-asm", &input, &args);
            success(&asm);
            assert_eq!(m["artifacts"]["plain_assembly"], "program.s");
            assert_eq!(m["artifact_inputs"]["plain_assembly"], from);
            assert!(
                fs::read(dir.join("program.s")).unwrap() == asm.stdout,
                "{target} {from}"
            );
        }
    }
}

#[test]
fn bytecode_map_retains_function_local_pcs_imported_conditions_and_synthetic_instructions() {
    let scratch = Scratch::new();
    let input = scratch.0.join("main.ceru");
    fs::write(
        scratch.0.join("check.ceru"),
        "pub fn check(x: i64) -> void { print(\"星\"); if x > 0 { print(x); } }",
    )
    .unwrap();
    fs::write(
        &input,
        "import \"check.ceru\" as lib;\nfn main() -> void { lib::check(1); print(1 / 0); }",
    )
    .unwrap();
    let out = scratch.0.join("out");
    let m = save(
        &input,
        &out,
        &["--emit", "bytecode", "--target", TARGETS[0]],
    );
    assert_eq!(m["emissions"], json!(["bytecode"]));
    assert_eq!(m["artifacts"].as_object().unwrap().len(), 6);
    assert_eq!(m["artifacts"]["bytecode_map"], "program.bytecode-map.json");
    assert_eq!(m["artifact_inputs"]["bytecode_map"], "bytecode");
    let map: Value =
        serde_json::from_slice(&fs::read(out.join("program.bytecode-map.json")).unwrap()).unwrap();
    assert_eq!(map["schema"], "cerune-bytecode-map-v1");

    let hir = cerune_lang::modules::load(&input).unwrap().to_ir().unwrap();
    let program = bytecode::lower(&hir).unwrap();
    let mut rows = map["instructions"].as_array().unwrap().iter();
    let functions = program
        .functions
        .iter()
        .enumerate()
        .map(|(id, f)| (Some(id), &f.instructions));
    for (function, body) in functions.chain([(None, &program.instructions)]) {
        for (pc, instruction) in body.iter().enumerate() {
            let source = match instruction.origin {
                InstructionOrigin::Synthetic => Value::Null,
                InstructionOrigin::Source { node_id, span } => json!({
                    "file": span.source_id().index(), "node": node_id.0,
                    "start": span.start(), "end": span.end()
                }),
            };
            assert_eq!(
                rows.next().unwrap(),
                &json!({
                    "function": function, "pc": pc, "source": source,
                    "if_condition": instruction.if_condition.map(|node| node.0)
                })
            );
        }
    }
    assert!(rows.next().is_none());
}

#[test]
fn invalid_emissions_fail_before_writing() {
    let scratch = Scratch::new();
    let input = scratch.0.join("source.ceru");
    fs::write(&input, "print(1);").unwrap();
    let out = scratch.0.join("out");
    for flags in [
        &["--emit"][..],
        &["--emit", "unknown"],
        &["--emit", "--call-depth-limit", "17", "c"],
        &["--emit", "--string-heap-limit", "1024", "c"],
        &["--emit", "--array-heap-limit", "1024", "c"],
        &["--emit", "bytecode", "--emit", "bytecode"],
        &["--emit", "c", "--emit", "wat", "--emit", "c"],
    ] {
        let mut args = vec!["--target", TARGETS[0], "-o", out.to_str().unwrap()];
        args.extend(flags);
        let result = cli("observe", &input, &args);
        assert!(!result.status.success(), "{flags:?}");
        assert!(result.stdout.is_empty());
        assert!(!out.exists());
    }
}
