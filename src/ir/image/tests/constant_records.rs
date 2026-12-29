use super::*;
use serde_json::json;

fn replay(code: &str, expected: &str, versions: (u16, u16)) -> (Json, Json) {
    let (ir, vm) = save(code);
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(
        (source.format_version(), machine.format_version()),
        versions
    );
    assert_eq!(source.program().constant_definitions, machine.constants());
    assert_eq!(ir_executor::run(source.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    assert_eq!(ir["constants"], vm["constants"]);
    (ir, vm)
}

#[test]
fn ir_checks_types_in_a_marked_body_even_after_return() {
    let mut program = crate::compile_to_ir(
        "enum State { Ready, Waiting }
         fn extra() -> bool {
            return true;
            return State::Ready {} == State::Waiting {};
         }
         print(extra());",
    )
    .unwrap();
    // No argument or local slot names State. Only the discarded expression
    // mentions it, so inspecting the lowered bytecode alone would miss it.
    program.function_definitions[0].is_const = true;
    assert_eq!(
        super::super::constants::calls::check_ir(&program, &std::collections::HashSet::new())
            .unwrap_err(),
        "unsupported operation in const fn"
    );
}

#[test]
fn replay_checks_record_arguments_and_each_returned_field() {
    let (ir, vm) = replay(
        r#"type Score { name: string, rounds: [i64; 2] }
           const fn advance(s: Score) -> Score {
               return Score {
                   rounds: [s.rounds[1], s.rounds[0] + s.rounds[1]],
                   name: concat(s.name, "!")
               };
           }
           const NEXT: Score = advance(Score { name: "桜", rounds: [2, 3] });
           print(NEXT.name); print(NEXT.rounds); print(advance(NEXT).name);"#,
        "桜!\n[3, 5]\n桜!!\n",
        (IR_RECORD_FUNCTIONS, VM_RECORD_FUNCTIONS),
    );

    let argument = "/constants/0/expression/4/call/arguments/0/4/construct/fields";
    let result = "/constants/0/frozen/4/construct/fields";
    let steps = ir["constants"][0]["evaluation_steps"].as_u64().unwrap();
    for (image, header, previous) in [
        (&ir, "/format_version", IR_TEXT_FUNCTIONS),
        (&vm, "/vm_format_version", VM_TEXT_FUNCTIONS),
    ] {
        // 戻り値の各フィールドは型の宣言順に並びます。
        reject_edits(
            image,
            &[
                (header, json!(previous)),
                ("/constants/0/evaluation_steps", json!(steps + 1)),
                (&format!("{argument}/0/value/4/string"), json!("梅")),
                (&format!("{result}/0/value/4/string"), json!("桜")),
                (
                    &format!("{result}/1/value/4/array/values/1/4/i64"),
                    json!(4),
                ),
            ],
        );
    }
}

#[test]
fn numeric_calls_replay_a_record_created_only_in_the_callee() {
    let (ir, vm) = replay(
        "type Point { x: i64, y: i64 }
         const fn height(n: i64) -> i64 { return point_y(n); }
         const fn point_y(n: i64) -> i64 {
             p: Point = Point { x: n, y: n + 2 };
             return p.y;
         }
         const SIZE: i64 = height(40);
         print(SIZE); print(height(5));",
        "42\n7\n",
        (IR_RECORD_FUNCTIONS, VM_RECORD_FUNCTIONS),
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                (
                    "/constants/0/expression/4/call/arguments/0/4/i64",
                    json!(39),
                ),
                ("/constants/0/value/4/value", json!(40)),
            ],
        );
    }
}

#[test]
fn a_match_can_supply_the_argument_for_a_record_result() {
    let (ir, vm) = replay(
        "enum Choice { Hit { n: i64 }, Empty }
         type Range { lo: i64, hi: i64 }
         const fn window(n: i64) -> Range { return Range { lo: n, hi: n + 2 }; }
         const fn next(n: i64) -> i64 { return n + 1; }
         const LIMITS: Range = window(match(Choice::Hit { n: 5 }) {
             Choice::Hit { n: x } => x, Choice::Empty {} => 0,
         });
         const COUNT: i64 = next(LIMITS.hi);
         print(LIMITS.lo); print(COUNT);",
        "5\n8\n",
        (IR_RECORD_FUNCTIONS, VM_RECORD_FUNCTIONS),
    );
    for image in [&ir, &vm] {
        assert!(image["constants"][0]["match_expression"].is_array());
        reject_edits(image, &[("/constants/1/value/4/value", json!(6))]);
    }
}

#[test]
fn records_outside_the_constant_function_keep_the_text_format() {
    replay(
        r#"type Label { text: string }
           const fn size(s: string) -> i64 { return byte_len(s); }
           fn show(label: Label) -> string { return label.text; }
           const TITLE: Label = Label { text: "桜" };
           const BYTES: i64 = size(TITLE.text);
           print(show(TITLE)); print(BYTES);"#,
        "桜\n3\n",
        (IR_TEXT_FUNCTIONS, VM_TEXT_FUNCTIONS),
    );
}
