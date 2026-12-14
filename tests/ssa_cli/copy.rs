use super::cli;
use cerune_lang::{
    compile_to_ir,
    mir::{
        self,
        ssa::{
            self,
            copy::{PASS, eliminate},
        },
    },
    ssa_executor,
};
use std::fs;

fn input(src: &str) -> ssa::Program {
    ssa::construct(&mir::lower(&compile_to_ir(src).unwrap()).unwrap()).unwrap()
}

const SOURCE: &str = "examples/ir_stages/ssa_values.ceru";

#[test]
fn copies_follow_the_defining_value_across_loops_and_parallel_edges() {
    let p = input(include_str!("../../examples/ir_stages/ssa_values.ceru"));
    let before = p.clone();
    let mut result = eliminate(&p).unwrap();
    assert_eq!(p, before);
    assert_eq!(result.program.original, p.original);
    assert!(result.count() > 0);
    assert_eq!(
        ssa_executor::run(&result.program).unwrap(),
        "14\n16\n20\n10\n"
    );
    let lowered = ssa::lower(&result.program).unwrap();
    assert_eq!(
        cerune_lang::mir_executor::run(&lowered.program).unwrap(),
        "14\n16\n20\n10\n"
    );
    result.verify(&p).unwrap();
    for r in &result.rewrites {
        let (a, b) = r.function.map_or((&p.main, &result.program.main), |id| {
            (&p.functions[id.0], &result.program.functions[id.0])
        });
        assert_eq!(a.values.len(), b.values.len() + r.removed.len());
        assert_eq!(r.values.len(), a.values.len());
        for c in &r.removed {
            let inst = a.blocks[c.block.0]
                .instructions
                .iter()
                .find(|i| i.original_instruction == c.instruction)
                .unwrap();
            assert_eq!(inst.origin, c.origin);
            assert_eq!(r.values[c.destination.0], r.values[c.source.0]);
            assert_eq!(
                a.values[c.destination.0].ty,
                b.values[r.values[c.destination.0].0].ty
            );
        }
    }
    result.rewrites[0].removed[0].destination = ssa::ValueId(usize::MAX);
    assert!(result.verify(&p).is_err());
    result.program.main.blocks[0].instructions.remove(0);
    assert!(ssa::validate(&result.program).is_err());
}

#[test]
fn width_and_signedness_and_noninteger_copies() {
    for name in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "bool"] {
        let lit = if name == "bool" { "true" } else { "7" };
        let p = input(&format!(
            "fn id(v:{name})->{name} {{a:{name}=v; b:{name}=a; return b;}}print(id({lit}));"
        ));
        let out = eliminate(&p).unwrap();
        assert!(out.count() >= 2, "{name}");
        assert_eq!(ssa_executor::run(&out.program).unwrap(), format!("{lit}\n"));
    }
    for src in [
        "a:f32=1.0; b:f32=a; print(b);",
        "s:string=\"hi\";t:string=s; print(t);",
        "x:f64=0.25;y:f64=x;print(y);",
    ] {
        let p = input(src);
        let out = eliminate(&p).unwrap();
        assert_eq!(out.count(), 0);
        assert_eq!(p.main, out.program.main);
    }
}

#[test]
fn preserve_failures_resources_and_replayed_clock_even_when_tracing() {
    let root = tempfile::tempdir().unwrap();
    for (n, file) in [
        SOURCE,
        "examples/runtime_failures/constant_overflow.ceru",
        "examples/dynamic_arrays/lowering_order.ceru",
        "examples/ir_stages/owned_values.ceru",
        "examples/time/elapsed.ceru",
        "examples/modules/failure.ceru",
    ]
    .into_iter()
    .enumerate()
    {
        for budget in ["0", "1024"] {
            let run = |eliminate: bool| {
                let log = root.path().join(format!("{n}-{budget}-{eliminate}.json"));
                let mut args = vec![
                    "--ssa",
                    "--trace",
                    log.to_str().unwrap(),
                    "--diagnostic-format",
                    "runtime-v1",
                    "--array-heap-limit",
                    budget,
                    "--clock-samples-ns",
                    "0,43",
                ];
                if eliminate {
                    args.extend(["--pass", PASS]);
                }
                (cli("run-mir", file, &args), fs::read(log).unwrap())
            };
            let (a, trace) = run(false);
            let (b, changed) = run(true);
            assert_eq!(a.status, b.status, "{file}");
            assert_eq!(a.stdout, b.stdout, "{file}");
            assert_eq!(a.stderr, b.stderr, "{file}");
            assert_eq!(trace, changed, "{file}");
            if file.contains("overflow") {
                assert_eq!(b.stdout, b"7\n");
                assert!(!b.status.success());
            }
        }
    }
}

#[test]
fn observe_original_alias_map_and_native_output() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("bundle");
    let result = cli(
        "observe",
        SOURCE,
        &[
            "--target",
            "x86_64-unknown-linux-gnu",
            "--ssa",
            "--pass",
            PASS,
            "--lir",
            "-o",
            dir.to_str().unwrap(),
        ],
    );
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stderr)
    );
    let read = |name: &str| fs::read(dir.join(name)).unwrap();
    let json = |name: &str| serde_json::from_slice::<serde_json::Value>(&read(name)).unwrap();
    let m = json("manifest.json");
    assert_eq!(m["schema"], "cerune-observation-v6");
    assert_eq!(m["optimization_passes"][0], PASS);
    assert_eq!(m["artifact_inputs"]["coalesced_assembly"], "coalesced_lir");
    for f in m["artifacts"].as_object().unwrap().values() {
        assert!(dir.join(f.as_str().unwrap()).is_file());
    }
    assert_eq!(
        read("program.ssa.txt"),
        cli("emit-mir", SOURCE, &["--ssa"]).stdout
    );
    assert_eq!(
        read("program.coalesced.ssa.txt"),
        cli("emit-mir", SOURCE, &["--ssa", "--pass", PASS]).stdout
    );
    assert_ne!(
        read("program.ssa.origins.s"),
        read("program.coalesced.origins.s")
    );
    let record = json("program.copies.json");
    assert!(record["removed"].as_u64().unwrap() > 0);
    assert_eq!(record["pass"], PASS);
    assert_eq!(
        record["functions"][0]["copies"][0]["reason"],
        "immutable-scalar-copy"
    );
}
