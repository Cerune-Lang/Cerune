use super::*;
use serde_json::json;

#[test]
fn text_in_an_initializer_and_an_ordinary_function_keeps_the_numeric_call_format() {
    let (ir, vm) = save(
        r#"
        const fn next(n:i64)->i64 { return n+1; }
        fn label(s:string)->string { return concat(s,"!"); }
        const SIZE:i64 = next(byte_len(concat("桜","\0")));
        print(SIZE); print(label("x"));
    "#,
    );
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(source.format_version(), IR_CONSTANT_FUNCTIONS);
    assert_eq!(machine.format_version(), VM_CONSTANT_FUNCTIONS);
    assert_eq!(ir_executor::run(source.program()).unwrap(), "5\nx!\n");
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "5\nx!\n");
}

#[test]
fn overwriting_one_string_preserves_the_copy_and_replays_the_saved_call() {
    let (ir, vm) = save(
        r#"
        const fn pair(name:string)->[string;2] {
            mut words:[string;2]=["",""];
            words[0]=concat(name,"\0");
            words[1]=words[0];
            words[0]=concat(words[0],"!");
            return words;
        }
        const WORDS:[string;2]=pair("桜");
        print(WORDS[0]); print(WORDS[1]); print(WORDS==pair("桜"));
    "#,
    );
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(
        (source.format_version(), machine.format_version()),
        (IR_TEXT_FUNCTIONS, VM_TEXT_FUNCTIONS)
    );
    assert_eq!(source.program().constant_definitions, machine.constants());
    let expected = "桜\0!\n桜\0\ntrue\n";
    assert_eq!(ir_executor::run(source.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);

    let steps = machine.constants()[0].evaluation_steps.unwrap();
    for (bytes, header, previous) in [
        (ir, "/format_version", IR_MATCH_ARGUMENTS),
        (vm, "/vm_format_version", VM_MATCH_ARGUMENTS),
    ] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        reject_edits(
            &image,
            &[
                (header, json!(previous)),
                ("/constants/0/evaluation_steps", json!(steps + 1)),
                (
                    "/constants/0/expression/4/call/arguments/0/4/string",
                    json!("山"),
                ),
                (
                    "/constants/0/frozen/4/array/values/1/4/string",
                    json!("桜\n"),
                ),
            ],
        );
    }
}

#[test]
fn a_string_used_only_inside_a_numeric_function_keeps_the_index_failure_site() {
    let (ir, vm) = save(
        r#"const fn lookup(i:i64)->u8 { return if i >= 0 { "桜"[i] } else { 0u8 }; }
           const LAST:u8=lookup(2); print(LAST); print(lookup(3));"#,
    );
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(
        (source.format_version(), machine.format_version()),
        (IR_TEXT_FUNCTIONS, VM_TEXT_FUNCTIONS)
    );
    let error = ir_executor::run(source.program()).unwrap_err();
    let other = crate::run_bytecode(machine.program()).unwrap_err();
    let failure = error.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "integer-conversion-out-of-range");
    assert_eq!(source.sources().slice(failure.span), Some(r#""桜"[i]"#));
    assert_eq!(other.runtime_failure(), Some(failure));
    assert_eq!(error.output(), "156\n");
    assert_eq!(other.vm_error().output(), error.output());

    // 保存した初期式の添字を 3 に変えると、読み込み時の再計算で同じ失敗が起きます。
    for bytes in [ir, vm] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        reject_edits(
            &image,
            &[("/constants/0/expression/4/call/arguments/0/4/i64", json!(3))],
        );
    }
}
