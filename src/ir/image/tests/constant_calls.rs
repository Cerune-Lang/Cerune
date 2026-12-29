use super::*;
use serde_json::json;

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
