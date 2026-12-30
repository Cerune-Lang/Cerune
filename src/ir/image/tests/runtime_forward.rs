use super::*;
use serde_json::json;

const FORWARD: &str = r#"import "std:runtime" as rt;

fn divide(d: i64) -> i64 { return 12 / d; }

fn show(d: i64) -> void {
    match rt::attempt::<bool>(divide(d) > 0) {
        rt::result::Result::<bool, rt::Stop>::Ok { value: positive } => { print(positive); },
        rt::result::Result::<bool, rt::Stop>::Err { error: e } => {
            print(e.code);
            print(e.byte_start);
            print(e.byte_end);
        },
    }
}

show(3);
show(0);
show(-3);"#;

#[test]
fn a_boolean_attempt_forwards_the_stop_from_an_integer_call() {
    let (ir, vm) = save(FORWARD);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let start = FORWARD.find("12 / d").unwrap();
    let end = start + "12 / d".len();
    let expected = format!("true\ndivision-by-zero\n{start}\n{end}\nfalse\n");
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}

#[test]
fn both_readers_check_the_inner_result_and_the_forwarded_error() {
    let (ir, vm) = save(FORWARD);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    for image in [&ir, &vm] {
        let inner = &image["records"][2];
        assert_eq!(inner["name"], "$protected_result_i64");
        assert_eq!(inner["fields"][1]["ty"], "i64");
        reject_edits(
            image,
            &[
                ("/records/2/name", json!("$protected_result_u64")),
                ("/records/2/fields/1/ty", json!("bool")),
                ("/records/2/fields/2/name", json!("$Err$other")),
            ],
        );
    }

    // The outer Err stores tag 1, an inactive false, and the inner Stop.
    let fields = "/functions/3/body/2/4/if/then_body/0/4/return/4/construct/fields";
    let forwarded = ir.pointer(fields).unwrap();
    assert_eq!(forwarded[0]["value"][4]["i64"], 1);
    assert_eq!(forwarded[1]["value"][4]["bool"], false);
    assert_eq!(forwarded[2]["value"][4]["field"]["field"], 2);
    reject_edits(
        &ir,
        &[
            (&format!("{fields}/0/value/4/i64"), json!(0)),
            (&format!("{fields}/1/value/4/bool"), json!(true)),
            (&format!("{fields}/2/value/4/field/field"), json!(1)),
        ],
    );

    let body = "/functions/3/body/instructions";
    let steps = vm.pointer(body).unwrap().as_array().unwrap();
    let read = steps
        .iter()
        .position(|s| s[2]["field"]["record"] == 2 && s[2]["field"]["field"] == 2)
        .unwrap();
    assert_eq!(steps[read - 3][2]["i64"], 1);
    assert_eq!(steps[read - 2][2]["bool"], false);
    reject_edits(
        &vm,
        &[
            (&format!("{body}/{}/2/i64", read - 3), json!(0)),
            (&format!("{body}/{}/2/bool", read - 2), json!(true)),
            (&format!("{body}/{read}/2/field/field"), json!(1)),
        ],
    );
}
