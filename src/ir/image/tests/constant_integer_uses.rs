use super::*;
use serde_json::json;

#[test]
fn integer_uses_match_the_declared_value_in_functions_and_at_the_entry() {
    let (_, vm) = images(
        "const OFFSET:i64=5;
         const fn add(x:i64)->i64{return x+OFFSET;}
         const N:i64=add(2);
         const HIGH:u64=18446744073709551615;
         const ROW:[i64;2]=[add(1),N];
         print(N); print(HIGH); print(ROW[0]); print(N);",
    );
    assert_eq!(vm["vm_format_version"], VM_CONSTANT_FUNCTIONS);
    let body = &vm["functions"][0]["body"];
    let offset = body["constant_uses"][0][0].as_u64().unwrap();
    assert_eq!(body["constant_uses"][0][1], 0);
    let uses = vm["entry"]["constant_uses"].as_array().unwrap();
    let ids: Vec<_> = uses.iter().map(|site| site[1].as_u64().unwrap()).collect();
    assert_eq!(ids, [1, 2, 3, 1]);
    assert_ne!(uses[0][2], uses[3][2]);
    let pc = |n: usize| uses[n][0].as_u64().unwrap();
    let row = pc(2);
    let steps = &vm["entry"]["instructions"];
    assert_eq!(steps[pc(0) as usize][2], json!({"i64":7}));
    assert_eq!(steps[pc(1) as usize][2]["integer"]["value"], u64::MAX);
    assert_eq!(steps[row as usize][2]["array"]["length"], 2);
    reject_edits(
        &vm,
        &[
            (
                &format!("/functions/0/body/instructions/{offset}/2/i64"),
                json!(6),
            ),
            (&format!("/entry/instructions/{}/2/i64", pc(0)), json!(8)),
            (
                &format!("/entry/instructions/{}/2", pc(0)),
                json!({"integer":{"ty":"i64","value":7}}),
            ),
            (
                &format!("/entry/instructions/{}/2/integer/value", pc(1)),
                json!(42),
            ),
            (&format!("/entry/instructions/{}/2/i64", row - 2), json!(7)),
            (&format!("/entry/instructions/{}/2/i64", row - 1), json!(6)),
            (&format!("/entry/instructions/{}/0/2", row - 1), json!(0)),
            (
                &format!("/entry/instructions/{row}/2/array/length"),
                json!(1),
            ),
            ("/entry/constant_uses/0/1", json!(0)),
            ("/entry/constant_uses/3/2", uses[0][2].clone()),
        ],
    );
}

#[test]
fn unused_const_fn_also_preserves_integer_row_types() {
    let (_, vm) = images(
        "const fn id(n:u8)->u8{return n;}
         const ROW:[u8;2]=[2,3]; print(ROW[1]);",
    );
    assert_eq!(vm["vm_format_version"], VM_CONSTANT_FUNCTIONS);
    assert_eq!(vm["entry"]["constant_uses"][0][0], 2);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/0/2/integer/value", json!(3)),
            ("/entry/instructions/1/2/integer/ty", json!("i8")),
            ("/entry/instructions/2/2/array/element", json!("i8")),
        ],
    );
}

#[test]
fn older_vm_images_only_record_the_original_typed_constants() {
    let (_, vm) = images(
        "const N:i64=7; const ROW:[i64;2]=[N,8]; const OK:bool=true;
         print(N); print(ROW[0]); print(OK);",
    );
    assert_eq!(vm["vm_format_version"], VM_DATA_CONSTANTS);
    let uses = vm["entry"]["constant_uses"].as_array().unwrap();
    assert_eq!(uses.len(), 1);
    assert_eq!(uses[0][1], 2);
    reject_edits(
        &vm,
        &[("/entry/constant_uses", json!([[0, 0, uses[0][2]]]))],
    );
}
