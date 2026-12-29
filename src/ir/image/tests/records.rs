use super::*;
use serde_json::json;

const PAIR: &str = "type Pair { x:i64, y:bool } p:=Pair{y:true,x:7}; print(p.x);";

const NAMED_ROWS: &str = r#"type Row { name:string, cells:[[i64];1] }
    mut a:=Row{name:concat("A","B"),cells:[array_copy([1])]};
    b:=a;"#;
const TWIN_ROWS: &str = "type Pair { left:[[i64];1], right:[[i64];1] }
    mut a:=Pair{left:[array_copy([2])],right:[array_copy([3])]};
    b:=a;";

#[test]
fn fixed_record_copies_allocate_and_free_each_row_once() {
    use crate::runtime::array_heap::{ArrayCounts, count_array_ops};

    for (source, output, allocations) in [
        (NAMED_ROWS, "{name: \"AB\", cells: [[1]]}\n", 2),
        (TWIN_ROWS, "{left: [[2]], right: [[3]]}\n", 4),
    ] {
        let (ir, vm) = save(&format!("{source} print(b);"));
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        let expected = (
            output.to_owned(),
            ArrayCounts {
                allocations,
                retains: 0,
                releases: allocations,
                frees: allocations,
            },
        );
        assert_eq!(
            count_array_ops(|| ir_executor::run(ir.program()).unwrap()),
            expected
        );
        assert_eq!(
            count_array_ops(|| crate::run_bytecode(vm.program()).unwrap()),
            expected
        );
    }
}

#[test]
fn fixed_record_copy_requires_the_string_retain_and_two_releases() {
    let (ir, vm) = images(NAMED_ROWS);
    let copy = &ir["entry"]["top_level"][1]["op"]["bind"]["value"]["op"]["call"]["id"];
    let body = format!("/functions/{copy}/body");
    let steps = format!("{body}/instructions");
    let retain = ir.pointer(&body).unwrap()[3]["op"]["retain"].clone();
    let original = ir["entry"]["top_level"][3]["op"]["call"]["arguments"][0]["op"]["read"].clone();
    reject_edits(
        &ir,
        &[
            (&format!("{body}/3/op"), json!({"release": retain})),
            (&format!("{body}/3/start"), json!(0)),
            (
                &format!("{body}/5/op/for/body/3/op/bind/value/start"),
                json!(0),
            ),
            ("/entry/top_level/2/op/call/arguments/0/op/read", original),
        ],
    );
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/8/op"), json!("release")),
            (&format!("{steps}/8/origin/1/start"), json!(0)),
            (&format!("{steps}/9/op/load"), json!(1)),
            (&format!("{steps}/74/op/jump"), json!(9)),
            ("/entry/instructions/5/op/load", json!(0)),
        ],
    );
}

#[test]
fn fixed_record_copy_preserves_the_source_and_position_of_equal_typed_rows() {
    let (ir, vm) = images(TWIN_ROWS);
    let copy = &ir["entry"]["top_level"][1]["op"]["bind"]["value"]["op"]["call"]["id"];
    let body = format!("/functions/{copy}/body");
    let steps = format!("{body}/instructions");
    let right = format!("{body}/4/op/bind/value/op/field");
    let constructor = format!("{body}/6/op/bind/value/op/construct/fields");
    let borrowed = ir.pointer(&body).unwrap()[0]["op"]["bind"]["declaration"].clone();
    let mut fields = ir.pointer(&constructor).unwrap().clone();
    let first = fields[0]["value"]["op"].clone();
    fields[0]["value"]["op"] = fields[1]["value"]["op"].clone();
    fields[1]["value"]["op"] = first;
    reject_edits(
        &ir,
        &[
            (&format!("{right}/field"), json!(0)),
            (&format!("{right}/base/op/read"), borrowed),
            (
                &format!("{body}/5/op/for/condition/op/less_i64/1/op/i64"),
                json!(0),
            ),
            (&constructor, fields),
        ],
    );

    // Load both complete rows in reverse order. The stack still has the
    // expected types and both owners are transferred exactly once.
    let mut instructions = vm.pointer(&steps).unwrap().clone();
    instructions[136]["op"]["load"] = json!(15);
    instructions[137]["op"]["load"] = json!(3);
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/70/op/load"), json!(1)),
            (&format!("{steps}/71/op/field/field"), json!(0)),
            (&format!("{steps}/12/op/for"), json!(75)),
            (&format!("{steps}/76/op/i64"), json!(0)),
            (&steps, instructions),
        ],
    );
}

#[test]
fn the_table_uses_declaration_order_and_construction_uses_source_order() {
    let (ir, vm) = images(PAIR);
    assert_eq!(ir["format_version"], 21);
    assert_eq!(vm["vm_format_version"], 16);
    assert_eq!(ir["records"], vm["records"]);
    let construct = "/entry/top_level/0/op/bind/value/op/construct";
    let fields = ir.pointer(construct).unwrap()["fields"].as_array().unwrap();
    assert_eq!(fields[0]["field"], 1);
    assert_eq!(
        vm["entry"]["instructions"][2]["op"]["construct"]["fields"],
        json!([1, 0])
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/records", json!([])),
                ("/records/0/name", json!("")),
                ("/records/0/span/file", json!(1)),
                ("/records/0/span/end", json!(64)),
                ("/records/0/fields/0/name", json!("y")),
                ("/records/0/fields/0/span/file", json!(1)),
                ("/records/0/fields/0/span/end", json!(20)),
                ("/records/0/fields/0/ty", json!("bool")),
                ("/records/0/fields/0/ty", json!({"record": 0})),
                ("/records/0/fields/0/ty", json!({"record": usize::MAX})),
            ],
        );
    }
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(20)),
            ("/entry/top_level/0/op/bind/declaration/ty/record", json!(1)),
            (&format!("{construct}/record"), json!(1)),
            (&format!("{construct}/fields"), json!([fields[1]])),
            (
                &format!("{construct}/fields"),
                json!([fields[1], fields[0]]),
            ),
            (&format!("{construct}/fields/1/field"), json!(1)),
            (&format!("{construct}/fields/0/span/end"), json!(40)),
            ("/entry/top_level/1/op/print_i64/op/field/field", json!(2)),
            (
                "/entry/top_level/1/op/print_i64/op/field/base/start",
                json!(0),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(15)),
            ("/entry/slots/0/ty/record", json!(1)),
            ("/entry/instructions/2/op/construct/record", json!(1)),
            ("/entry/instructions/2/op/construct/has_base", json!(true)),
            ("/entry/instructions/2/op/construct/fields", json!([0])),
            ("/entry/instructions/2/op/construct/fields", json!([0, 1])),
            ("/entry/instructions/2/op/construct/fields", json!([1, 1])),
            ("/entry/instructions/2/op/construct/fields", json!([1, 2])),
            ("/entry/instructions/5/op/field/field", json!(2)),
        ],
    );
}

#[test]
fn record_and_field_counts_select_the_oldest_compatible_format() {
    for (n, ir_version, vm_version) in [(64, 21, 16), (65, 22, 17)] {
        let fields = (0..n)
            .map(|i| format!("x{i}:i64"))
            .collect::<Vec<_>>()
            .join(",");
        let values = (0..n)
            .map(|i| format!("x{i}:{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let types = (0..n)
            .map(|i| format!("type T{i} {{ x:i64 }} "))
            .collect::<String>();
        let last = n - 1;
        for source in [
            format!("type P {{{fields}}} p:=P{{{values}}}; print(p.x{last});"),
            format!("{types} p:=T{last}{{x:7}}; print(p.x);"),
        ] {
            let (ir, vm) = images(&source);
            assert_eq!(ir["format_version"], ir_version);
            assert_eq!(vm["vm_format_version"], vm_version);
            if n == 65 {
                reject_edits(&ir, &[("/format_version", json!(21))]);
                reject_edits(&vm, &[("/vm_format_version", json!(16))]);
            }
        }
    }
}

#[test]
fn even_unused_definitions_have_bounded_finite_values() {
    let (ir, vm) =
        images("type Outer { a:Inner, b:Inner } type Inner { grid:[[i64;32];64] } print(3);");
    for image in [ir, vm] {
        reject_edits(
            &image,
            &[
                ("/records/1/name", json!("Outer")),
                ("/records/1/fields/0/ty", json!({"record":0})),
                // Two 64 x 32 grids fit. Adding a column to each exceeds 4,096.
                ("/records/1/fields/0/ty/element/dimensions/0", json!(33)),
                ("/records/1/fields/0/ty/element/dimensions/0", json!(null)),
                ("/records/1/fields/0/ty", json!({"dynamic":"i64"})),
            ],
        );
    }
    let chain = (1..8)
        .map(|n| format!("type T{n} {{ next:T{} }} ", n + 1))
        .collect::<String>();
    let (ir, vm) = images(&format!(
        "{chain} type T8 {{ last:i64 }} type T9 {{ n:i64 }} print(1);"
    ));
    for image in [ir, vm] {
        reject_edits(&image, &[("/records/7/fields/0/ty", json!({"record":8}))]);
    }
}

const OWNED_PAIR: &str = r#"
    type Pair { name: string, tag: string }
    p: = Pair { name: concat("a", "b"), tag: "C" };
    b: = p;
    print(b.name);
    print(p.tag);
"#;

#[test]
fn record_managers_visit_each_owned_field_in_order() {
    let (ir, vm) = images(OWNED_PAIR);
    assert_eq!(ir["format_version"], 29);
    assert_eq!(vm["vm_format_version"], 24);
    // Both fields have the same type. The type checker alone would accept
    // a second retain of name or a second release of tag.
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(28)),
            ("/functions/2/body/1/op/retain/op/field/field", json!(0)),
            ("/functions/3/body/1/op/release/op/field/field", json!(1)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(23)),
            ("/functions/2/body/instructions/4/op/field/field", json!(0)),
            ("/functions/3/body/instructions/4/op/field/field", json!(1)),
        ],
    );
    for (image, path, width) in [
        (&ir, "/functions/3/body", 1),
        (&vm, "/functions/3/body/instructions", 3),
    ] {
        let mut reversed = image.pointer(path).unwrap().clone();
        let mut missing = reversed.clone();
        reversed.as_array_mut().unwrap()[..2 * width].rotate_left(width);
        missing.as_array_mut().unwrap().drain(..width);
        reject_edits(image, &[(path, reversed), (path, missing)]);
    }
}

#[test]
fn reading_a_field_needs_its_parent_until_the_last_read() {
    let (ir, vm) = images(OWNED_PAIR);
    // Move the release of b before print(b.name), keeping the borrowed
    // field in its original temporary.
    let mut body = ir["entry"]["top_level"].clone();
    let steps = body.as_array_mut().unwrap();
    assert!(steps[8]["op"].get("call").is_some());
    steps[4..=8].rotate_right(1);
    reject_edits(&ir, &[("/entry/top_level", body)]);
    let mut instructions = vm["entry"]["instructions"].clone();
    let steps = instructions.as_array_mut().unwrap();
    assert!(steps[20]["op"].get("call").is_some());
    steps[10..=20].rotate_right(2);
    reject_edits(&vm, &[("/entry/instructions", instructions)]);
}

#[test]
fn a_base_copy_keeps_its_inputs_until_the_new_value_is_retained() {
    let (ir, vm) = images(
        r#"type P{name:string,val:i64}
        p:=P{name:concat("a","b"),val:8};
        b:=P{..p,val:2}; print(b.name);print(p.val);"#,
    );
    let mut body = ir["functions"][1]["body"].clone();
    assert!(
        body.as_array_mut().unwrap().remove(5)["op"]
            .get("call")
            .is_some()
    );
    reject_edits(&ir, &[("/functions/1/body", body)]);
    let mut instructions = vm["functions"][1]["body"]["instructions"].clone();
    instructions.as_array_mut().unwrap().drain(12..14);
    reject_edits(&vm, &[("/functions/1/body/instructions", instructions)]);
    let (ir, vm) = images(r#"type P{text:string} p:=P{text:"x"};print(p.text);"#);
    assert_eq!(ir["format_version"], 21);
    assert_eq!(vm["vm_format_version"], 16);
}

#[test]
fn a_copied_array_field_needs_its_own_storage_and_a_checked_retain() {
    let (ir, vm) = images(
        "type P{values:[i64], n:i64}
         p:=P{n:0,values:array_copy([1,2])};
         b:=P{..p, n:2}; print(b.n);",
    );
    assert_eq!(ir["format_version"], 30);
    assert_eq!(vm["vm_format_version"], 25);
    // Redirect a generated field to the borrowed source of the same type,
    // mix generated and explicit fields, or free the storage instead of retaining it.
    let original = ir["functions"][1]["body"][2]["op"]["bind"]["declaration"].clone();
    let array = ir["functions"][3]["body"][0]["op"]["retain_array"].clone();
    assert!(array.is_object());
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(29)),
            (
                "/functions/1/body/8/op/bind/value/op/construct/fields/0/value/op/read",
                original,
            ),
            (
                "/functions/1/body/8/op/bind/value/op/construct/fields/0/generated",
                json!(false),
            ),
            ("/functions/3/body/0/op", json!({"free_array":array})),
        ],
    );
    let code = &vm["functions"][1]["body"]["instructions"];
    assert_eq!(code[6]["op"], json!({"borrow":3}));
    assert_eq!(code[54]["op"], json!({"load":5}));
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(24)),
            ("/functions/1/body/instructions/54/op/load", json!(3)),
            (
                "/functions/1/body/instructions/56/op/construct/fields/0",
                json!(0),
            ),
            ("/functions/3/body/instructions/1/op", json!("free_array")),
        ],
    );
}

#[test]
fn array_storage_cannot_be_claimed_by_a_shallow_binding() {
    // Test the common ownership check in isolation. A later exit check
    // could otherwise mask an invalid transfer by reporting a leaked owner.
    for field in [false, true] {
        let mut state = owners::Owners::default();
        state.parameter(0, false);
        state.read(0).unwrap();
        if field {
            state.project(true).unwrap();
        }
        let mut loan = state.clone();
        loan.bind(1, true, true).unwrap();
        assert_eq!(
            state.bind(1, false, true),
            Err("shallow copy of dynamic storage")
        );
    }
}

#[test]
fn array_fields_check_types_and_sizes_even_in_unused_records() {
    let (ir, vm) = images("type P{values:[[Row;2]]} type Row{x:[[i64;32];64]} print(1);");
    for image in [ir, vm] {
        reject_edits(
            &image,
            &[
                ("/records/0/fields/0/ty", json!({"dynamic":{"record":0}})),
                ("/records/0/fields/0/ty", json!({"dynamic":{"record":2}})),
                ("/records/1/fields/0/ty/element/dimensions/0", json!(33)),
            ],
        );
    }
}

#[test]
fn an_older_record_format_cannot_hide_owned_fields() {
    let (ir, vm) = images(r#"type Point { x:i64 } print(concat("a","b"));"#);
    for image in [ir, vm] {
        reject_edits(
            &image,
            &[
                ("/records/0/fields/0/ty", json!("string")),
                (
                    "/records/0/fields/0/ty",
                    json!({"element":"string","length":1}),
                ),
            ],
        );
    }
}

#[test]
fn equal_layouts_do_not_make_two_records_interchangeable() {
    let (ir, vm) = images("type A{x:i64} type B{x:i64} a:=A{x:1}; print(a.x);");
    reject_edits(
        &ir,
        &[("/entry/top_level/1/op/print_i64/op/field/record", json!(1))],
    );
    reject_edits(&vm, &[("/entry/instructions/4/op/field/record", json!(1))]);
}

#[test]
fn defaults_keep_the_declaration_and_each_separate_use() {
    let (ir, vm) = images("type P{x:i64=2,y:i64,z:i64=5} p:=P{y:4}; print(p);");
    assert_eq!(ir["format_version"], 23);
    assert_eq!(vm["vm_format_version"], 18);
    assert_eq!(ir["records"], vm["records"]);
    assert_eq!(ir["defaults"].as_array().unwrap().len(), 2);
    let path = "/entry/top_level/0/op/bind/value/op/construct/fields";
    let fields = ir.pointer(path).unwrap().as_array().unwrap();
    assert_ne!(ir["defaults"][0]["id"], fields[1]["value"]["id"]);
    assert_eq!(ir["defaults"][0]["op"], fields[1]["value"]["op"]);
    let order = "/entry/instructions/3/op/construct/fields";
    assert_eq!(
        vm.pointer(order).unwrap(),
        &json!([1, {"default":0}, {"default":2}])
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/records/0/fields/0/default", json!(null)),
                ("/records/0/fields/0/default/file", json!(7)),
                ("/records/0/fields/0/default/end", json!(15)),
            ],
        );
    }
    let mut generated = fields[1].clone();
    generated["generated"] = json!(true);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(22)),
            ("/defaults", json!([])),
            ("/defaults/0/id", fields[1]["value"]["id"].clone()),
            ("/defaults/0/op", json!({"bool":true})),
            (&format!("{path}/1"), generated),
            (&format!("{path}/1/default"), json!(false)),
            (&format!("{path}/1/span/start"), json!(8)),
            (&format!("{path}/2/value/start"), json!(13)),
            (path, json!([fields[0], fields[2], fields[1]])),
            (path, json!([fields[1], fields[0], fields[2]])),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(17)),
            (order, json!([1,0,{"default":2}])),
            (order, json!([1,{"default":2},{"default":0}])),
            (order, json!([{"default":0},1,{"default":2}])),
            ("/entry/instructions/1/origin/1/start", json!(12)),
            ("/entry/instructions/1/origin/1/file", json!(3)),
        ],
    );
}

#[test]
fn unused_defaults_and_defaults_inside_other_expressions_round_trip() {
    images(include_str!(
        "../../../../examples/product_update_order.ceru"
    ));
    images(include_str!("../../../../examples/sum_values.ceru"));
    images(include_str!("../../../../examples/string_byte_length.ceru"));
    images(
        "type Inner{a:i64,b:i64=7} type Outer{a:i64,b:Inner=Inner{a:2}}
        print(Outer{a:1});print(Outer{a:3});",
    );
    images(
        "type T{n:i64,m:bool=true && (false || true)}
        print(false || T{n:1}.m); print(false && T{n:2}.m);",
    );
    images("type T{n:i64=1/0} print(7);");
    let (ir, vm) = images("type T{n:i64,k:i64=10} a:=T{n:2}; b:=T{..a,k:9};");
    let mut update = ir
        .pointer("/entry/top_level/1/op/bind/value/op/construct/fields")
        .unwrap()
        .clone();
    update[0] = ir
        .pointer("/entry/top_level/0/op/bind/value/op/construct/fields/1")
        .unwrap()
        .clone();
    update[0]["value"]["id"] = json!(100);
    reject_edits(
        &ir,
        &[(
            "/entry/top_level/1/op/bind/value/op/construct/fields",
            update,
        )],
    );
    let mut instructions = vm["entry"]["instructions"].clone();
    instructions[5]["origin"][1] = instructions[1]["origin"][1].clone();
    instructions[6]["op"]["construct"]["fields"] = json!([{"default":1}]);
    reject_edits(&vm, &[("/entry/instructions", instructions)]);
}
