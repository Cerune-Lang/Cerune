use super::*;
use serde_json::json;

#[test]
fn generic_images_keep_specializations_and_run_without_expanding_them_again() {
    for (code, expected) in [
        (
            include_str!("../../../../examples/generic_pairs.ceru"),
            "海\n空\n3\n5\n9\n",
        ),
        (
            include_str!("../../../../examples/generic_inference.ceru"),
            "空\n3\n3\n255\n",
        ),
        (
            include_str!("../../../../examples/generic_constraints.ceru"),
            "100\n1\n1.5\n0.25\n",
        ),
        (
            "enum Maybe<T> { None, Some { value: T } }
             a: Maybe<i64> = Maybe::<i64>::Some { value: 8 };
             match a {
                 Maybe::<i64>::Some { value: n } => { print(n); },
                 Maybe::<i64>::None {} => { print(0); },
             }",
            "8\n",
        ),
        (
            include_str!("../../../../examples/generic_evaluation_order.ceru"),
            "評価順\n配列\n添字\n2\n末尾\nfalse\ntrue\n",
        ),
    ] {
        let (ir, vm) = images(code);
        assert_eq!(ir["format_version"], 25);
        assert_eq!(vm["vm_format_version"], 20);
        assert_eq!(ir["generic_origins"], vm["generic_origins"]);
        let ir = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
        let vm = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
        let program = ir.program();
        for d in &program.type_definitions {
            assert_eq!(vm.generic_origin(&d.name), d.generic_origin.as_ref());
        }
        for f in &program.function_definitions {
            assert_eq!(vm.generic_origin(&f.name), f.generic_origin.as_ref());
        }
        assert_eq!(crate::ir_executor::run(program).unwrap(), expected);
        assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
    }
}

#[test]
fn generic_images_keep_owned_arguments_and_check_generated_names() {
    let code = r#"fn identity<T>(x:T)->T{return x;}
        print(identity::<string>(concat("青","空")));
        a:[i64]=array_copy([1,2]);
        print(array_len(identity::<[i64]>(a)));"#;
    let (mut ir, mut vm) = images(code);
    for image in [&mut ir, &mut vm] {
        reject_edits(image, &[("/generic_origins", json!([]))]);
        image["string_heap_limit"] = json!(64);
    }
    let ir = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
    let vm = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
    assert_eq!(crate::ir_executor::run(ir.program()).unwrap(), "青空\n2\n");
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), "青空\n2\n");
}

#[test]
fn generic_images_validate_lengths_and_nested_type_names() {
    let (ir, vm) = images(
        "fn first<T, const N:i64>(xs:[T;N])->T { return xs[0]; } print(first::<i64,2>([8,9]));",
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/generic_origins/0/parameters/0/argument", json!("missing")),
                (
                    "/generic_origins/0/parameters/0/argument",
                    json!("[[i64; 2]; 0]"),
                ),
                ("/generic_origins/0/parameters/0/argument", json!("[i64; 2")),
                ("/generic_origins/0/parameters/1/name", json!("T")),
                ("/generic_origins/0/parameters/1/length", json!(false)),
                ("/generic_origins/0/parameters/1/argument", json!("0")),
                ("/generic_origins/0/parameters/1/argument", json!("+2")),
                (
                    "/generic_origins/0/parameters/1/argument",
                    json!("9223372036854775808"),
                ),
            ],
        );
    }
}

#[test]
fn generic_images_require_whole_utf8_characters_and_a_matching_format() {
    let code = "fn echo<T>(x:T)->T {return x;} print(echo::<string>(\"空\"));";
    let (ir, vm) = images(code);
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[(
                "/generic_origins/0/calls/0/span/end",
                json!(code.find('空').unwrap() + 1),
            )],
        );
    }
    let (ir, vm) = images("print(1);");
    for (image, version, new) in [
        (&ir, "/format_version", 25),
        (&vm, "/vm_format_version", 20),
    ] {
        assert!(image.get("generic_origins").is_none());
        reject_edits(image, &[(version, json!(new))]);
    }
}

#[test]
fn generic_images_reject_bad_origins_and_version_changes() {
    let (ir, vm) = images("fn push<T:Integer>(x:T)->T{return x;} print(push::<i64>(5));");
    for (image, version, old) in [
        (&ir, "/format_version", 24),
        (&vm, "/vm_format_version", 19),
    ] {
        let origin = &image["generic_origins"][0];
        let mut stripped = image.clone();
        stripped.as_object_mut().unwrap().remove("generic_origins");
        reject_edits(&stripped, &[(version, json!(old))]);
        reject_edits(
            image,
            &[
                (version, json!(old)),
                ("/generic_origins", json!([])),
                ("/generic_origins", json!([origin, origin])),
                ("/generic_origins/0/name", json!("absent")),
                ("/generic_origins/0/template", json!("other")),
                ("/generic_origins/0/definition/end", json!(1)),
                ("/generic_origins/0/parameters", json!([])),
                ("/generic_origins/0/parameters/0/span/start", json!(999)),
                ("/generic_origins/0/parameters/0/argument", json!("bool")),
                (
                    "/generic_origins/0/parameters/0/constraint/1/file",
                    json!(9),
                ),
                ("/generic_origins/0/calls", json!([])),
                ("/generic_origins/0/calls/0/span/file", json!(9)),
                ("/generic_origins/0/calls/0/argument_spans", json!([])),
                (
                    "/generic_origins/0/calls/0/argument_spans/0/end",
                    json!(999),
                ),
            ],
        );
    }
}
