use super::cli;
use cerune_lang::{
    compile_to_ir,
    mir::{
        self,
        ssa::{
            self, TerminatorKind as T,
            sccp::{PASS, simplify},
        },
    },
    mir_executor, ssa_executor,
};
use std::fs;

fn input(src: &str) -> ssa::Program {
    ssa::construct(&mir::lower(&compile_to_ir(src).unwrap()).unwrap()).unwrap()
}

const JOIN: &str = r#"
fn charge(flag:bool)->i64 {
    mut cents:i64=0;
    if flag { cents=12*3; } else { cents=36; }
    if cents==36 {return cents+1;} else {return 1/0;}
}
print(charge(true));
print(charge(false));
"#;

#[test]
fn equal_values_at_a_join_resolve_only_the_second_branch() {
    let p = input(JOIN);
    let before = p.clone();
    let mut out = simplify(&p).unwrap();
    assert_eq!(before, p);
    assert_eq!(out.program.original, p.original);
    out.verify(&p).unwrap();
    let f = &out.program.functions[0];
    assert!(f.blocks.len() < p.functions[0].blocks.len());
    assert!(f.values.len() < p.functions[0].values.len());
    assert_eq!(
        f.blocks
            .iter()
            .filter(|b| matches!(b.terminator.kind, T::Branch { .. }))
            .count(),
        1
    );
    let entry = &out.record()["functions"][0];
    assert_eq!(entry["decisions"].as_array().unwrap().len(), 1);
    assert_eq!(entry["decisions"][0]["taken"], true);
    assert!(entry["decisions"][0]["origin"]["node"].is_number());
    assert!(
        entry["block_map"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id.is_null())
    );
    assert!(
        entry["value_map"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id.is_null())
    );
    assert_eq!(ssa_executor::run(&out.program).unwrap(), "37\n37\n");
    assert_eq!(
        mir_executor::run(&ssa::lower(&out.program).unwrap().program).unwrap(),
        "37\n37\n"
    );
    let decision = out.program.functions[0]
        .blocks
        .iter_mut()
        .find_map(|b| match &mut b.terminator.kind {
            T::Resolved { taken, .. } => Some(taken),
            _ => None,
        })
        .unwrap();
    *decision = false;
    assert!(ssa::validate(&out.program).is_err());
    assert!(out.verify(&p).is_err());
}

#[test]
fn backedges_widen_constants_and_retain_parallel_swaps() {
    let src = r#"
    mut left:i64=1; mut right:i64=3;
    for(mut i:i64=0;i<4;i=i+1){
        if i==0 {print(0);} else {print(left);}
        tmp:i64=left;left=right;right=tmp;
    }
    print(left);
    "#;
    let p = input(src);
    let q = simplify(&p).unwrap().program;
    assert_eq!(ssa_executor::run(&q).unwrap(), "0\n3\n1\n3\n1\n");
    assert_eq!(ssa_executor::run(&p), ssa_executor::run(&q));
    assert_eq!(
        mir_executor::run(&ssa::lower(&q).unwrap().program).unwrap(),
        ssa_executor::run(&q).unwrap()
    );
}

#[test]
fn only_the_unused_path_through_the_mask_is_removed() {
    let source = r#"
    fn counter(x:u64, mask:u64, on:bool)->u64 {
        common: = x & mask;
        unused: = !((~common ^ (mask | x)) >= common);
        if on { return common; }
        return x;
    }
    print(counter(15, 3, true)); print(counter(15, 3, false));
    "#;
    let p = input(source);
    let before = p.clone();
    let out = simplify(&p).unwrap();
    out.verify(&p).unwrap();
    assert_eq!(before, p);
    assert_eq!(out.program.original, p.original);
    let f = &out.program.functions[0];
    let remaining: Vec<_> = f.blocks.iter().flat_map(|b| &b.instructions).collect();
    let evidence = out.record();
    let record = &evidence["functions"][0];
    let removed = record["removed"].as_array().unwrap();
    let mut count = 0;
    for i in p.functions[0].blocks.iter().flat_map(|b| &b.instructions) {
        let mir::InstructionKind::Assign {
            destination: ssa::Operand::Value(v),
            value,
        } = &i.kind
        else {
            continue;
        };
        let id = i.original_instruction;
        let kept = remaining.iter().any(|a| a.original_instruction == id);
        let row = removed.iter().find(|r| r["instruction"] == id.0);
        assert_eq!(kept, row.is_none());
        assert_eq!(kept, record["value_map"][v.0].is_number());
        if let Some(r) = row {
            assert_eq!(r["value"], v.0);
            assert_eq!(r["reason"], "unused-scalar");
            if let mir::Operation::Binary { .. } | mir::Operation::Unary { .. } = value {
                count += 1;
                let origin = i.origin.source().unwrap();
                assert_eq!(r["origin"]["node"], origin.node_id.0);
                assert_eq!(r["origin"]["start"], origin.span.start());
                assert_eq!(r["origin"]["end"], origin.span.end());
            }
        }
    }
    assert_eq!(count, 5);
    assert_eq!(ssa_executor::run(&out.program).unwrap(), "3\n15\n");
    assert_eq!(
        mir_executor::run(&ssa::lower(&out.program).unwrap().program).unwrap(),
        "3\n15\n"
    );
    super::check_pass_traces(PASS, &[(source, true, "3\n15\n")]);
}

#[test]
fn discarding_a_comparison_preserves_traps_and_effects_of_its_inputs() {
    super::check_pass_traces(
        PASS,
        &[
            (
                "fn check(x:u8)->void { unused: = (x+1u8) == 0u8; } print(1);check(255);print(2);",
                false,
                "1\n",
            ),
            (
                "fn check(n:i64)->void { unused: = (5/n) < 0; } print(2);check(0);print(3);",
                false,
                "2\n",
            ),
            (
                "fn check(n:i64)->void { unused: = (1 << n) > 0; } print(3);check(64);print(4);",
                false,
                "3\n",
            ),
            (
                "fn check(n:i64)->void { unused: = u8(n) != 0u8; } print(4);check(256);print(5);",
                false,
                "4\n",
            ),
            (
                "fn tick()->i64 { print(7);return 2; } unused: = (tick() & 3) == 2;print(8);",
                true,
                "7\n8\n",
            ),
            (
                "fn yes()->bool { print(9);return true; } ignored: = !yes() && yes();print(10);",
                true,
                "9\n10\n",
            ),
        ],
    );
}

#[test]
fn preserve_errors_short_circuit_calls_and_clock_reads_in_order() {
    let cases = [
        (JOIN, true, "37\n37\n"),
        ("print(3);unused:i64=5/0;print(4);", false, "3\n"),
        ("print(7);unused:u8=255+1;print(8);", false, "7\n"),
        (
            "if false && 1/0==0 {print(0);} else {print(1);}",
            true,
            "1\n",
        ),
        (
            "fn tick()->i64{print(5);return 2;}unused:i64=tick();print(8);",
            true,
            "5\n8\n",
        ),
        (
            r#"import "std:time" as t;
            unused:u64=t::monotonic_ns();print(11);print(t::monotonic_ns());"#,
            false,
            "11\n",
        ),
        (
            "u:u64=18446744073709551615; if (u-1u64)>1u64 {print(u);}",
            true,
            "18446744073709551615\n",
        ),
    ];
    super::check_pass_traces(PASS, &cases);
}

#[test]
fn observation_retains_the_original_and_links_the_replacements() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("example.ceru");
    fs::write(&file, JOIN).unwrap();
    let source = file.to_str().unwrap();
    let dir = root.path().join("bundle");
    let out = cli(
        "observe",
        source,
        &[
            "--ssa",
            "--pass",
            PASS,
            "--lir",
            "--target",
            "x86_64-unknown-linux-gnu",
            "-o",
            dir.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{out:?}");
    let read = |name: &str| fs::read(dir.join(name)).unwrap();
    let json = |name: &str| serde_json::from_slice::<serde_json::Value>(&read(name)).unwrap();
    let manifest = json("manifest.json");
    assert_eq!(manifest["schema"], "cerune-observation-v7");
    assert_eq!(
        manifest["artifact_inputs"]["simplified_assembly"],
        "simplified_lir"
    );
    for path in manifest["artifacts"].as_object().unwrap().values() {
        assert!(dir.join(path.as_str().unwrap()).is_file());
    }
    assert_eq!(
        read("program.ssa.txt"),
        cli("emit-mir", source, &["--ssa"]).stdout
    );
    assert_eq!(
        read("program.simplified.ssa.txt"),
        cli("emit-mir", source, &["--ssa", "--pass", PASS]).stdout
    );
    assert_ne!(
        read("program.ssa.origins.s"),
        read("program.simplified.origins.s")
    );
    assert_eq!(json("program.sccp.json")["pass"], PASS);
}
