use super::*;
use serde_json::json;

#[test]
fn saved_array_calls_recompute_elements_and_steps_in_a_program_that_allocates() {
    let (ir, vm) = save(
        r#"
        const fn edit(a:[i64;2]) -> [i64;2] {
            mut b:infer = if a == [3,5] { a } else { [0,0] };
            b[array_len(b)-1] = a[0] + a[1];
            return b;
        }
        const TABLE:[i64;2] = edit([3,5]);
        print(TABLE); print(edit([3,5]));
        print(concat("a","b"));
    "#,
    );
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    let expected = "[3, 8]\n[3, 8]\nab\n";
    assert_eq!(ir_executor::run(source.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);
    assert_eq!(source.program().constant_definitions, machine.constants());
    let steps = machine.constants()[0].evaluation_steps.unwrap();
    for bytes in [ir, vm] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        reject_edits(
            &image,
            &[
                ("/constants/0/array_value/4/1/4/value", json!(7)),
                (
                    "/constants/0/expression/4/call/arguments/0/4/array/values/1/4/i64",
                    json!(4),
                ),
                ("/constants/0/evaluation_steps", json!(steps + 1)),
            ],
        );
    }
}

#[test]
fn nested_array_writes_preserve_the_original_after_loading() {
    let (ir, vm) = save(
        "
        const fn update(a:[[i64;2];2])->[[i64;2];2] {
            mut b:infer=a;
            b[1][0]=a[0][1];
            return b;
        }
        const A:[[i64;2];2]=[[1,2],[3,4]];
        const B:[[i64;2];2]=update(A);
        print(A); print(B); print(B==update(A));",
    );
    let expected = "[[1, 2], [3, 4]]\n[[1, 2], [2, 4]]\ntrue\n";
    assert_eq!(
        ir_executor::run(load_ir(&ir[..]).unwrap().program()).unwrap(),
        expected
    );
    assert_eq!(
        crate::run_bytecode(load_vm(&vm[..]).unwrap().program()).unwrap(),
        expected
    );
}

#[test]
fn a_saved_match_can_supply_a_constant_argument() {
    let source = "const fn inc(n:i64)->i64{return n+1;}
        enum T{A{x:i64},B}
        const PICK:i64=match(T::A{x:2}){T::A{x:n} if n>0=>n,T::A{x:_}=>1,T::B{}=>0,};
        const SIZE:i64=inc(PICK); print(SIZE);";
    let (ir, vm) = save(source);
    assert_eq!(
        ir_executor::run(load_ir(&ir[..]).unwrap().program()).unwrap(),
        "3\n"
    );
    assert_eq!(
        crate::run_bytecode(load_vm(&vm[..]).unwrap().program()).unwrap(),
        "3\n"
    );

    let combined = source
        .replace("n>0=>n", "n>0=>inc(n)")
        .replace("inc(PICK)", "PICK");
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", &combined).unwrap();
    let p = crate::ir::builder::build(&ast).unwrap();
    assert_eq!(ir_executor::run(&p).unwrap(), "3\n");
    let depth = NonZeroU32::new(128).unwrap();
    assert!(save_ir_with_sources(&p, &sources, depth).is_err());
    assert!(save_vm_with_sources(&p, &sources, depth).is_err());
}

#[test]
fn distinct_initializers_share_only_the_checked_functions() {
    let (ir, vm) = save(
        r#"
        const fn inc(n:i64)->i64 { return if n > 0 { n + 1 } else { 0 }; }
        const A:i64 = if true { inc(2) } else { inc(1 / 0) };
        const B:i64 = inc(byte_len(concat("a","b")));
        const C:bool = [A,B] == [inc(2),3];
        print(A); print(B); print(C);
    "#,
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(ir.program().constant_definitions, vm.constants());
    assert_eq!(ir_executor::run(ir.program()).unwrap(), "3\n3\ntrue\n");
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), "3\n3\ntrue\n");
}

#[test]
fn saved_calls_keep_the_result_and_instruction_count() {
    let (ir, vm) = save(
        "const fn inc(n:i64)->i64 { return n + 1; }
         const fn twice(n:i64)->i64 { return inc(inc(n)); }
         const ANSWER:i64 = twice(40);
         print(ANSWER); print(twice(40));",
    );
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(source.format_version(), IR_CONSTANT_FUNCTIONS);
    assert_eq!(machine.format_version(), VM_CONSTANT_FUNCTIONS);
    assert_eq!(source.program().constant_definitions, machine.constants());
    assert_eq!(ir_executor::run(source.program()).unwrap(), "42\n42\n");
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "42\n42\n");

    let steps = machine.constants()[0].evaluation_steps.unwrap();
    assert!((1..=100_000).contains(&steps));
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    assert_eq!(ir["constants"], vm["constants"]);
    for (image, version, previous, mark) in [
        (
            &ir,
            "/format_version",
            IR_CONSTANT_OPERATIONS,
            "/functions/0/signature/is_const",
        ),
        (
            &vm,
            "/vm_format_version",
            VM_CONSTANT_OPERATIONS,
            "/functions/0/is_const",
        ),
    ] {
        assert_eq!(image.pointer(mark), Some(&json!(true)));
        let mut missing = image["constants"][0].clone();
        missing.as_object_mut().unwrap().remove("evaluation_steps");
        reject_edits(
            image,
            &[
                (version, json!(previous)),
                (mark, json!(false)),
                ("/constants/0", missing),
                ("/constants/0/evaluation_steps", json!(steps - 1)),
                ("/constants/0/evaluation_steps", json!(steps + 1)),
                ("/constants/0/evaluation_steps", json!(100_001)),
                ("/constants/0/value/4/value", json!(43)),
                (
                    "/constants/0/expression/4/call/arguments/0/4/i64",
                    json!(41),
                ),
            ],
        );
    }
}

#[test]
fn skipped_initializer_calls_still_require_constant_acyclic_targets() {
    let (ir, vm) = images(
        "const OK:bool = true || valid();
         const fn valid()->bool { return false; }
         const fn cycle()->bool { return OK; }
         fn plain()->bool { return false; }
         print(OK);",
    );
    // 右辺の呼び先を変えても、左辺だけで結果は true に決まります。
    let path = "/constants/0/expression/4/or_else/1/4/call";
    for image in [&ir, &vm] {
        for (id, name) in [(1, "cycle"), (2, "plain")] {
            let mut call = image.pointer(path).unwrap().clone();
            call["id"] = json!(id);
            call["name"] = json!(name);
            reject_edits(image, &[(path, call)]);
        }
    }
}

#[test]
fn saved_function_bodies_check_skipped_calls_and_effects() {
    let (ir, vm) = images(
        "const fn select(n:i64)->i64 { if n == 0 { return 7; } return inc(n); }
         const fn inc(n:i64)->i64 { return n + 1; }
         fn plain(n:i64)->i64 { return n + 1; }
         fn log(n:i64)->i64 { print(n); return n; }
         const N:i64 = select(0); print(N);",
    );
    // select(0) は 7 を返すので、呼び先を変えても計算結果は 7 のままです。
    let path = "/functions/0/body/1/4/return/4/call";
    let steps = vm["functions"][0]["body"]["instructions"]
        .as_array()
        .unwrap();
    let pc = steps
        .iter()
        .position(|step| step[2]["call"]["function"] == 1)
        .unwrap();
    for (id, name) in [(0, "select"), (2, "plain")] {
        let mut call = ir.pointer(path).unwrap().clone();
        call["id"] = json!(id);
        call["name"] = json!(name);
        reject_edits(&ir, &[(path, call)]);
        reject_edits(
            &vm,
            &[(
                &format!("/functions/0/body/instructions/{pc}/2/call/function"),
                json!(id),
            )],
        );
    }

    for (image, path) in [(&ir, "/functions/3/signature"), (&vm, "/functions/3")] {
        let mut declaration = image.pointer(path).unwrap().clone();
        declaration["is_const"] = json!(true);
        reject_edits(image, &[(path, declaration)]);
    }
}

#[test]
fn saved_ir_checks_unused_array_functions_even_after_a_return() {
    let (ir, _) = images(
        "const fn id(xs:[i64;2])->[i64;2] { return xs; }
         fn plain(xs:[i64;2])->[i64;2] { return xs; }
         fn output(xs:[i64;2])->[i64;2] { return xs; print(9); }
         fn calls(xs:[i64;2])->[i64;2] { return xs; return plain(xs); }
         fn cycle(xs:[i64;2])->[i64;2] { return xs; return cycle(xs); }
         print(id([1,2])[0]);",
    );
    // 保存した IR には、先頭の return の後に書いた文も残ります。
    for (id, reason) in [
        (2, "unsupported operation in const fn"),
        (3, "const fn calls an ordinary function"),
        (4, "cyclic or too deep constant function dependency"),
    ] {
        let mut changed = ir.clone();
        let function = &mut changed["functions"][id];
        assert_eq!(function["body"].as_array().unwrap().len(), 2);
        function["signature"]["is_const"] = json!(true);
        let bytes = serde_json::to_vec(&changed).unwrap();
        assert_eq!(load_ir(&bytes[..]).unwrap_err(), reason);
    }
}

#[test]
fn saved_array_arguments_and_locals_must_be_passed_by_value() {
    let (ir, vm) = images(
        "const fn first(xs:[i64;2])->i64 { row := xs; return row[0]; }
         const N:i64 = first([5,9]); print(N);",
    );
    reject_edits(&ir, &[("/functions/0/body/0/4/bind/3", json!(true))]);
    let body = &vm["functions"][0]["body"];
    let mut argument = body["slots"][0].clone();
    argument["borrowed"] = json!(true);
    assert_eq!(body["instructions"][1][2], json!({"store":1}));
    reject_edits(
        &vm,
        &[
            ("/functions/0/body/slots/0", argument),
            ("/functions/0/body/instructions/1/2", json!({"borrow":1})),
        ],
    );
}

#[test]
fn unselected_array_branch_cannot_call_an_ordinary_function_or_its_caller() {
    let (ir, vm) = images(
        "const fn pick(xs:[i64;2])->[i64;2] {
             return if xs[0] == 0 { xs } else { keep(xs) };
         }
         const fn keep(xs:[i64;2])->[i64;2] { return xs; }
         fn plain(xs:[i64;2])->[i64;2] { return xs; }
         const ROW:[i64;2] = pick([0,1]); print(ROW[0]);",
    );
    // pick に先頭が 0 の配列を渡すと、呼び先を変更しても元の配列を返します。
    assert_eq!(ir["functions"][3]["signature"]["helper"], "if_value");
    let path = "/functions/3/body/0/4/if/else_body/0/4/return/4/call";
    let steps = vm["functions"][3]["body"]["instructions"]
        .as_array()
        .unwrap();
    let pc = steps
        .iter()
        .position(|s| s[2]["call"]["function"] == 1)
        .unwrap();
    for (id, name) in [(0, "pick"), (2, "plain")] {
        let mut call = ir.pointer(path).unwrap().clone();
        call["id"] = json!(id);
        call["name"] = json!(name);
        reject_edits(&ir, &[(path, call)]);
        reject_edits(
            &vm,
            &[(
                &format!("/functions/3/body/instructions/{pc}/2/call/function"),
                json!(id),
            )],
        );
    }
}

#[test]
fn nested_array_comparison_checks_the_inner_helper_target() {
    let (ir, vm) = images(
        "const fn same(xs:[[i64;2];2])->bool { return xs == xs; }
         fn plain(a:[i64;2], b:[i64;2])->bool { return true; }
         print(1);",
    );
    // 未使用の same でも、外側の配列から行の比較関数まで呼び先を確認します。
    let path = "/functions/2/body/0/4/for/body/0/4/if/condition/4/not/4/call";
    let mut call = ir.pointer(path).unwrap().clone();
    assert_eq!(call["name"], "$equal3");
    call["id"] = json!(1);
    call["name"] = json!("plain");
    reject_edits(&ir, &[(path, call)]);
    let steps = vm["functions"][2]["body"]["instructions"]
        .as_array()
        .unwrap();
    let pc = steps
        .iter()
        .position(|s| s[2]["call"]["function"] == 3)
        .unwrap();
    reject_edits(
        &vm,
        &[(
            &format!("/functions/2/body/instructions/{pc}/2/call/function"),
            json!(1),
        )],
    );
}

#[test]
fn saved_nested_writes_stop_at_the_array_update_limit() {
    let row = ["0"; 98].join(",");
    let (ir, vm) = images(&format!(
        "const fn fill(n:i64)->i64 {{
             row:[i64;98] = [{row}];
             mut a:infer = [row,row];
             for (mut i:i64 = 0; i < n; i = i + 1) {{ a[0][0] = i; }}
             return a[1][0];
         }}
         const BEFORE:i64 = fill(999);
         const LIMIT:i64 = fill(1000);
         print(LIMIT);"
    ));
    // 1 回の代入で外側の 2 要素と内側の 98 要素を数えます。
    // 反復を 1 回増やした分だけ保存した命令数も増やし、戻り値は 0 のままにします。
    for mut image in [ir, vm] {
        let before = image["constants"][0]["evaluation_steps"].as_u64().unwrap();
        let limit = &mut image["constants"][1];
        let at_limit = limit["evaluation_steps"].as_u64().unwrap();
        let next = at_limit + (at_limit - before);
        assert!(next < crate::ir::builder::STEP_LIMIT as u64);
        limit["evaluation_steps"] = json!(next);
        *limit
            .pointer_mut("/expression/4/call/arguments/0/4/i64")
            .unwrap() = json!(1001);
        let bytes = serde_json::to_vec(&image).unwrap();
        let error = if image.get("vm_format_version").is_some() {
            load_vm(&bytes[..]).unwrap_err()
        } else {
            load_ir(&bytes[..]).unwrap_err()
        };
        assert_eq!(error, "constant array update limit exceeded");
    }
}

fn previous_expression(image: &Json, key: &str) -> Json {
    let mut constant = image["constants"][0].clone();
    let fields = constant.as_object_mut().unwrap();
    let expression = fields.remove("match_expression").unwrap();
    fields.insert(key.into(), expression);
    constant
}

#[test]
fn saved_match_arguments_recompute_the_selection_and_call_steps() {
    let definitions = "const fn inc(n:i64)->i64 { return n+1; } enum T{A{x:i64},B}";
    let choice = "match(T::A{x:2}){T::A{x:n} if n>0=>n,T::A{x:_}=>1,T::B{}=>0,}";

    // Naming the match result keeps the old format. Only inc(PICK) has a step count.
    let (old_ir, old_vm) = images(&format!(
        "{definitions} const PICK:i64={choice}; const SIZE:i64=inc(PICK); print(SIZE);"
    ));
    assert_eq!(old_ir["format_version"], IR_CONSTANT_FUNCTIONS);
    assert_eq!(old_vm["vm_format_version"], VM_CONSTANT_FUNCTIONS);
    assert_eq!(old_ir["constants"], old_vm["constants"]);
    assert!(old_ir["constants"][0].get("evaluation_steps").is_none());
    let call_steps = old_ir["constants"][1]["evaluation_steps"].as_u64().unwrap();

    let (ir, vm) = save(&format!(
        "{definitions} const SIZE:i64=inc({choice}); print(SIZE);"
    ));
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(source.format_version(), IR_MATCH_ARGUMENTS);
    assert_eq!(machine.format_version(), VM_MATCH_ARGUMENTS);
    assert_eq!(source.program().constant_definitions, machine.constants());
    assert_eq!(ir_executor::run(source.program()).unwrap(), "3\n");
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "3\n");
    let steps = machine.constants()[0].evaluation_steps.unwrap();
    assert!(steps as u64 > call_steps);

    let argument = "/constants/0/match_expression/4/call/arguments/0/4/call";
    for (bytes, version, previous, payload) in [
        (
            ir,
            "/format_version",
            IR_CONSTANT_FUNCTIONS,
            "/functions/5/body/0/4/bind/5/4/construct/fields/1/value/4/i64",
        ),
        (
            vm,
            "/vm_format_version",
            VM_CONSTANT_FUNCTIONS,
            "/functions/5/body/instructions/1/2/i64",
        ),
    ] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(image.pointer(argument).unwrap()["name"], "$match_bind5");
        reject_edits(
            &image,
            &[
                (version, json!(previous)),
                ("/constants/0", previous_expression(&image, "expression")),
                ("/constants/0/value/4/value", json!(4)),
                ("/constants/0/evaluation_steps", Json::Null),
                ("/constants/0/evaluation_steps", json!(call_steps)),
                ("/constants/0/evaluation_steps", json!(steps + 1)),
                (&format!("{argument}/id"), json!(1)),
                (payload, json!(3)),
            ],
        );
    }
}

#[test]
fn skipped_match_argument_checks_the_guard_without_dividing_by_zero() {
    let (ir, vm) = images(
        "const fn divide(n:i64)->i64 { return 10 / n; }
         enum T{A{x:i64},B}
         const SAFE:i64=if true { 9 } else {
             divide(match(T::B{}){T::A{x:n} if n>0=>n,T::A{x:_}=>1,T::B{}=>0,})
         };
         print(SAFE);",
    );
    assert_eq!(ir["constants"], vm["constants"]);
    assert_eq!(ir["constants"][0]["value"][4]["value"], 9);
    // Field 0 is the tag. Even a skipped guard must read x from field 1.
    for (image, field) in [
        (&ir, "/functions/1/body/0/4/bind/5/4/field/field"),
        (&vm, "/functions/1/body/instructions/1/2/field/field"),
    ] {
        reject_edits(
            image,
            &[
                (field, json!(0)),
                (
                    "/constants/0",
                    previous_expression(image, "checked_expression"),
                ),
            ],
        );
    }
}
