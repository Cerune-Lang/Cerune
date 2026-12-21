use super::*;
use serde_json::json;

#[test]
fn compare_restored_values_including_early_returns_and_owned_fields() {
    for (source, expected) in [
        (
            r#"enum Payload { Text { s: string }, Empty }
               x:=Payload::Text{s:"a"};
               print(x == Payload::Empty{});
               print(x == Payload::Text{s:"a"});"#,
            "false\ntrue\n",
        ),
        (
            r#"enum Payload { Text { s: string }, Empty }
               x:=Payload::Text{s:concat("a","b")};
               print(x == Payload::Text{s:"ab"});
               print(x != Payload::Text{s:"a"});
               print(x);"#,
            "true\ntrue\nText{s: \"ab\"}\n",
        ),
        (
            r#"type Pair { bytes: [u8; 2] }
               fn sample(n:u8)->Pair {print(n);return Pair{bytes:[1u8,n]};}
               print(sample(2) == sample(3));
               print(sample(4) != sample(4));"#,
            "2\n3\nfalse\n4\n4\nfalse\n",
        ),
        (
            r#"a:[i64]=array_copy([1,2]);
               print(a == array_copy([1]));
               print(a == array_copy([1,3]));
               print(a == a);
               print(a);"#,
            "false\nfalse\ntrue\n[1, 2]\n",
        ),
        (
            r#"import "std:option" as opt;
               x:=opt::Option::<i64>::Some{value:3};
               print(x != opt::Option::<i64>::None{});
               print(x == opt::Option::<i64>::Some{value:3});"#,
            "true\ntrue\n",
        ),
    ] {
        let (ir, vm) = save(source);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
        assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
    }
}

#[test]
fn equality_helpers_keep_their_role_types_and_format() {
    let (ir, vm) = images("enum Flag{A,B} print(Flag::A{} == Flag::B{});");
    assert_eq!(ir["format_version"], 39);
    assert_eq!(vm["vm_format_version"], 34);
    let body = ir["functions"][0]["body"].as_array().unwrap();
    // Every known tag already returns from its arm. No statement follows
    // the final return for an unknown tag.
    assert_eq!(body.last().unwrap()["op"]["return"]["op"]["bool"], false);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(38)),
            ("/functions/0/signature/name", json!("$equal1")),
            ("/functions/0/signature/helper", Json::Null),
            ("/functions/0/signature/result", json!("i64")),
            (
                "/functions/0/signature/parameters/1/binding/ty",
                json!("i64"),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(33)),
            ("/functions/0/name", json!("$equal1")),
            ("/functions/0/helper", Json::Null),
            ("/functions/0/result", json!("i64")),
            ("/functions/0/body/slots/1/ty", json!("i64")),
        ],
    );
}

#[test]
fn comparison_loop_resumes_at_the_update_only_for_equal_elements() {
    let (_, vm) = images("print([1,2] == [1,2]);");
    let path = "/functions/0/body/instructions";
    reject_edits(
        &vm,
        &[
            // Jumping to the false result leaves the stack well typed but
            // rejects even matching elements. Jumping to 18 skips a load.
            (&format!("{path}/14/op/jump_if_false"), json!(15)),
            (&format!("{path}/14/op/jump_if_false"), json!(18)),
            (&format!("{path}/15/op/bool"), json!(true)),
            (&format!("{path}/16/op/return"), json!(false)),
        ],
    );
}
