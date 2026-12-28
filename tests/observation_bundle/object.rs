use super::{BUDGETS, Scratch, TARGETS, cli, success};
use serde_json::Value;
use std::{fs, path::Path};

#[test]
fn object_and_annotated_assembly_follow_the_same_lir() {
    let scratch = Scratch::new();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("experiments/timing/registers.ceru");
    for &target in TARGETS {
        for (lir, asm, flags) in [
            ("lir", "assembly", &[][..]),
            ("ssa_lir", "ssa_assembly", &["--ssa"]),
            (
                "folded_lir",
                "folded_assembly",
                &["--ssa", "--pass", "ssa-const-fold-v1"],
            ),
            (
                "coalesced_lir",
                "coalesced_assembly",
                &["--ssa", "--pass", "ssa-copy-elim-v1"],
            ),
            (
                "simplified_lir",
                "simplified_assembly",
                &["--ssa", "--pass", "ssa-sccp-v1"],
            ),
            (
                "hoisted_lir",
                "hoisted_assembly",
                &["--ssa", "--pass", "ssa-licm-v1"],
            ),
            ("lir", "reused_assembly", &["--reuse-registers"]),
            (
                "folded_lir",
                "reused_assembly",
                &["--ssa", "--pass", "ssa-const-fold-v1", "--reuse-registers"],
            ),
        ] {
            let name = format!("{target}-{lir}-{asm}");
            let old = scratch.0.join(format!("{name}-previous"));
            let new = scratch.0.join(&name);
            let mut options = vec!["--target", target];
            options.extend(BUDGETS);
            options.extend(flags);
            let save = |path: &Path, flag: &str| {
                let mut args = options.clone();
                args.extend([flag, "-o", path.to_str().unwrap()]);
                let result = cli("observe", &input, &args);
                success(&result);
                assert!(result.stdout.is_empty());
            };
            save(&old, "--lir");
            save(&new, "--object");
            for entry in fs::read_dir(&old).unwrap() {
                let file = entry.unwrap().file_name();
                if file != "manifest.json" {
                    assert!(
                        fs::read(old.join(&file)).unwrap() == fs::read(new.join(&file)).unwrap(),
                        "{name} changed {file:?}"
                    );
                }
            }
            let json = |file: &str| {
                serde_json::from_slice::<Value>(&fs::read(new.join(file)).unwrap()).unwrap()
            };
            let m = json("manifest.json");
            assert_eq!(m["schema"], "cerune-observation-v10");
            assert_eq!(m["executed"], false);
            assert_eq!(m["object_assembly"], asm);
            assert!(m["artifacts"][lir].is_string());
            for (key, file, from) in [
                ("machine", "program.machine.txt", lir),
                ("object_map", "program.object-map.txt", "machine"),
                ("origins", "program.origins.json", "machine"),
                ("object", "program.o", "machine"),
            ] {
                assert_eq!(m["artifacts"][key], file);
                assert_eq!(m["artifact_inputs"][key], from);
                assert!(new.join(file).metadata().unwrap().len() > 0);
            }
            assert_eq!(m["artifact_inputs"][asm], lir);
            let map = json("program.origins.json");
            let origins = map["origins"].as_array().unwrap();
            assert!(origins.iter().any(|row| row["source"]["node"].is_number()));
            if asm == "reused_assembly" {
                let record = json("program.reused.json");
                let pairs = record["reused_loads"].as_array().unwrap();
                assert!(!pairs.is_empty());
                for pair in pairs {
                    for reference in [&pair["store"], &pair["load"]] {
                        let row = &origins[reference["id"].as_u64().unwrap() as usize];
                        for field in ["id", "function", "lir_instruction", "source"] {
                            assert_eq!(row[field], reference[field], "{name} {field}");
                        }
                    }
                }
            }

            options.push("--annotate-origins");
            let assembly = cli("emit-asm", &input, &options);
            success(&assembly);
            let listing = m["artifacts"][asm].as_str().unwrap();
            assert!(
                assembly.stdout == fs::read(new.join(listing)).unwrap(),
                "{name}"
            );
            let object = scratch.0.join(format!("{name}.o"));
            options.extend(["-o", object.to_str().unwrap()]);
            success(&cli("emit-obj", &input, &options));
            assert!(
                fs::read(object).unwrap() == fs::read(new.join("program.o")).unwrap(),
                "{name}"
            );
        }
    }
}

#[test]
fn observing_an_object_neither_executes_a_trap_nor_overwrites_a_previous_result() {
    let scratch = Scratch::new();
    let input = scratch.0.join("trap.ceru");
    let out = scratch.0.join("out");
    fs::write(&input, "print(7); print(1 / 0);").unwrap();
    let args = [
        "--target",
        TARGETS[0],
        "--object",
        "--lir",
        "-o",
        out.to_str().unwrap(),
    ];
    let result = cli("observe", &input, &args);
    success(&result);
    assert!(result.stdout.is_empty());
    let path = out.join("program.o");
    let before = fs::read(&path).unwrap();
    assert!(before.starts_with(b"\x7fELF"));
    fs::write(&input, "print(8);").unwrap();
    assert!(!cli("observe", &input, &args).status.success());
    assert!(before == fs::read(path).unwrap());
}
