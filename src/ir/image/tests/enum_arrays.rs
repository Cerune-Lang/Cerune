use super::*;
use serde_json::json;

const FIXED_STRINGS: &str = r#"enum E { Some { names:[string;2] },None }
    v:=E::Some{names:[concat("a","b"),"B"]};copy:=v;print(copy);"#;

#[test]
fn fixed_string_payload_releases_the_copy_between_calls() {
    let (mut ir, mut vm) = images(
        r#"enum E{Some{names:[string;2]},None}
        fn show()->void {
            mut v:=E::Some{names:[concat("a","b"),concat("c","d")]};
            copy:=v; v=E::None{}; print(copy); print(v);
        }
        show(); show();"#,
    );
    // The second call fits only if both strings from the first call were freed.
    for image in [&mut ir, &mut vm] {
        image["string_heap_limit"] = json!(4);
    }
    let ir = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
    let vm = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
    let output = "Some{names: [\"ab\", \"cd\"]}\nNone{}\n".repeat(2);
    assert_eq!(ir_executor::run(ir.program()).unwrap(), output);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), output);
}

#[test]
fn fixed_string_payload_managers_check_the_tag_and_visit_both_elements() {
    let (ir, vm) = images(FIXED_STRINGS);
    assert_eq!(ir["format_version"], IR_UTF8);
    assert_eq!(vm["vm_format_version"], VM_UTF8);
    for (action, wrong, pc) in [("retain", "release", 9), ("release", "retain", 11)] {
        let manager = ir["functions"]
            .as_array()
            .unwrap()
            .iter()
            .position(|f| {
                f["signature"]["helper"] == action && f["body"][0]["op"].get("if").is_some()
            })
            .unwrap();
        let branch = format!("/functions/{manager}/body/0/op/if");
        let steps = format!("/functions/{manager}/body/instructions");
        let child = &ir.pointer(&branch).unwrap()["then_body"][0]["op"]["call"]["id"];
        let traversal = format!("/functions/{child}/body/0/op/for");
        let array_steps = format!("/functions/{child}/body/instructions");
        // Starting at 1 skips the first retain or the last release. Both
        // changes are in bounds, as is swapping retain with release.
        let item = format!("{traversal}/body/0/op");
        let element = &ir.pointer(&item).unwrap()[action];
        assert_eq!(
            vm.pointer(&format!("{array_steps}/{pc}/op")).unwrap(),
            action
        );
        reject_edits(
            &ir,
            &[
                (
                    &format!("{branch}/condition/op/binary/operands/1/op/i64"),
                    json!(1),
                ),
                (&format!("{branch}/then_body"), json!([])),
                (
                    &format!("{traversal}/initializer/op/bind/value/op/i64"),
                    json!(1),
                ),
                (&item, json!({(wrong): element})),
            ],
        );
        reject_edits(
            &vm,
            &[
                (&format!("{steps}/2/op/i64"), json!(1)),
                (&format!("{steps}/4/op/jump_if_false"), json!(5)),
                (&format!("{array_steps}/0/op/i64"), json!(1)),
                (&format!("{array_steps}/{pc}/op"), json!(wrong)),
            ],
        );
    }
}

#[test]
fn fixed_string_payload_requires_empty_strings_in_the_inactive_variant() {
    // concat enables ownership lowering. Neither element of Some.names
    // can carry data when the tag selects None.
    let (ir, vm) = images(
        r#"enum E { Some { names:[string;2] },None }
        v:=E::None{};copy:=v;print(concat("a","b"));"#,
    );
    for (statement, pc) in [(1, 2), (3, 6)] {
        let ir_text = format!("/functions/0/body/{statement}/op/bind/value/op/string");
        let vm_text = format!("/functions/0/body/instructions/{pc}/op/string");
        reject_edits(&ir, &[(&ir_text, json!("x"))]);
        reject_edits(&vm, &[(&vm_text, json!("x"))]);
    }
}

const COPY: &str = "enum Result{Bytes{data:[u8]},Missing} x: = Result::Bytes{data:array_copy([6u8,8u8])};y: = x;print(y);print(x);";

const GROUP: &str = r#"enum Row { Bytes{xs:[u8]}, Empty }
            enum Group { Rows{data:[Row]}, Empty }
            g:=Group::Rows{data:array_copy([Row::Bytes{xs:array_copy([8u8])}])};
            c:=g; print(c);"#;

#[test]
fn copy_keeps_only_the_selected_payload_alive() {
    for (source, output) in [
        (
            r#"enum Row { Bytes{xs:[u8]}, Text{xs:[string]}, Empty }
            mut table := array_copy([array_copy([
                Row::Bytes {xs:array_copy([3u8])},
                Row::Text {xs:array_copy([concat("a","b")])}
            ])]);
            copy:=table;
            table[0][1]=Row::Empty{};
            print(copy); print(table);"#,
            "[[Bytes{xs: [3]}, Text{xs: [\"ab\"]}]]\n[[Bytes{xs: [3]}, Empty{}]]\n",
        ),
        (GROUP, "Rows{data: [Bytes{xs: [8]}]}\n"),
        (
            r#"enum P { Data{xs:[u8]}, Empty }
            row:=array_copy([P::Data{xs:array_copy([3u8])}]);
            mut m:[[P]]=array_copy([row]);
            array_reserve(m,2);
            print(array_try_push(m,row));print(array_try_push(m,row));print(m);"#,
            "true\nfalse\n[[Data{xs: [3]}], [Data{xs: [3]}]]\n",
        ),
        (
            include_str!("../../../../experiments/images/packet.ceru"),
            "0\n6\n",
        ),
        (
            r#"enum E{A{x:[u8],v:i64,w:[u8]},B{reason:string}}
            mut a:E=E::A{x:array_copy([3u8]),v:2,w:array_copy([4u8])};
            b:=a;
            a=E::B{reason:concat("a","b")};
            c:=a;
            print(b);print(c);"#,
            "A{x: [3], v: 2, w: [4]}\nB{reason: \"ab\"}\n",
        ),
        (
            r#"enum E{tag{x:[string]},Empty}
            a:=E::tag{x:array_copy([concat("a","b")])};b:=a;print(b);
            c:=E::Empty{};d:=c;print(d);"#,
            "tag{x: [\"ab\"]}\nEmpty{}\n",
        ),
        (
            "enum E{A{x:[i64]},B} a:=E::A{x:array_copy_range([1],0,0)};
          b:=a;print(b==a); print(b);print(E::B{});",
            "true\nA{x: []}\nB{}\n",
        ),
    ] {
        let (ir, vm) = save(source);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        assert_eq!(ir_executor::run(ir.program()).unwrap(), output);
        assert_eq!(crate::run_bytecode(vm.program()).unwrap(), output);
    }
}

#[test]
fn copied_enum_rows_preserve_values_and_array_ownership() {
    use crate::runtime::array_heap::{ArrayCounts, count_array_ops};

    // The payload starts in a literal. Both the outer array and its copy
    // each allocate one row and one new payload. Missing owns no storage.
    let packets = include_str!("../../../../experiments/images/packets.ceru");
    // Extracting a field keeps the array alive after its parent is dropped.
    let field = r#"type Packet { bytes: [u8] }
        fn get() -> Packet { return Packet { bytes:array_copy([6u8]) }; }
        data:=get().bytes;
        print(data);"#;
    for (source, output, allocations, retains) in [
        (field, "[6]\n", 1, 1),
        (
            packets,
            "[Data{bytes: [6]}, Missing{}]\n[Missing{}, Missing{}]\n",
            5,
            0,
        ),
    ] {
        let original = crate::compile_to_ir(source).unwrap();
        let bytecode = crate::bytecode::lower(&original).unwrap();
        let expected = count_array_ops(|| ir_executor::run(&original).unwrap());
        assert_eq!(expected.0, output);
        assert_eq!(
            expected.1,
            ArrayCounts {
                allocations,
                retains,
                releases: allocations + retains,
                frees: allocations,
            }
        );
        assert_eq!(
            count_array_ops(|| crate::run_bytecode(&bytecode).unwrap()),
            expected
        );

        let (ir, vm) = save(source);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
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
fn enum_rows_only_branch_to_copy_the_selected_payload() {
    let (ir, vm) = images(include_str!("../../../../experiments/images/packets.ceru"));
    let copy = &ir["entry"]["top_level"][1][4]["bind"]["value"][4]["call"]["id"];
    let body = format!("/functions/{copy}/body");
    let steps = format!("{body}/5/4/for/body");
    let dst = ir.pointer(&format!("{body}/4/4/bind/declaration")).unwrap();
    // Reading the new array as the source would expose an unfinished row.
    let read = json!({"read":{"id":dst["id"],"name":dst["name"],"ty":dst["ty"]}});
    reject_edits(
        &ir,
        &[
            (&format!("{steps}/0/4/bind/value/4"), read),
            (
                &format!("{steps}/7/4/if/condition/4/binary/operands/1/4/i64"),
                json!(1),
            ),
            (&format!("{steps}/8/4/if/then_body"), json!([])),
        ],
    );

    // PC 24 reads the source. The tag checks at 46 and 103 may skip only
    // their own arm, and both arms must write the same temporary (slot 12).
    let steps = format!("{body}/instructions");
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/24/2/load"), json!(4)),
            (&format!("{steps}/46/2/jump_if_false"), json!(110)),
            (&format!("{steps}/98/2/assign"), json!(11)),
            (&format!("{steps}/103/2/jump_if_false"), json!(113)),
            (&format!("{steps}/117/2/jump"), json!(42)),
        ],
    );
}

#[test]
fn push_transfers_only_the_completed_enum_after_checking_capacity() {
    let (ir, vm) = images(
        r#"fn count() -> i64 {print(9); return 1;}
        enum P { Data{xs:[u8]}, Empty }
        mut m:[P]=array_repeat::<P>(P::Empty{},0);
        array_reserve(m,1);
        print(array_try_push(m,P::Data{xs:array_copy([3u8])}));"#,
    );
    // The borrowed input and the finished copy have the same type.
    // Only the finished copy can become a new element.
    let arm = "/entry/top_level/12/4/if/then_body";
    let borrowed = ir.pointer(&format!("{arm}/0/4/bind/declaration")).unwrap();
    reject_edits(
        &ir,
        &[
            (&format!("{arm}/5/4/initialize/1/4/read"), borrowed.clone()),
            (&format!("{arm}/3/4/if/then_body"), json!([])),
            // The replacement has the expected type and length, but would
            // print during a copy between the capacity check and the write.
            (
                &format!("{arm}/2/4/if/then_body/2/4/bind/value/4"),
                json!({"call":{"id":0,"name":"count","arguments":[],"result":"i64"}}),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/67/2/jump_if_false", json!(140)),
            ("/entry/instructions/76/2/jump_if_false", json!(145)),
            ("/entry/instructions/143/2/load", json!(16)),
        ],
    );
}

#[test]
fn child_copy_cannot_jump_into_the_parent_constructor() {
    let (ir, vm) = images(GROUP);
    let copy = &ir["entry"]["top_level"][1][4]["bind"]["value"][4]["call"]["id"];
    let steps = format!("/functions/{copy}/body/instructions");
    // The inner loop ends at 104 and the last inner tag ends at 120.
    // The outer constructor starts reading its fields at 128.
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/79/2/for"), json!(128)),
            (&format!("{steps}/113/2/jump_if_false"), json!(129)),
        ],
    );
}

#[test]
fn inactive_array_requires_an_empty_allocation() {
    let (ir, vm) = images("enum Result{Bytes{data:[u8]},Missing} x:=Result::Missing{};print(1);");
    // The release path for Missing visits no Bytes payload.
    reject_edits(
        &ir,
        &[(
            "/functions/0/body/1/4/bind/value/4/allocate/length/4/i64",
            json!(1),
        )],
    );
    reject_edits(&vm, &[("/functions/0/body/instructions/2/2/i64", json!(1))]);
}

#[test]
fn missing_entries_need_no_dummy_record_or_tuple() {
    let (mut ir, mut vm) = images(
        "type Entry { id: u64, totals: (i64, i64) }
         enum Lookup { Found { entries: [Entry] }, Missing }
         result: = Lookup::Missing {}; print(result);",
    );
    for image in [&mut ir, &mut vm] {
        image["array_heap_limit"] = json!(0);
    }
    let ir = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
    let vm = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
    assert_eq!(ir_executor::run(ir.program()).unwrap(), "Missing{}\n");
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), "Missing{}\n");
}

// Like the list of exported functions in Paletta, each row owns an array.
const REPORT: &str = r#"type Row { id: i64, parameters: [string] }
enum Reply { Found{rows:[Row]}, Missing }
a:=Reply::Missing{}; b:=a; print(b);"#;
const PUSH_NESTED: &str = r#"type Row { values:[i64] }
type Pair { left:Row, right:Row }
pair:=Pair{left:Row{values:array_copy([2])}, right:Row{values:array_copy([8])}};
mut pairs:[Pair]=array_empty::<Pair>();
array_reserve(pairs,1);
print(array_try_push(pairs,pair));print(array_try_push(pairs,pair));print(pairs);"#;

const PUSH_RECORD: &str = r#"type Row { id: i64, code: i64, name: string, parameters: [string], tags: [string] }
row:=Row{id:7, code:8, name:concat("f","n"), parameters:array_copy(["x"]), tags:array_copy(["a"])};
mut rows:[Row]=array_repeat::<Row>(row,0);
array_reserve(rows,1);
print(array_try_push(rows,row));
print(array_try_push(rows,row));print(rows);"#;

const PUSH_FIXED: &str = r#"type Row { head:[i64;1], tail:[i64;1], values:[i64] }
row:=Row{head:[7], tail:[8], values:array_copy([1])};
mut rows:[Row]=array_repeat::<Row>(row,0);
array_reserve(rows,1);
print(array_try_push(rows,row));print(array_try_push(rows,row));print(rows);"#;

#[test]
fn saved_rows_preserve_push_capacity_and_parameter_values() {
    use crate::runtime::array_heap::count_array_ops;

    for (source, output) in [
        (REPORT, "Missing{}\n"),
        (
            r#"type Row { values: [i64] }
            row:=Row{ values:array_copy([1,2]) };
            mut rows:[Row]=array_repeat::<Row>(row,0);
            array_reserve(rows,1);
            print(array_try_push(rows,row));print(rows);"#,
            "true\n[{values: [1, 2]}]\n",
        ),
        (
            // Ribuné copies each instruction by value and retains each binding's name.
            r#"enum Action { Store { slot: i64 }, Print }
            type Instruction { action: Action, start: i64, end: i64 }
            type Binding { name: string }
            type Body { code: [Instruction], bindings: [Binding] }
            mut bodies: [Body] = array_empty::<Body>();
            array_reserve(bodies, 1);
            body := Body {
                code: array_copy([Instruction { action: Action::Store { slot: 7 }, start: 2, end: 8 }]),
                bindings: array_copy([Binding { name: concat("mi", "llis") }])
            };
            print(array_try_push(bodies, body)); print(bodies);"#,
            "true\n[{code: [{action: Store{slot: 7}, start: 2, end: 8}], bindings: [{name: \"millis\"}]}]\n",
        ),
        (
            // Only Text retains a string, but both variants use the same helper.
            r#"enum Action { Text { value: string }, Print }
            type Instruction { action: Action }
            type Body { code: [Instruction] }
            mut bodies: [Body] = array_empty::<Body>();
            array_reserve(bodies, 1);
            mut row := Body { code: array_copy([
                Instruction { action: Action::Text { value: concat("a", "b") } },
                Instruction { action: Action::Print {} }
            ]) };
            print(array_try_push(bodies, row));
            row = Body { code: array_empty::<Instruction>() };
            print(bodies);"#,
            "true\n[{code: [{action: Text{value: \"ab\"}}, {action: Print{}}]}]\n",
        ),
        (
            PUSH_NESTED,
            "true\nfalse\n[{left: {values: [2]}, right: {values: [8]}}]\n",
        ),
        (
            PUSH_FIXED,
            "true\nfalse\n[{head: [7], tail: [8], values: [1]}]\n",
        ),
        (
            PUSH_RECORD,
            "true\nfalse\n[{id: 7, code: 8, name: \"fn\", parameters: [\"x\"], tags: [\"a\"]}]\n",
        ),
    ] {
        let original = crate::compile_to_ir(source).unwrap();
        let expected = count_array_ops(|| ir_executor::run(&original).unwrap());
        assert_eq!(expected.0, output);
        let (ir, vm) = save(source);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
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

const PUSH_PARAMETERS: &str = r#"type Binding { name: string, mutable: bool, start: i64, slot: i64, kind: i64 }
type Header { name: string, parameters: [Binding] }
mut rows: [Header] = array_empty::<Header>();
array_reserve(rows, 1);
mut row := Header { name: concat("ti", "ck"), parameters: array_copy([
    Binding { name: concat("mill", "is"), mutable: true, start: 2, slot: 7, kind: 3 },
    Binding { name: "end", mutable: false, start: 9, slot: 8, kind: 4 }
]) };
print(array_try_push(rows, row));
print(array_try_push(rows, row));
row = Header { name: "reset", parameters: array_empty::<Binding>() };
array_reserve(rows, 2);
print(array_try_push(rows, row));
print(rows);"#;

#[test]
fn pushed_headers_keep_their_parameters_after_the_source_is_replaced() {
    use crate::runtime::array_heap::{ArrayCounts, count_array_ops};

    let (ir, vm) = save(PUSH_PARAMETERS);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    // Only rows, the original parameter list and its first copy need storage.
    // The full push and the empty list each add zero allocations.
    let expected = (
        concat!(
            "true\nfalse\ntrue\n",
            "[{name: \"tick\", parameters: [",
            "{name: \"millis\", mutable: true, start: 2, slot: 7, kind: 3}, ",
            "{name: \"end\", mutable: false, start: 9, slot: 8, kind: 4}]}, ",
            "{name: \"reset\", parameters: []}]\n",
        )
        .to_owned(),
        ArrayCounts {
            allocations: 3,
            retains: 0,
            releases: 3,
            frees: 3,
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

#[test]
fn pushed_parameters_must_retain_and_insert_the_completed_binding() {
    let (ir, vm) = images(PUSH_PARAMETERS);
    let arm = "/entry/top_level/6/op/if/then_body";
    let body = format!("{arm}/7/op/for/body");
    // Binding is copied as a whole. The retain helper and the array write
    // must both use the new owner (slot 16), even though slot 15 has its type.
    let item = ir
        .pointer(&format!("{body}/4/op/bind/declaration"))
        .unwrap();
    let source = ir.pointer(&format!("{arm}/3/op/bind/declaration")).unwrap();
    reject_edits(
        &ir,
        &[
            (
                &format!("{body}/6/op/call/arguments/0/op/read"),
                item.clone(),
            ),
            (&format!("{body}/7/op/initialize/1/op/read"), item.clone()),
            (
                &format!("{arm}/8/op/bind/value/op/construct/fields/1/value/op/read"),
                source.clone(),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/66/op/load", json!(15)),
            ("/entry/instructions/69/op/load", json!(15)),
            ("/entry/instructions/77/op/load", json!(7)),
        ],
    );
}

#[test]
fn a_pushed_parameter_with_its_own_dynamic_array_requires_a_deeper_copy() {
    let code = r#"type Binding { parts: [i64] }
        type Header { parameters: [Binding] }
        mut rows: [Header] = array_empty::<Header>();
        array_reserve(rows, 1);
        row := Header { parameters: array_copy([Binding { parts: array_copy([7]) }]) };
        print(array_try_push(rows, row));
        print(rows[0].parameters[0].parts[0]);"#;
    let map = SourceMap::with_anonymous("nested.ceru", code);
    let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let program = crate::compile_source_to_ir(file).unwrap();
    assert_eq!(ir_executor::run(&program).unwrap(), "true\n7\n");
    let depth = NonZeroU32::new(128).unwrap();
    let reason = "unsupported push field: array elements own dynamic arrays";
    assert_eq!(save_ir(&program, file, depth).unwrap_err(), reason);
    assert_eq!(save_vm(&program, file, depth).unwrap_err(), reason);
}

#[test]
fn inactive_rows_require_zero_fields_and_empty_arrays() {
    // Check a record, its array and a second array of records independently.
    let source = REPORT.replace("Found{rows:[Row]}", "Found{head:Row, rows:[Row]}");
    let (ir, vm) = images(&source);
    for (path, pc) in [
        ("1/4/bind/value/4/i64", 2),                    // head.id
        ("2/4/bind/value/4/allocate/length/4/i64", 4),  // head.parameters
        ("4/4/bind/value/4/allocate/length/4/i64", 11), // rows
    ] {
        let body = "/functions/20/body";
        reject_edits(&ir, &[(&format!("{body}/{path}"), json!(1))]);
        reject_edits(
            &vm,
            &[(&format!("{body}/instructions/{pc}/2/i64"), json!(1))],
        );
    }
}

#[test]
fn pushed_record_preserves_distinct_fixed_fields_of_the_same_type() {
    let (ir, vm) = images(PUSH_FIXED);
    // Swapping the two reads still type-checks and keeps every reference count.
    let path = "/entry/top_level/6/op/if/then_body/8/op/bind/value/op/construct/fields";
    let mut fields = ir.pointer(path).unwrap().clone();
    let (head, tail) = fields.as_array_mut().unwrap().split_at_mut(1);
    std::mem::swap(
        &mut head[0]["value"]["op"]["read"],
        &mut tail[0]["value"]["op"]["read"],
    );
    reject_edits(&ir, &[(path, fields)]);

    let mut ops = vm["entry"]["instructions"].clone();
    let (head, tail) = ops.as_array_mut().unwrap().split_at_mut(77);
    std::mem::swap(&mut head[76]["op"], &mut tail[0]["op"]);
    reject_edits(&vm, &[("/entry/instructions", ops)]);
}

#[test]
fn nested_rows_must_stay_in_their_original_fields() {
    let (ir, vm) = images(PUSH_NESTED);
    // The two rows have identical types. Swapping the completed copies
    // preserves the number of allocations and releases, but changes the pair.
    let arm = "/entry/top_level/6/op/if/then_body";
    let fields = format!("{arm}/15/op/bind/value/op/construct/fields");
    let mut swapped = ir.pointer(&fields).unwrap().clone();
    let (left, right) = swapped.as_array_mut().unwrap().split_at_mut(1);
    std::mem::swap(
        &mut left[0]["value"]["op"]["read"],
        &mut right[0]["value"]["op"]["read"],
    );
    reject_edits(
        &ir,
        &[
            (&format!("{arm}/1/op/bind/value/op/field/field"), json!(1)),
            (&fields, swapped),
        ],
    );

    let mut instructions = vm["entry"]["instructions"].clone();
    let (left, right) = instructions.as_array_mut().unwrap().split_at_mut(129);
    std::mem::swap(&mut left[128]["op"], &mut right[0]["op"]);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/23/op/field/field", json!(1)),
            ("/entry/instructions", instructions),
        ],
    );
}

#[test]
fn pushed_record_must_use_each_completed_copy_in_field_order() {
    let (ir, vm) = images(PUSH_RECORD);
    // id and code share a type, as do parameters and tags. Replacing
    // either with its neighbour would still satisfy the type checker.
    let arm = "/entry/top_level/6/op/if/then_body";
    let fields = format!("{arm}/15/op/bind/value/op/construct/fields");
    // Swap the two input bindings while preserving ownership counts, types and origins.
    let mut swapped = ir.pointer(&fields).unwrap().clone();
    let (parameters, tags) = swapped.as_array_mut().unwrap().split_at_mut(4);
    std::mem::swap(
        &mut parameters[3]["value"]["op"]["read"],
        &mut tags[0]["value"]["op"]["read"],
    );
    let name = ir.pointer(&format!("{arm}/4/op/retain")).unwrap();
    let input = ir.pointer(&format!("{arm}/0/op/bind/declaration")).unwrap();
    reject_edits(
        &ir,
        &[
            (&format!("{arm}/1/op/bind/value/op/field/field"), json!(1)),
            (&format!("{arm}/5/op/bind/value/op/field/field"), json!(4)),
            (&format!("{arm}/4/op"), json!({"release": name})),
            (&fields, swapped),
            (&format!("{arm}/17/op/initialize/1/op/read"), input.clone()),
        ],
    );
    let mut instructions = vm["entry"]["instructions"].clone();
    let (parameters, tags) = instructions.as_array_mut().unwrap().split_at_mut(136);
    std::mem::swap(&mut parameters[135]["op"], &mut tags[0]["op"]);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/24/op/field/field", json!(1)),
            ("/entry/instructions/35/op/field/field", json!(4)),
            ("/entry/instructions", instructions),
            ("/entry/instructions/142/op/load", json!(5)),
            // Retaining the name and each string in a row are mandatory.
            ("/entry/instructions/33/op", json!("release")),
            ("/entry/instructions/74/op", json!("release")),
        ],
    );
}

// A plan contains the array one level below the enum, as in Paletta.
const PLAN: &str = r#"type Row { text: string, n: i64 }
type Plan { name: string, rows: [Row] }
enum Load { Ready { book: Plan }, Invalid }
fn empty() -> Plan { return Plan { name: "", rows: array_repeat::<Row>(Row { text:"", n:0 }, 0) }; }
fn get() -> Load { return Load::Invalid {}; }
mut rows: [Row] = empty().rows;
print(array_len(rows));
a:= get(); print(a);"#;

#[test]
fn take_array_from_temporary_and_copy_nested_enum() {
    for (program, expected) in [
        (format!("{PLAN} b:=a; print(b);"), "0\nInvalid{}\nInvalid{}\n"),
        (PLAN.replace("Load::Invalid {}", r#"Load::Ready { book: Plan { name:"sample", rows: array_copy([Row { text:"ok", n:7 }]) } }"#)
            .replace("print(a);", "b:=a; print(b==a);"), "0\ntrue\n"),
    ] {
        let (ir, vm) = save(&program);
        assert_eq!(ir_executor::run(load_ir(&ir[..]).unwrap().program()).unwrap(),expected);
        assert_eq!(crate::run_bytecode(load_vm(&vm[..]).unwrap().program()).unwrap(),expected);
    }
}

#[test]
fn check_the_empty_plan_and_retain_before_parent_release() {
    let (ir, vm) = images(PLAN);
    let mut body = ir["functions"][16]["body"].clone();
    body.as_array_mut().unwrap().swap(2, 3);
    reject_edits(
        &ir,
        &[
            (
                "/functions/9/body/1/op/bind/value/op/string",
                json!("other"),
            ),
            (
                "/functions/9/body/3/op/bind/value/op/allocate/length/op/i64",
                json!(1),
            ),
            ("/functions/16/body", body),
        ],
    );
    let mut steps = vm["functions"][16]["body"]["instructions"].clone();
    steps.as_array_mut().unwrap()[5..9].rotate_left(2);
    reject_edits(
        &vm,
        &[
            ("/functions/9/body/instructions/2/op/string", json!("other")),
            ("/functions/9/body/instructions/6/op/i64", json!(1)),
            ("/functions/16/body/instructions", steps),
        ],
    );
}

#[test]
fn every_copy_branch_must_test_and_replace_the_same_value() {
    let (ir, vm) = images(COPY);
    let copy = &ir["entry"]["top_level"][1][4]["bind"]["value"][4]["call"]["id"];
    let body = format!("/functions/{copy}/body");
    let slot = ir.pointer(&format!("{body}/2/4/bind/declaration")).unwrap();
    let alias = json!({"read":{"id":slot["id"],"name":slot["name"],"ty":slot["ty"]}});
    let arm = format!("{body}/4/4/if");
    let assign = format!("{arm}/then_body/0/4/assign");
    let fields = format!("{assign}/value/4/construct/fields");
    reject_edits(
        &ir,
        &[
            (
                &format!("{arm}/condition/4/binary/operands/1/4/i64"),
                json!(0),
            ),
            (&format!("{arm}/then_body"), json!([])),
            (&format!("{fields}/0/value/4/field/base/4"), alias.clone()),
            (&format!("{fields}/1/value/4/field/base/4"), alias),
            (&format!("{fields}/1/generated"), json!(false)),
        ],
    );

    let steps = format!("{body}/instructions");
    // The loop at 33 must finish at the first field (58). Tag 1 starts
    // at 63. Neither the loop nor the test may skip part of a write.
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/8/2/i64"), json!(1)),
            (&format!("{steps}/65/2/i64"), json!(0)),
            (&format!("{steps}/10/2/jump_if_false"), json!(74)),
            (&format!("{steps}/33/2/for"), json!(63)),
            (&format!("{steps}/11/2/load"), json!(3)),
            (&format!("{steps}/70/2/load"), json!(3)),
            (&format!("{steps}/72/2/construct/fields/1"), json!(1)),
            (&format!("{steps}/73/2/assign"), json!(2)),
        ],
    );
}

#[test]
fn enum_array_images_check_version_columns_and_origins() {
    let (ir, vm) = images(COPY);
    assert_eq!(ir["format_version"], 41);
    assert_eq!(vm["vm_format_version"], 35);
    reject_edits(&ir, &[("/format_version", json!(40))]);
    let first = &vm["entry"]["instructions"][0];
    let o = &first[0];
    let named = json!({"origin":[o[0],{"file":o[1],"start":o[2],"end":o[3]}],"op":first[2]});
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(34)),
            ("/instruction_fields", json!("origin,op")),
            ("/entry/instructions/0", named),
            ("/entry/instructions/0", json!([o, null, first[2], 0])),
            ("/entry/instructions/0/0/1", json!(99)),
            ("/entry/instructions/0/0/2", json!(99999)),
        ],
    );
}
