use super::{check_output, route_checks::check_saved};
use cerune_lang::{compile_to_ir, modules};
use std::fmt::Write;

#[test]
fn reachability_and_arena_examples_use_the_edges_of_for_sum_mir() {
    let hir = compile_to_ir(include_str!("../../examples/for_sum.ceru")).unwrap();
    let main = cerune_lang::mir::lower(&hir).unwrap().main;
    assert_eq!(main.entry.0, 0);
    let edges: Vec<_> = main
        .blocks
        .iter()
        .map(|block| {
            let mut targets = [-1i64; 2];
            for (i, id) in block.terminator.kind.successors().iter().enumerate() {
                targets[i] = i64::try_from(id.0).unwrap();
            }
            targets
        })
        .collect();
    // Include the unreachable block's edge in both inputs.
    let args =
        cerune_lang::runtime::arguments::Arguments::capture(&[b"ids"], Default::default()).unwrap();
    for example in [
        include_str!("../../examples/reachable_blocks.ceru"),
        include_str!("../../experiments/timing/arena_blocks.ceru"),
    ] {
        let source = example.replacen(
            "size: = array_len(targets);",
            "print(targets); size: = array_len(targets);",
            1,
        );
        let program = cerune_lang::compile_to_bytecode(&source).unwrap();
        let output = cerune_lang::vm::run_with_arguments(&program, &args).unwrap();
        assert_eq!(output.lines().next().unwrap(), format!("{edges:?}"));
    }
}

#[test]
fn word_count_rounds_up_through_the_largest_i64() {
    let sizes = [
        i64::MIN,
        -1,
        0,
        1,
        63,
        64,
        65,
        127,
        128,
        129,
        i64::MAX - 63,
        i64::MAX - 62,
        i64::MAX,
    ];
    let source = format!(
        r#"import "std:collections::bitset" as bits;
        for (size: i64 in {sizes:?}) {{ print(bits::word_count(size)); }}"#
    );
    let mut expected = String::new();
    for size in sizes {
        if let Ok(n) = u64::try_from(size) {
            writeln!(expected, "Some{{value: {}}}", n.div_ceil(64)).unwrap();
        } else {
            expected.push_str("None{}\n");
        }
    }
    check_output(&compile_to_ir(&source).unwrap(), &expected);
}

#[test]
fn membership_and_both_edits_match_rust_masks_on_borrowed_words() {
    let mut source = String::from(
        r#"import "std:collections::bitset" as bits;
        fn probe(borrow words: [u64], size: i64, bit: i64) -> void {
            print(bits::contains(borrow words, size, bit));
            print(bits::plan_insert(borrow words, size, bit));
            print(bits::plan_remove(borrow words, size, bit));
        }
        for (mut n: i64 = 0; n < 8; n = n + 1) {
            one: [u64; 1] = [u64(n)];
            for (mut b: i64 = 0; b < 3; b = b + 1) { probe(borrow one, 3, b); }
        }
        data: [u64; 5] = [91, 9223372036854775809, 6148914691236517205, 18446744073709551614, 92];
        probe(borrow data[1..2], 64, 63);
        for (mut b: i64 = 0; b < 129; b = b + 1) { probe(borrow data[1..4], 129, b); }
        "#,
    );
    let mut expected = String::new();
    let mut probe = |words: &[u64], bit: usize| {
        let index = bit / 64;
        let word = words[index];
        let mask = 1u64 << (bit % 64);
        writeln!(expected, "Some{{value: {}}}", word & mask != 0).unwrap();
        for value in [word | mask, word & !mask] {
            let changed = value != word;
            writeln!(
                expected,
                "Ready{{index: {index}, value: {value}, changed: {changed}}}"
            )
            .unwrap();
        }
    };
    for n in 0..8 {
        for bit in 0..3 {
            probe(&[n], bit);
        }
    }
    let words = [(1u64 << 63) | 1, 0x5555_5555_5555_5555, u64::MAX - 1];
    probe(&words[..1], 63);
    for bit in 0..129 {
        probe(&words, bit);
    }

    // 語数の過不足は、指定したビットが先頭の語に収まる場合にも検出する。
    for (count, size, bit) in [
        (0, 0, 0),
        (0, 1, 0),
        (1, -1, 0),
        (1, 65, 0),
        (3, 65, 0),
        (2, 65, -1),
        (2, 65, 65),
        (1, 64, 64),
        (1, i64::MAX, 0),
        (1, 64, i64::MIN),
        (1, 64, i64::MAX),
    ] {
        writeln!(
            source,
            "probe(borrow data[1..{}], {size}, {bit});",
            count + 1
        )
        .unwrap();
        expected.push_str("None{}\nInvalid{}\nInvalid{}\n");
    }
    let mut ir = compile_to_ir(&source).unwrap();
    ir.array_heap_limit = 0;
    check_output(&ir, &expected);
}

#[test]
fn applying_edits_preserves_padding_and_the_saved_copy() {
    let source = r#"import "std:collections::bitset" as bits;
        fn main() -> void {
            mut data: [u64] = array_copy([91u64, 0u64, 18446744073709551614u64, 92u64]);
            saved: = data;
            edits: = [(true, 63), (true, 64), (true, 64), (false, 64), (false, 64)];
            for (edit: infer in borrow edits) {
                (insert, bit): = edit;
                plan: = if insert {
                    bits::plan_insert(borrow data[1..3], 65, bit)
                } else {
                    bits::plan_remove(borrow data[1..3], 65, bit)
                };
                bits::Edit::Ready { index: i, value: word, changed: changed } = plan else { return; };
                data[1 + i] = word;
                print((i, changed, bits::contains(borrow data[1..3], 65, bit)));
            }
            print(data);
            print(saved);
        }"#;
    check_saved(
        &modules::from_source(source).unwrap(),
        concat!(
            "(0, true, Some{value: true})\n(1, true, Some{value: true})\n",
            "(1, false, Some{value: true})\n(1, true, Some{value: false})\n",
            "(1, false, Some{value: false})\n",
            "[91, 9223372036854775808, 18446744073709551614, 92]\n",
            "[91, 0, 18446744073709551614, 92]\n",
        ),
        8,
    );
}
