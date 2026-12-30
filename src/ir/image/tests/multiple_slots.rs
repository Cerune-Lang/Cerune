use super::*;
use std::fmt::Write;

fn save_after_replay(source: &str, expected: &str) -> Result<Vec<u8>, VmSaveError> {
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", source).unwrap();
    let program = crate::ir::builder::build(&ast).unwrap();
    let bytecode = crate::bytecode::lower(&program).unwrap();
    assert_eq!(crate::run_bytecode(&bytecode).unwrap(), expected);

    let depth = NonZeroU32::new(128).unwrap();
    let bytes = save_ir_with_sources(&program, &sources, depth).unwrap();
    let ir = load_ir(&bytes[..]).unwrap();
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    save_vm_with_sources_detailed(&program, &sources, depth)
}

#[test]
fn sixteen_string_closures_use_slots_in_the_body_that_creates_them() {
    let apply = "fn apply(f: fn() -> string) -> string { return invoke(f); }\n";
    let prefix = "prefix: = concat(\"id\", \"-\");\n";
    let mut inline = format!("{apply}{prefix}");
    let mut split = apply.to_owned();
    let mut calls = prefix.to_owned();
    let mut expected = String::new();
    for i in 0..16 {
        let call = format!(
            r#"apply(fn [prefix: string]() -> string {{ return concat(prefix, "{i}"); }})"#
        );
        writeln!(inline, "print({call});").unwrap();
        writeln!(
            split,
            "fn choice{i}(prefix: string) -> string {{ return {call}; }}"
        )
        .unwrap();
        writeln!(calls, "print(choice{i}(prefix));").unwrap();
        writeln!(expected, "id-{i}").unwrap();
    }
    split.push_str(&calls);

    // Both programs use the same dispatch site. Only the first creates
    // all sixteen closures and their temporary string slots in the entry.
    assert!(matches!(
        save_after_replay(&inline, &expected).unwrap_err(),
        VmSaveError::BodySize {
            function: None,
            slots,
            slot_limit: 256,
            instructions,
            instruction_limit,
        } if slots > 256 && instructions <= instruction_limit
    ));
    let bytes = save_after_replay(&split, &expected).unwrap();
    let vm = load_vm(&bytes[..]).unwrap();
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}
