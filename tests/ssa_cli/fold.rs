use super::cli;
use cerune_lang::{
    compile_to_ir,
    mir::{
        self,
        ssa::{
            self,
            fold::{PASS, Reason, fold},
        },
    },
    ssa_executor,
};
use serde_json::json;
use std::fs;

fn input(src: &str) -> ssa::Program {
    ssa::construct(&mir::lower(&compile_to_ir(src).unwrap()).unwrap()).unwrap()
}

#[test]
fn fold_all_widths_keeps_failing_operations_executable() {
    for (name, high, low) in [
        ("i8", 127, -128),
        ("u8", 255, 0),
        ("i16", 32767, -32768),
        ("u16", 65535, 0),
        ("i32", i32::MAX as i128, i32::MIN as i128),
        ("u32", u32::MAX as i128, 0),
        ("i64", i64::MAX as i128, i64::MIN as i128),
        ("u64", u64::MAX as i128, 0),
    ] {
        let p = input(&format!(
            "a:{name}={high}; b:{name}=1; c:{name}=a-b; print(c+b); print((b*b)==b); print(a>b); print(a>=b); print(b<a);print(b<=a);print(a!=b);print(true==false);print(true!=false);"
        ));
        let out = fold(&p).unwrap();
        assert_eq!(out.count(), 11, "{name}");
        assert_eq!(ssa_executor::run(&out.program), ssa_executor::run(&p));
        assert!(out.record().to_string().contains(&format!("\"{high}\"")));
        for (n, expr) in [(high, "x+1"), (low, "x-1"), (high, "x*x")] {
            let p = input(&format!("x:{name}={n};print(7);print({expr});print(99);"));
            let out = fold(&p).unwrap();
            assert_eq!(out.count(), 0);
            assert_eq!(out.program, p);
            assert_eq!(ssa_executor::run(&out.program).unwrap_err().output(), "7\n");
        }
    }
}

#[test]
fn folding_is_local_deterministic_and_auditable() {
    let p = input(include_str!(
        "../../examples/ir_stages/constant_candidates.ceru"
    ));
    let before = p.clone();
    let first = fold(&p).unwrap();
    assert!(first.count() >= 6);
    first.verify(&p).unwrap();
    assert_eq!(p, before);
    assert_eq!(first.program.original, p.original);
    let second = fold(&first.program).unwrap();
    assert_eq!(first.program, second.program);
    assert_eq!(second.record()["replacements"], 0);
    assert_eq!(second.record()["pass"], PASS);
    for (a, b) in p
        .functions
        .iter()
        .chain([&p.main])
        .zip(first.program.functions.iter().chain([&first.program.main]))
    {
        assert_eq!(a.values, b.values);
        assert_eq!(a.blocks.len(), b.blocks.len());
        assert_eq!(a.retained_unreachable, b.retained_unreachable);
        for (x, y) in a.blocks.iter().zip(&b.blocks) {
            assert_eq!(x.terminator, y.terminator);
            assert_eq!(x.arguments, y.arguments);
            assert_eq!(x.instructions.len(), y.instructions.len());
            for (i, j) in x.instructions.iter().zip(&y.instructions) {
                assert_eq!(i.origin, j.origin);
                assert_eq!(i.original_instruction, j.original_instruction);
            }
        }
    }
    for n in 0..3 {
        let mut bad = first.clone();
        let d = bad
            .facts
            .iter_mut()
            .flat_map(|b| &mut b.definitions)
            .find(|d| matches!(d.reason, Reason::Fold(..)))
            .unwrap();
        match n {
            0 => d.ty = cerune_lang::ir::Type::String,
            1 => d.origin = mir::Origin::Synthetic { reason: "mutated" },
            _ => d.literal = ssa::fold::Constant::Integer(-10),
        }
        assert!(bad.verify(&p).is_err());
    }
    for s in [
        "a:u8=2; if true {print(a+1);}",
        "a:f32=1.5;b:f32=2.5;print(a+b);",
        "print(4/2);print(1%2);print(4&3);",
        "fn f(x:u8)->u8{return x*0;} print(f(1));",
    ] {
        let p = input(s);
        assert_eq!(fold(&p).unwrap().program, p);
    }
}

const SOURCE: &str = "examples/ir_stages/constant_candidates.ceru";

#[test]
fn explicit_pass_preserves_output_and_traps_and_rejects_bad_options() {
    for path in [
        SOURCE,
        "examples/runtime_failures/constant_overflow.ceru",
        "examples/dynamic_arrays/lowering_order.ceru",
    ] {
        for budget in ["0", "1024"] {
            let mut flags = vec![
                "--ssa",
                "--diagnostic-format",
                "runtime-v1",
                "--array-heap-limit",
                budget,
            ];
            let base = cli("run-mir", path, &flags);
            flags.extend(["--pass", PASS]);
            let out = cli("run-mir", path, &flags);
            assert_eq!(out.status, base.status);
            assert_eq!(out.stdout, base.stdout);
            assert_eq!(out.stderr, base.stderr);
            if path == SOURCE {
                assert!(out.status.success());
                assert!(out.stdout.starts_with(b"42\n18446744073709551615\n"));
            }
            if path.contains("overflow") {
                assert_eq!(out.stdout, b"7\n");
                assert!(
                    String::from_utf8(out.stderr)
                        .unwrap()
                        .contains("integer-overflow")
                );
            }
        }
    }
    for options in [
        &["--pass", PASS][..],
        &["--ssa", "--pass"],
        &["--ssa", "--pass", "unknown"],
        &["--ssa", "--pass", PASS, "--pass", PASS],
    ] {
        assert!(!cli("emit-mir", SOURCE, options).status.success());
    }
    for cmd in ["run", "run-vm", "emit-c", "emit-ir"] {
        assert!(
            !cli(cmd, SOURCE, &["--ssa", "--pass", PASS])
                .status
                .success()
        );
    }
}

#[test]
fn bundle_preserves_the_baseline_and_records_both_native_paths() {
    let root = tempfile::tempdir().unwrap();
    let normal = cli("emit-mir", SOURCE, &["--ssa"]);
    let after = cli("emit-mir", SOURCE, &["--ssa", "--pass", PASS]);
    assert!(normal.status.success() && after.status.success());
    assert_ne!(normal.stdout, after.stdout);
    for lir in [true, false] {
        let dir = root.path().join(if lir { "lir" } else { "mir" });
        let mut flags = vec![
            "--target",
            "x86_64-unknown-linux-gnu",
            "--pass",
            PASS,
            "--ssa",
        ];
        if lir {
            flags.push("--lir");
        }
        let mut opts = flags.clone();
        opts.extend(["-o", dir.to_str().unwrap()]);
        let out = cli("observe", SOURCE, &opts);
        assert!(out.status.success(), "{:?}", String::from_utf8(out.stderr));
        let read = |file: &str| fs::read(dir.join(file)).unwrap();
        let data = |file: &str| serde_json::from_slice::<serde_json::Value>(&read(file)).unwrap();
        let m = data("manifest.json");
        assert_eq!(m["schema"], "cerune-observation-v5");
        assert_eq!(m["optimization_passes"], json!([PASS]));
        assert_eq!(
            m["artifact_inputs"]["folded_assembly"],
            if lir { "folded_lir" } else { "folded_mir" }
        );
        assert_eq!(read("program.ssa.txt"), normal.stdout);
        assert_eq!(read("program.folded.ssa.txt"), after.stdout);
        let record = data("program.fold.json");
        assert!(record["replacements"].as_u64().unwrap() > 0);
        for file in m["artifacts"].as_object().unwrap().values() {
            assert!(dir.join(file.as_str().unwrap()).is_file());
        }
        assert_ne!(
            read("program.folded.origins.s"),
            read("program.ssa.origins.s")
        );
        flags.retain(|s| *s != "--lir");
        flags.push("--annotate-origins");
        let asm = cli("emit-asm", SOURCE, &flags);
        assert!(asm.status.success());
        assert_eq!(asm.stdout, read("program.folded.origins.s"));
    }
}
