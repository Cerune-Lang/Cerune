use cerune_lang::{
    bytecode, compile_to_ir, ir_executor, mir, mir_executor, run_bytecode, ssa_executor,
};

#[test]
fn compare_and_less_match_unsigned_utf8_bytes_without_allocating() {
    let names = [
        "", "\0", "entry", "entry\0a", "entry\0z", "entry2", "entry10", "Entry", "e\u{301}", "é",
        "\u{7f}", "\u{80}", "水", "海", "海岸", "あ", "い", "\u{e000}", "🌙",
    ];
    let source = format!(
        r#"import "std:string::order" as order;
        names: [string; {}] = {names:?};
        for (left: string in borrow names) {{
            for (right: string in borrow names) {{
                result: i64 = order::compare(left, right);
                before: bool = order::less(left, right);
                print(result);
                print(before);
            }}
        }}"#,
        names.len()
    );
    let mut program = compile_to_ir(&source).unwrap();
    program.array_heap_limit = 0;
    program.string_heap_limit = 0;

    let check = |route: &str, output: String| {
        let mut lines = output.lines();
        for left in names {
            for right in names {
                let expected = match left.as_bytes().cmp(right.as_bytes()) {
                    std::cmp::Ordering::Less => ("-1", "true"),
                    std::cmp::Ordering::Equal => ("0", "false"),
                    std::cmp::Ordering::Greater => ("1", "false"),
                };
                assert_eq!(
                    (lines.next(), lines.next()),
                    (Some(expected.0), Some(expected.1)),
                    "{route}: {left:?} compared with {right:?}"
                );
            }
        }
        assert_eq!(lines.next(), None);
    };
    check("IR", ir_executor::run(&program).unwrap());
    check(
        "VM",
        run_bytecode(&bytecode::lower(&program).unwrap()).unwrap(),
    );
    let mir = mir::lower(&program).unwrap();
    check("MIR", mir_executor::run(&mir).unwrap());
    let ssa = mir::ssa::construct(&mir).unwrap();
    check("SSA", ssa_executor::run(&ssa).unwrap());
    for pass in mir::ssa::Pass::ALL {
        let optimized = pass.apply(&ssa).unwrap();
        check(pass.name(), ssa_executor::run(optimized.program()).unwrap());
    }
}
