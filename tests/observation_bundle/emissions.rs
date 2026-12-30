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
        #[cfg(feature = "backend-qbe")]
        options.extend(["--emit", "qbe"]);
        for name in ["asm", "wat", "bytecode", "llvm", "c"] {
            options.extend(["--emit", name]);
        }
        let plain = scratch.0.join(target);
        let base = save(&input, &plain, &options);
        let expected = if cfg!(feature = "backend-qbe") {
            json!(["bytecode", "c", "llvm", "qbe", "wat", "asm"])
        } else {
            json!(["bytecode", "c", "llvm", "wat", "asm"])
        };
        assert_eq!(base["emissions"], expected);
        let changed = scratch.0.join(format!("{target}-optimized"));
        let passes = ["--ssa", "--pass", "ssa-const-fold-v1", "--reuse-registers"];
        options.extend(passes);
        options.push("--object");
        let optimized = save(&input, &changed, &options);
        assert_eq!(optimized["emissions"], expected);
        #[cfg(not(feature = "backend-qbe"))]
        for (dir, manifest) in [(&plain, &base), (&changed, &optimized)] {
            assert!(manifest["artifacts"].get("qbe").is_none());
            assert!(manifest["artifact_inputs"].get("qbe").is_none());
            assert!(!dir.join("program.qbe.ssa").exists());
        }
        assert_eq!(optimized["object_assembly"], "reused_assembly");
        assert_eq!(optimized["artifacts"]["ssa"], "program.ssa.txt");
        assert!(changed.join("program.o").is_file());

        for (key, file, route) in [
            ("bytecode", "program.cebc", "emit-bytecode"),
            ("c", "program.c", "emit-c"),
            ("llvm", "program.ll", "emit-llvm"),
            ("llvm_origins", "program.origins.ll", "emit-llvm"),
            #[cfg(feature = "backend-qbe")]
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
fn selected_objects_match_emit_obj_without_machine_listings() {
    let scratch = Scratch::new();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("experiments/timing/registers.ceru");
    for &target in TARGETS {
        for (assembly, from, flags) in [
            ("assembly", "mir", &[][..]),
            ("ssa_assembly", "ssa_lowered_mir", &["--ssa"]),
            (
                "folded_assembly",
                "folded_mir",
                &["--ssa", "--pass", "ssa-const-fold-v1"],
            ),
            (
                "reused_assembly",
                "folded_lir",
                &["--ssa", "--pass", "ssa-const-fold-v1", "--reuse-registers"],
            ),
        ] {
            for name in ["obj", "obj-origins"] {
                let case = format!("{target}-{assembly}-{name}");
                let out = scratch.0.join(&case);
                let mut args = vec!["--target", target, "--call-depth-limit", "17"];
                args.extend(BUDGETS);
                args.extend(flags);
                let mut options = args.clone();
                options.extend(["--emit", name]);
                let with_asm = flags.contains(&"--reuse-registers");
                if with_asm {
                    options.extend(["--emit", "asm"]);
                }
                let m = save(&input, &out, &options);
                assert_eq!(m["artifacts"]["object"], "program.o");
                assert_eq!(m["artifact_inputs"]["object"], from);
                assert!(m["artifacts"][from].is_string());
                for key in ["machine", "object_map", "origins"] {
                    assert!(m["artifacts"].get(key).is_none(), "{case}: {key}");
                }
                if with_asm {
                    assert_eq!(m["emissions"], json!(["asm", name]));
                    assert_eq!(m["artifact_inputs"]["plain_assembly"], from);
                    let asm = cli("emit-asm", &input, &args);
                    success(&asm);
                    assert!(
                        fs::read(out.join("program.s")).unwrap() == asm.stdout,
                        "{case}"
                    );
                } else {
                    assert_eq!(m["emissions"], json!([name]));
                    for key in ["lir", "ssa_lir", "folded_lir", "plain_assembly"] {
                        assert!(m["artifacts"].get(key).is_none(), "{case}: {key}");
                    }
                }
                if name == "obj-origins" {
                    assert_eq!(m["object_assembly"], assembly);
                    args.push("--annotate-origins");
                } else if with_asm {
                    assert_eq!(m["object_assembly"], "plain_assembly");
                } else {
                    assert!(m.get("object_assembly").is_none());
                }
                let object = out.with_extension("o");
                args.extend(["-o", object.to_str().unwrap()]);
                success(&cli("emit-obj", &input, &args));
                assert!(
                    fs::read(object).unwrap() == fs::read(out.join("program.o")).unwrap(),
                    "{case}"
                );
            }
        }
    }
}

#[test]
fn help_advertises_both_object_emissions() {
    let help = std::process::Command::new(env!("CARGO_BIN_EXE_cerune"))
        .arg("--help")
        .output()
        .unwrap();
    success(&help);
    let text = String::from_utf8(help.stdout).unwrap();
    let names = text
        .lines()
        .find(|line| line.trim_start().starts_with("--emit:"))
        .unwrap();
    for name in ["obj", "obj-origins"] {
        assert!(names.split([',', ' ']).any(|word| word == name));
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
        &["--emit", "obj", "--emit", "obj"],
        &["--emit", "obj-origins", "--emit", "obj-origins"],
        &["--emit", "obj", "--emit", "obj-origins"],
        &["--emit", "obj-origins", "--emit", "obj"],
        &["--object", "--emit", "obj"],
        &["--object", "--emit", "obj-origins"],
        &["--emit", "obj", "--object"],
        &["--emit", "obj-origins", "--object"],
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
