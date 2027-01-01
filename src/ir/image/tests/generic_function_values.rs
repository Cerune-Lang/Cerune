use super::*;
use serde_json::json;

const GENERIC: (u16, u16) = (IR_GENERIC_FUNCTION_VALUES, VM_GENERIC_FUNCTION_VALUES);
const DIRECT: (u16, u16) = (IR_DIRECT_DISPATCH, VM_DIRECT_DISPATCH);

fn replay(
    source: &str,
    expected: &str,
    versions: (u16, u16),
) -> (Loaded<Program>, Loaded<crate::bytecode::BytecodeProgram>) {
    let (ir, vm) = save(source);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!((ir.format_version(), vm.format_version()), versions);
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
    for f in &ir.program().function_definitions {
        assert_eq!(vm.generic_origin(&f.name), f.generic_origin.as_ref());
    }
    (ir, vm)
}

#[test]
fn one_specialization_keeps_direct_calls_and_function_references_in_order() {
    let (ir, vm) = replay(
        r#"fn id<T>(x:T)->T { return x; }
        print(id::<u8>(1));
        f: = fn /* take */ id::<u8>;
        print(invoke(f,2));
        print(id(3u8));"#,
        "1\n2\n3\n",
        DIRECT,
    );
    let mut instances = ir
        .program()
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref());
    let origin = instances.next().unwrap();
    assert!(instances.next().is_none());
    assert_eq!(origin.arguments, ["u8"]);
    assert_eq!(
        origin
            .calls
            .iter()
            .map(|c| (c.inferred, c.function_value))
            .collect::<Vec<_>>(),
        [(false, false), (false, true), (true, false)]
    );
    let value = &origin.calls[1];
    assert_eq!(
        ir.sources().slice(value.span),
        Some("fn /* take */ id::<u8>")
    );
    assert_eq!(vm.sources().slice(value.argument_spans[0]), Some("u8"));
}

#[test]
fn a_borrowed_record_can_supply_different_specializations_at_the_same_source_site() {
    let (ir, _) = replay(
        r#"type Rules<T> { take: fn(T)->T }
        fn id<T>(x:T)->T { return x; }
        fn apply<T>(borrow rules:Rules<T>, x:T)->T { return invoke(rules.take,x); }
        fn keep<T>(x:T)->T {
            rules: = Rules::<T>{take:fn id::<T>};
            return apply(borrow rules,x);
        }
        print(keep(42u8));
        print(keep::<string>(concat("a","b")));"#,
        "42\nab\n",
        DIRECT,
    );
    let uses: Vec<_> = ir
        .program()
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .filter(|o| o.template == "id")
        .collect();
    assert_eq!(uses.len(), 2);
    assert_ne!(uses[0].arguments, uses[1].arguments);
    assert_eq!(uses[0].calls[0].span, uses[1].calls[0].span);
    assert_eq!(
        ir.sources().slice(uses[0].calls[0].span),
        Some("fn id::<T>")
    );
}

#[test]
fn imports_aliases_closures_and_named_functions_share_one_signature() {
    let (ir, _) = replay(
        r#"import "std:math" as math;
        type Count = u64;
        fn first(x:u64,y:u64)->u64 {return x;}
        fn choose(f:fn(u64,u64)->u64)->u64 { return invoke(f,4,2); }
        delta:u64 = 1u64;
        print(choose(fn first));
        print(choose(fn math /* nested /* comment */ */ :: min::<Count>));
        print(choose(fn [delta:u64](a:u64,b:u64)->u64{return a+b+delta;}));"#,
        "4\n2\n7\n",
        GENERIC,
    );
    let origin = ir
        .program()
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .find(|o| o.template.ends_with("_min"))
        .unwrap();
    assert_ne!(
        origin.definition.source_id(),
        origin.calls[0].span.source_id()
    );
    assert_eq!(
        ir.sources().slice(origin.calls[0].argument_spans[0]),
        Some("Count")
    );
}

#[test]
fn nested_types_lengths_and_void_calls_keep_their_argument_sites() {
    replay(
        r#"type Key<T>{value:T}
        fn id<T>(x:T)->T {return x;}
        fn report<T,const N:i64>(x:T)->void {print(x);print(N);}
        k: = invoke(fn id::<Key<u8>>,Key::<u8>{value:7});
        invoke((fn report::<u8, 3>), k.value);"#,
        "7\n3\n",
        DIRECT,
    );
}

#[test]
fn an_inactive_enum_payload_uses_zero_without_creating_a_reference() {
    replay(
        "enum Choice { Some { f:fn(u8)->u8 }, None }
        fn id<T>(x:T)->T{return x;}
        a: = Choice::Some { f:fn id::<u8> };
        b: = Choice::None{};
        print(1);",
        "1\n",
        GENERIC,
    );
}

#[test]
fn unused_references_still_require_the_declared_input_and_output_types() {
    let source = "fn id<T>(x:T)->T{return x;} f: = fn id::<u8>; print(0);";
    let (ir, vm) = images(source);
    assert_eq!(ir["format_version"], 74);
    assert_eq!(vm["vm_format_version"], 67);
    assert_eq!(ir["generic_origins"], vm["generic_origins"]);
    for (image, version, old, direct) in [
        (
            &ir,
            "/format_version",
            IR_BORROWED_RECORDS,
            IR_DIRECT_DISPATCH,
        ),
        (
            &vm,
            "/vm_format_version",
            VM_BORROWED_RECORDS,
            VM_DIRECT_DISPATCH,
        ),
    ] {
        let usage = &image["generic_origins"][0]["calls"][0];
        assert_eq!(usage["function_value"], true);
        let mut unmarked = usage.clone();
        unmarked.as_object_mut().unwrap().remove("function_value");
        reject_edits(
            image,
            &[
                (version, json!(old)),
                (version, json!(direct)),
                ("/records/0/name", json!("$fn_u8_to_bool")),
                ("/records/0/name", json!("$fn_i64_to_u8")),
                ("/records/0/variants/0", json!("$generic_7_id")),
                ("/records/0/variants/0", json!("$other_0_id")),
                ("/generic_origins/0/calls/0", unmarked),
                ("/generic_origins/0/calls/0/function_value", json!(false)),
                ("/generic_origins/0/calls/0/inferred", json!(true)),
                ("/generic_origins/0/parameters/0/argument", json!("bool")),
                (
                    "/generic_origins/0/calls/0/span/start",
                    json!(source.find("id::<").unwrap()),
                ),
                (
                    "/generic_origins/0/calls/0/argument_spans/0/start",
                    json!(source.find("id::<").unwrap()),
                ),
                (
                    "/source_text",
                    json!(source.replace("fn id::<", "fn ix::<")),
                ),
            ],
        );
    }
}

#[test]
fn a_different_well_typed_candidate_cannot_replace_the_written_choice() {
    let (ir, vm) = images(
        "fn n<T,const N:i64>(x:T)->i64{return N;}
        a: = fn n::<u8,2>;
        b: = fn n::<u8,9>;
        print(invoke(a,0));
        print(invoke(b,0));",
    );
    assert_eq!(ir["format_version"], IR_GENERIC_FUNCTION_VALUES);
    assert_eq!(vm["vm_format_version"], VM_GENERIC_FUNCTION_VALUES);
    for image in [&ir, &vm] {
        assert_eq!(
            image["records"][0]["variants"],
            json!(["$generic_0_n", "$generic_1_n"])
        );
        reject_edits(
            image,
            &[
                ("/generic_origins/0/parameters/1/argument", json!("9")),
                (
                    "/generic_origins/0/calls/0",
                    image["generic_origins"][1]["calls"][0].clone(),
                ),
            ],
        );
    }
    let tag = "/entry/top_level/0/4/bind/5/4/construct/fields/0/value/4/i64";
    assert_eq!(ir.pointer(tag).unwrap(), 0);
    reject_edits(&ir, &[(tag, json!(1))]);
    let tag = "/entry/instructions/0/2/i64";
    assert_eq!(vm.pointer(tag).unwrap(), 0);
    reject_edits(&vm, &[(tag, json!(1))]);
}

#[test]
fn two_references_to_one_target_each_keep_their_own_location() {
    let (ir, vm) = images("fn id<T>(x:T)->T{return x;} a: = fn id::<u8>; b: = fn id::<u8>;");
    for image in [&ir, &vm] {
        let calls = &image["generic_origins"][0]["calls"];
        assert_eq!(calls.as_array().unwrap().len(), 2);
        let mut second = calls[1].clone();
        second.as_object_mut().unwrap().remove("function_value");
        reject_edits(
            image,
            &[
                ("/generic_origins/0/calls/1", second),
                ("/generic_origins/0/calls/1", calls[0].clone()),
            ],
        );
    }
}

#[test]
fn ordinary_calls_keep_their_original_encoding() {
    let (ir, vm) = images("fn id<T>(x:T)->T{return x;} print(id::<u8>(1));");
    for (image, version, current, new) in [
        (&ir, "/format_version", 25, 74),
        (&vm, "/vm_format_version", 20, 67),
    ] {
        assert_eq!(image.pointer(version).unwrap(), current);
        let mut call = image["generic_origins"][0]["calls"][0].clone();
        assert!(call.get("function_value").is_none());
        call["function_value"] = json!(true);
        reject_edits(
            image,
            &[(version, json!(new)), ("/generic_origins/0/calls/0", call)],
        );
    }
}
