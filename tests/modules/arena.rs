use super::{check_output, route_checks::check_saved};
use cerune_lang::{compile_to_ir, modules};

#[test]
fn ids_use_the_current_slice_even_when_another_array_supplied_the_id() {
    let source = r#"import "std:collections::arena" as arena;
        import "std:option" as opt;
        fn probe(borrow rows: [i64], n: i64) -> void {
            id: = arena::Id::<i64> { index: n };
            print((arena::id_at(borrow rows, n), arena::contains(borrow rows, id), arena::get(borrow rows, id)));
        }
        fn main() -> void {
            rows: [i64; 4] = [91, 10, 20, 92];
            other: [i64; 2] = [30, 40];
            print((arena::next_id(borrow rows[1..1]).index, arena::next_id(borrow rows[1..3]).index));
            probe(borrow rows[1..1], 0);
            for (n: i64 in [-9223372036854775808, -1, 2, 9223372036854775807]) {
                probe(borrow rows[1..3], n);
            }
            probe(borrow rows[1..3], 0);
            opt::Option::<arena::Id<i64>>::Some { value: second } = arena::id_at(borrow rows[1..3], 1) else { return; };
            print(arena::get(borrow rows[1..3], second));
            print(arena::get(borrow other, second));
        }"#;
    let mut ir = compile_to_ir(source).unwrap();
    ir.array_heap_limit = 0;
    let invalid = "(None{}, false, None{})\n".repeat(5);
    let valid = "(Some{value: {index: 0}}, true, Some{value: 10})\n";
    check_output(
        &ir,
        &format!("(0, 2)\n{invalid}{valid}Some{{value: 20}}\nSome{{value: 40}}\n"),
    );
}

#[test]
fn a_self_reference_survives_reservation_and_a_failed_append() {
    let source = r#"import "std:collections::arena" as arena;
        import "std:option" as opt;
        type Node { value: i64, parent: arena::Id<Node> }
        fn main() -> void {
            mut nodes: [Node] = array_empty::<Node>();
            array_reserve(nodes, 1);
            root: = arena::next_id(borrow nodes);
            print(arena::contains(borrow nodes, root));
            if !array_try_push(nodes, Node { value: 7, parent: root }) { return; }
            child: = arena::next_id(borrow nodes);
            row: = Node { value: 9, parent: root };
            print(array_try_push(nodes, row));
            print(arena::get(borrow nodes, child));
            array_reserve(nodes, 2);
            print((arena::next_id(borrow nodes) == child, arena::contains(borrow nodes, child)));
            if !array_try_push(nodes, row) { return; }
            opt::Option::<Node>::Some { value: added } = arena::get(borrow nodes, child) else { return; };
            print((child.index, added.value, arena::contains(borrow nodes, child)));
            print(arena::get(borrow nodes, added.parent));
        }"#;
    check_saved(
        &modules::from_source(source).unwrap(),
        "false\nfalse\nNone{}\n(true, false)\n(1, 9, true)\nSome{value: {value: 7, parent: {index: 0}}}\n",
        8,
    );
}

#[test]
fn a_traversal_depth_cannot_replace_a_file_id_in_the_pending_stack() {
    let source = r#"import "std:collections::arena" as arena;
        type File { name: string }
        entry: = arena::Id::<File> { index: 0 };
        mut stack: = [entry, entry];
        depth: = 1;
        stack[depth] = depth;"#;
    let error = compile_to_ir(source).unwrap_err();
    assert!(
        error
            .message()
            .contains("type mismatch for assignment to `stack`")
    );
    let span = error.primary_span().unwrap();
    assert_eq!(span.start(), source.rfind("depth").unwrap());
    assert_eq!(&source[span.start()..span.end()], "depth");
}

#[test]
fn an_id_for_a_different_record_is_rejected_at_the_argument() {
    let base = r#"import "std:collections::arena" as arena;
        type Block { number: i64 }
        type Value { number: i64 }
        blocks: = [Block { number: 0 }];
        wrong: = arena::Id::<Value> { index: 0 };"#;
    for op in ["get", "contains"] {
        let source = format!("{base}\nprint(arena::{op}(borrow blocks, wrong));");
        let err = compile_to_ir(&source).unwrap_err();
        assert!(
            err.message().contains("conflicting arguments for T"),
            "{err:?}"
        );
        let span = err.primary_span().unwrap();
        assert_eq!(&source[span.start()..span.end()], "wrong", "{op}");
    }
}
