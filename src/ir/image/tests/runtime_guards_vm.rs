use super::*;
use serde_json::json;

const CAPTURE: &str = include_str!("../../../../examples/runtime_capture.ceru");
const CONDITIONS: &str = include_str!("../../../../examples/runtime_conditions.ceru");

fn image(source: &str) -> Json {
    let (_, bytes) = save(source);
    assert_eq!(
        load_vm(bytes.as_slice()).unwrap().format_version(),
        VM_STOP_CAPTURE
    );
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn a_protected_call_condition_must_name_the_call() {
    let vm = image(
        r#"import "std:runtime" as rt;
        fn ready(d: i64) -> bool { return d == 0; }
        print(rt::attempt::<i64>(if ready(0) { 1 } else { 0 }));"#,
    );
    let steps = &vm["functions"][2]["body"]["instructions"];
    assert_eq!(steps[4][2]["call"]["function"], 0);
    assert_eq!(steps[20][2]["field"]["field"], 1);
    assert_eq!(steps[21][1], steps[4][0][0]);
    // The generated Ok projection is the immediate stack producer.
    // Replacing the original call ID with its ID would misreport the branch.
    reject_edits(
        &vm,
        &[(
            "/functions/2/body/instructions/21/1",
            steps[20][0][0].clone(),
        )],
    );
}

#[test]
fn checked_negation_uses_the_signed_minimum_and_the_original_site() {
    let source = r#"import "std:runtime" as rt;
        x: i8 = -128i8;
        print(rt::attempt::<i8>(-x));
        print(rt::attempt::<i8>(-7i8));"#;
    let vm = image(source);
    let body = "/functions/1/body/instructions";
    let steps = vm.pointer(body).unwrap();
    assert_eq!(steps[3][2]["integer"], json!({"ty":"i8","value":-128}));
    assert_eq!(steps[5][2], json!({"capture_check":16}));
    assert_eq!(steps[18][2], json!({"negate":"i8"}));
    let node = &steps[18][0][0];
    let start = source.find("-x").unwrap();
    let end = start + 2;
    let bytes = serde_json::to_vec(&vm).unwrap();
    let loaded = load_vm(bytes.as_slice()).unwrap();
    assert_eq!(
        crate::run_bytecode(loaded.program()).unwrap(),
        format!(
            "Err{{error: {{code: \"integer-overflow\", node_id: {node}, source_id: 1, byte_start: {start}, byte_end: {end}}}}}\nOk{{value: -7}}\n"
        )
    );
    reject_edits(
        &vm,
        &[
            (&format!("{body}/2/2/load"), json!(0)),
            (&format!("{body}/3/2/integer/value"), json!(-127)),
            (&format!("{body}/4/2/binary/operator"), json!("not_equal")),
            (
                &format!("{body}/9/2/integer/value"),
                steps[17][0][0].clone(),
            ),
            (&format!("{body}/18/2"), json!({"bit_not":"i8"})),
        ],
    );
}

#[test]
fn division_checks_use_the_operands_code_and_location_of_the_same_operation() {
    let vm = image(CAPTURE);
    let body = "/functions/0/body/instructions";
    let steps = vm.pointer(body).unwrap();
    // divide first checks d == 0, then n == MIN && d == -1. Both
    // returns name the division, even when a particular input skips one.
    assert_eq!(steps[11][2], json!({"capture_check":22}));
    assert_eq!(steps[35][2], json!({"capture_check":46}));
    assert_eq!(steps[48][2]["binary"]["operator"], "divide");
    assert_eq!(steps[15][2]["integer"]["value"], steps[48][0][0]);
    assert_eq!(steps[39][2]["integer"]["value"], steps[48][0][0]);
    reject_edits(
        &vm,
        &[
            (&format!("{body}/4/2"), json!({"bool":true})),
            (&format!("{body}/6/2/load"), json!(3)),
            (&format!("{body}/7/2/i64"), json!(1)),
            (&format!("{body}/8/2/binary/operator"), json!("not_equal")),
            (&format!("{body}/11/2/capture_check"), json!(46)),
            (&format!("{body}/11/2/capture_check"), json!(usize::MAX)),
            (&format!("{body}/14/2/string"), json!("division-overflow")),
            (
                &format!("{body}/15/2/integer/value"),
                steps[47][0][0].clone(),
            ),
            (&format!("{body}/16/2/integer/value"), json!(0)),
            (
                &format!("{body}/17/2/integer/value"),
                json!(CAPTURE.find("n / d").unwrap() + 1),
            ),
            (
                &format!("{body}/18/2/integer/value"),
                steps[48][0][2].clone(),
            ),
            (&format!("{body}/29/2/i64"), json!(1)),
            (&format!("{body}/46/2/load"), json!(4)),
            (
                &format!("{body}/48/0/2"),
                json!(CAPTURE.find("n / d").unwrap() + 1),
            ),
        ],
    );
}

#[test]
fn capture_helpers_and_ordinary_calls_cannot_exchange_modes() {
    let vm = image(&format!("{CAPTURE}\nprint(divide(8, 1));"));
    let helper = "/functions/3/body/instructions";
    assert_eq!(vm["functions"][3]["helper"], "stop_capture");
    assert_eq!(vm.pointer(helper).unwrap()[6][2]["bool"], true);
    let entry = vm["entry"]["instructions"].as_array().unwrap();
    let call = entry
        .iter()
        .position(|s| s[2]["call"]["function"] == 0)
        .unwrap();
    assert_eq!(entry[call - 1][2]["bool"], false);
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_FUNCTION_DISPATCH)),
            ("/functions/3/helper", Json::Null),
            ("/functions/3/name", json!("$attempt99")),
            ("/entry/instructions/0/2/call/function", json!(4)),
            (&format!("{helper}/4/2/load"), json!(1)),
            (&format!("{helper}/6/2/bool"), json!(false)),
            (&format!("{helper}/11/2/i64"), json!(0)),
            (&format!("{helper}/13/2/capture_check"), json!(17)),
            (
                &format!("/entry/instructions/{}/2/bool", call - 1),
                json!(true),
            ),
        ],
    );
}

#[test]
fn capture_sites_follow_the_first_use_in_the_attempt() {
    let vm = image(CONDITIONS);
    let path = "/functions/2/body/instructions";
    let mut steps = vm.pointer(path).unwrap().clone();
    assert_eq!(steps[2][2]["call"]["function"], 4);
    steps.as_array_mut().unwrap().swap(0, 1);
    reject_edits(&vm, &[(path, steps)]);
}

#[test]
fn an_internal_check_cannot_become_a_reported_branch_or_hide_one() {
    let vm = image(CONDITIONS);
    let body = "/functions/1/body/instructions";
    let steps = vm.pointer(body).unwrap();
    // The short-circuit prefix is internal. Only the final test is observed.
    assert_eq!(steps[5][2], json!({"capture_check":7}));
    assert_eq!(steps[37][1], steps[36][0][0]);
    reject_edits(
        &vm,
        &[
            (
                &format!("{body}/5"),
                json!([steps[5][0],steps[4][0][0],{"jump_if_false":7}]),
            ),
            (
                &format!("{body}/37"),
                json!([steps[37][0],null,{"capture_check":41}]),
            ),
            (&format!("{body}/37/1"), steps[4][0][0].clone()),
            (&format!("{body}/37/0/2"), steps[4][0][3].clone()),
            (&format!("{body}/5/0/3"), steps[36][0][3].clone()),
            ("/functions/2/body/instructions/0/2/load", json!(1)),
            (&format!("{body}/87/2/bool"), json!(true)),
            (&format!("{body}/96/2/capture_check"), json!(122)),
            (&format!("{body}/119/2/capture_check"), json!(122)),
            (&format!("{body}/128/2/bool"), json!(false)),
        ],
    );
}
