use super::{Scratch, TARGETS, cli, success};
use std::{fs, path::Path};

// Annotations add symbols. Compare the actual instructions in each format.
fn machine_code(bytes: &[u8]) -> &[u8] {
    let (start, len) = if bytes.starts_with(b"\x7fELF") {
        let elf = goblin::elf::Elf::parse(bytes).unwrap();
        let section = elf
            .section_headers
            .iter()
            .find(|s| elf.shdr_strtab.get_at(s.sh_name) == Some(".text"))
            .unwrap();
        (section.sh_offset as usize, section.sh_size as usize)
    } else {
        let coff = goblin::pe::Coff::parse(bytes).unwrap();
        let section = coff
            .sections
            .iter()
            .find(|s| s.name().unwrap() == ".text")
            .unwrap();
        (
            section.pointer_to_raw_data as usize,
            section.size_of_raw_data as usize,
        )
    };
    assert!(len > 0);
    &bytes[start..start + len]
}

#[test]
fn selected_assembly_matches_the_emitter_and_keeps_every_baseline_file() {
    let scratch = Scratch::new();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("experiments/timing/registers.ceru");
    for (n, target) in TARGETS.iter().enumerate() {
        for (kind, args) in [
            ("lir", &[][..]),
            ("ssa_lir", &["--ssa"]),
            ("folded_lir", &["--ssa", "--pass", "ssa-const-fold-v1"]),
            ("coalesced_lir", &["--ssa", "--pass", "ssa-copy-elim-v1"]),
            ("simplified_lir", &["--ssa", "--pass", "ssa-sccp-v1"]),
            ("hoisted_lir", &["--ssa", "--pass", "ssa-licm-v1"]),
        ] {
            let old = scratch.0.join(format!("{n}-{kind}-old"));
            let new = scratch.0.join(format!("{n}-{kind}-new"));
            let mut flags = vec!["--target", target];
            flags.extend(args);
            let observe = |out: &Path, mode| {
                let mut options = flags.clone();
                options.extend([mode, "-o", out.to_str().unwrap()]);
                success(&cli("observe", &input, &options));
            };
            observe(&old, "--lir");
            observe(&new, "--reuse-registers");
            for entry in fs::read_dir(&old).unwrap() {
                let name = entry.unwrap().file_name();
                if name != "manifest.json" {
                    assert_eq!(
                        fs::read(old.join(&name)).unwrap(),
                        fs::read(new.join(&name)).unwrap(),
                        "{name:?}"
                    );
                }
            }
            let json = |name: &str| {
                serde_json::from_slice::<serde_json::Value>(&fs::read(new.join(name)).unwrap())
                    .unwrap()
            };
            let m = json("manifest.json");
            assert_eq!(m["schema"], "cerune-observation-v9");
            assert_eq!(m["executed"], false);
            assert_eq!(m["artifact_inputs"]["reused_assembly"], kind);
            assert_eq!(m["artifact_inputs"]["register_record"], kind);
            assert_eq!(
                m["optimization_passes"].as_array().unwrap().last().unwrap(),
                "x86-64-reuse-loads-v1"
            );
            assert!(m["artifacts"][kind].is_string());
            let record = json("program.reused.json");
            assert_eq!(record["input"], kind);
            let pairs = record["reused_loads"].as_array().unwrap();
            assert!(!pairs.is_empty());
            for pair in pairs {
                let load = &pair["load"];
                let store = &pair["store"];
                assert_eq!(store["function"], load["function"]);
                assert_eq!(store["id"].as_u64().unwrap() + 1, load["id"]);
                assert_eq!(
                    store["lir_instruction"].as_u64().unwrap() + 1,
                    load["lir_instruction"]
                );
                assert!(pair["offset"].is_i64());
            }
            assert!(pairs.iter().any(|p| p["load"]["source"]["node"].is_number()
                && p["load"]["mir"]["instruction"].is_number()));
            let mut asm = flags.clone();
            asm.push("--annotate-origins");
            let plain = cli("emit-asm", &input, &asm);
            success(&plain);
            asm.push("--reuse-registers");
            let output = cli("emit-asm", &input, &asm);
            success(&output);
            assert_ne!(output.stdout, plain.stdout);
            assert_eq!(
                output.stdout,
                fs::read(new.join("program.reused.origins.s")).unwrap()
            );

            let object = |args: &[&str], path: &Path| {
                let mut args = args.to_vec();
                args.extend(["-o", path.to_str().unwrap()]);
                success(&cli("emit-obj", &input, &args));
                fs::read(path).unwrap()
            };
            let baseline = object(&flags, &new.join("base.o"));
            flags.push("--reuse-registers");
            let selected = object(&flags, &new.join("selected.o"));
            assert!(machine_code(&selected).len() < machine_code(&baseline).len());
            flags.push("--annotate-origins");
            let annotated = object(&flags, &new.join("with-origins.o"));
            assert!(
                machine_code(&selected) == machine_code(&annotated),
                "{kind} {target}"
            );
        }
    }
}

#[test]
fn register_selection_is_explicit_and_duplicates_fail_before_writing() {
    let scratch = Scratch::new();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("experiments/timing/registers.ceru");
    let out = scratch.0.join("result");
    for op in ["observe", "emit-asm", "emit-obj"] {
        let result = cli(
            op,
            &input,
            &[
                "--target",
                TARGETS[0],
                "--reuse-registers",
                "--reuse-registers",
                "-o",
                out.to_str().unwrap(),
            ],
        );
        assert!(!result.status.success());
        assert!(
            String::from_utf8(result.stderr)
                .unwrap()
                .contains("duplicate --reuse-registers")
        );
        assert!(!out.exists());
    }
    for op in ["run", "run-vm", "run-mir", "emit-c", "emit-wat", "emit-mir"] {
        let result = cli(op, &input, &["--reuse-registers"]);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}
