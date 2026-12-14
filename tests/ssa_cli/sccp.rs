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
fn preserve_errors_short_circuit_calls_and_clock_reads_in_order() {
    let root = tempfile::tempdir().unwrap();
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
    for (i, (source, success, output)) in cases.into_iter().enumerate() {
        let src = root.path().join(format!("{i}.ceru"));
        fs::write(&src, source).unwrap();
        let run = |n, flags: &[&str]| {
            let log = root.path().join(format!("{i}-{n}"));
            let mut args = vec![
                "--ssa",
                "--trace",
                log.to_str().unwrap(),
                "--diagnostic-format",
                "runtime-v1",
                "--clock-samples-ns",
                "0",
            ];
            args.extend_from_slice(flags);
            let out = cli("run-mir", src.to_str().unwrap(), &args);
            assert_eq!(out.status.success(), success, "{source} {out:?}");
            assert_eq!(out.stdout, output.as_bytes(), "{source} {out:?}");
            (out.stderr, fs::read(log).unwrap())
        };
        assert_eq!(run(0, &[]), run(1, &["--pass", PASS]), "{source}");
    }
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
