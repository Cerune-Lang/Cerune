use super::{check_pass_traces, cli};
use cerune_lang::{
    compile_to_ir,
    mir::{
        self,
        ssa::{
            self,
            licm::{PASS, hoist},
        },
    },
    mir_executor, ssa_executor,
};
use std::fs;

const PIXELS: &str = r#"
fn masked(width:i64,channel:u32,mask:u32)->u32 {
    mut acc:u32=0;
    for(mut x:i64=0;x<width;x=x+1) {
        acc=acc ^ (((channel & mask) | 128u32) ^ 16u32);
    }
    return acc;
}
print(masked(0,305419896u32,255u32));
print(masked(9,305419896u32,255u32));
"#;

#[test]
fn heap_use_elsewhere_leaves_the_numeric_function_and_its_origins_intact() {
    let plain = compile_to_ir(PIXELS).unwrap();
    let mixed = compile_to_ir(&format!(r#"{PIXELS}print(concat("a","b"));"#)).unwrap();
    assert_eq!(mixed.function_definitions[0], plain.function_definitions[0]);
    let ssa = ssa::construct(&mir::lower(&mixed).unwrap()).unwrap();
    let out = hoist(&ssa).unwrap();
    out.verify(&ssa).unwrap();
    let evidence = out.record();
    let moves = evidence["functions"][0]["moves"].as_array().unwrap();
    assert!(moves.iter().any(|m| {
        let origin = &m["origin"];
        let start = origin["start"].as_u64().unwrap() as usize;
        let end = origin["end"].as_u64().unwrap() as usize;
        PIXELS[start..end].contains("channel & mask")
    }));
    assert_eq!(ssa_executor::run(&out.program).unwrap(), "0\n232\nab\n");
}

#[test]
fn scalar_calls_keep_short_circuit_order_and_release_owned_intermediates() {
    check_pass_traces(
        PASS,
        &[
            (
                r#"import "std:env" as env;
        fn check(i:i64)->bool { return i == 0 || (12 / i) > 1; }
        print(check(0)); print(check(4)); print(check(12));"#,
                true,
                "true\ntrue\nfalse\n",
            ),
            (
                r#"import "std:env" as env;
        fn check(i:i64)->bool { return i != 0 || (12 / i) > 1; }
        print(check(4)); print(check(0));"#,
                false,
                "true\n",
            ),
        ],
    );
    let mut ir = compile_to_ir(
        r#"
        fn discard(text:string)->void {}
        fn matches()->bool {return concat("a","b") == "ab";}
        discard(concat("c","d"));
        print(matches());print(matches());
    "#,
    )
    .unwrap();
    ir.string_heap_limit = 2;
    let ssa = ssa::construct(&mir::lower(&ir).unwrap()).unwrap();
    assert_eq!(ssa_executor::run(&ssa).unwrap(), "true\ntrue\n");
}

#[test]
fn hoisted_operands_precede_their_users_and_replay_rejects_edits() {
    let p = ssa::construct(&mir::lower(&compile_to_ir(PIXELS).unwrap()).unwrap()).unwrap();
    let before = ssa::text::emit(&p).unwrap();
    let mut out = hoist(&p).unwrap();
    out.verify(&p).unwrap();
    assert_eq!(ssa::text::emit(&p).unwrap(), before);
    let evidence = out.record();
    let moves = evidence["functions"][0]["moves"].as_array().unwrap();
    let f = &mut out.program.functions[0];
    let b = &f.blocks[f.entry.0];
    assert!(moves.len() >= 7);
    for m in moves {
        assert_ne!(m["from"], m["to"]);
        assert_eq!(m["to"], f.entry.0);
        let i = b
            .instructions
            .iter()
            .find(|i| i.original_instruction.0 == m["instruction"].as_u64().unwrap() as usize)
            .unwrap();
        assert_eq!(m["origin"]["node"], i.origin.source().unwrap().node_id.0);
    }
    assert!(b.instructions.iter().any(|i| matches!(
        i.kind,
        mir::InstructionKind::Assign {
            value: mir::Operation::Binary {
                op: cerune_lang::ir::BinaryOp::BitAnd,
                ..
            },
            ..
        }
    )));
    let expected = "0\n232\n";
    assert_eq!(ssa_executor::run(&p).unwrap(), expected);
    assert_eq!(ssa_executor::run(&out.program).unwrap(), expected);
    assert_eq!(
        mir_executor::run(&ssa::lower(&out.program).unwrap().program).unwrap(),
        expected
    );
    assert!(hoist(&out.program).is_err());
    let f = &mut out.program.functions[0];
    f.blocks[f.entry.0].instructions.swap(0, 2);
    assert!(ssa::validate(&out.program).is_err());
    assert!(out.verify(&p).is_err());
}

#[test]
fn zero_trip_checked_operations_slots_nested_loops_and_clock_order() {
    check_pass_traces(
        PASS,
        &[
            (PIXELS, true, "0\n232\n"),
            (
                "for(mut i:i64=0;i<0;i=i+1){print(7/0); print(1<<64);print(255u8+1u8);}print(3);",
                true,
                "3\n",
            ),
            (
                "for(mut i:i64=0;i<4;i=i+1){print(i);if i==1{print(7/0);}}",
                false,
                "0\n1\n",
            ),
            (
                "for(mut i:i64=0;i<2;i=i+1){print(i);print(1<<64);}",
                false,
                "0\n",
            ),
            (
                "for(mut i:i64=0;i<2;i=i+1){print(i);print(255u8+1u8);}",
                false,
                "0\n",
            ),
            (
                "mut a:[i64;1]=[1];for(mut i:i64=0;i<3;i=i+1){print(a[0]&3);a[0]=a[0]+1;}",
                true,
                "1\n2\n3\n",
            ),
            (
                "for(mut i:i64=0;i<2;i=i+1){for(mut j:i64=0;j<2;j=j+1){print(((i&7)|4)^j);}}",
                true,
                "4\n5\n5\n4\n",
            ),
            (
                "fn tick()->i64{print(5);return 2;}for(mut i:i64=0;i<3;i=i+1){if i==1{continue;}print(tick()&1);}",
                true,
                "5\n0\n5\n0\n",
            ),
            (
                r#"import "std:time" as t;for(mut i:i64=0;i<3;i=i+1){print(i);print(t::monotonic_ns());}"#,
                false,
                "0\n0\n1\n",
            ),
        ],
    );
}

#[test]
fn observation_retains_the_original_and_links_the_replacements() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("example.ceru");
    fs::write(&file, PIXELS).unwrap();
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
    assert_eq!(manifest["schema"], "cerune-observation-v8");
    assert_eq!(
        manifest["artifact_inputs"]["hoisted_assembly"],
        "hoisted_lir"
    );
    for path in manifest["artifacts"].as_object().unwrap().values() {
        assert!(dir.join(path.as_str().unwrap()).is_file());
    }
    assert_eq!(
        read("program.ssa.txt"),
        cli("emit-mir", source, &["--ssa"]).stdout
    );
    assert_eq!(
        read("program.hoisted.ssa.txt"),
        cli("emit-mir", source, &["--ssa", "--pass", PASS]).stdout
    );
    assert_ne!(
        read("program.ssa.origins.s"),
        read("program.hoisted.origins.s")
    );
    assert_eq!(json("program.licm.json")["pass"], PASS);
}
