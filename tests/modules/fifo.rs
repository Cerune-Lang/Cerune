use cerune_lang::compile_to_ir;
use std::fmt::Write;

fn check(source: &str, array_bytes: u64, expected: &str) {
    let mut ir = compile_to_ir(source).unwrap();
    ir.array_heap_limit = array_bytes;
    super::check_output(&ir, expected);
}

#[test]
fn every_cursor_through_eight_slots_matches_modulo_arithmetic() {
    let source = r#"import "std:collections::fifo" as fifo;
        slots: [u8; 9] = [99, 0, 0, 0, 0, 0, 0, 0, 0];
        for (mut n: i64 = 0; n <= 8; n = n + 1) {
            initial: = fifo::start(borrow slots[1..1 + n]);
            print((initial.head, initial.len, initial.capacity));
            heads: = if n == 0 { 1 } else { n };
            for (mut h: i64 = 0; h < heads; h = h + 1) {
                for (mut k: i64 = 0; k <= n; k = k + 1) {
                    c: = fifo::Cursor { head: h, len: k, capacity: n };
                    print(fifo::plan_push(borrow slots[1..1 + n], c));
                    print(fifo::plan_pop(borrow slots[1..1 + n], c));
                }
            }
        }"#;
    let mut expected = String::new();
    for n in 0usize..=8 {
        writeln!(expected, "(0, 0, {n})").unwrap();
        let ready = |index: usize, head: usize, len: usize| {
            let next = format!("{{head: {head}, len: {len}, capacity: {n}}}");
            format!("Ready{{index: {index}, next: {next}}}\n")
        };
        for head in 0..n.max(1) {
            for len in 0..=n {
                if len == n {
                    expected.push_str("Full{}\n");
                } else {
                    expected.push_str(&ready((head + len) % n, head, len + 1));
                }
                if len == 0 {
                    expected.push_str("Empty{}\n");
                } else {
                    expected.push_str(&ready(head, (head + 1) % n, len - 1));
                }
            }
        }
    }
    check(source, 0, &expected);
}

#[test]
fn invalid_positions_and_changed_lengths_reject_both_plans() {
    let source = r#"import "std:collections::fifo" as fifo;
        fn plans(borrow a: [i64], c: fifo::Cursor) -> void {
            print(fifo::plan_push(borrow a, c));
            print(fifo::plan_pop(borrow a, c));
        }
        mut a: [i64] = array_copy([7, 8]);
        plans(borrow a, fifo::Cursor { head: -1, len: 0, capacity: 2 });
        plans(borrow a, fifo::Cursor { head: 2, len: 2, capacity: 2 });
        plans(borrow a, fifo::Cursor { head: 0, len: -1, capacity: 2 });
        plans(borrow a, fifo::Cursor { head: 0, len: 3, capacity: 2 });
        plans(borrow a[1..1], fifo::Cursor { head: 1, len: 0, capacity: 0 });
        old: = fifo::start(borrow a);
        array_reserve(a, 3);
        print(fifo::start(borrow a) == old);
        print(array_try_push(a, 9));
        plans(borrow a, old);
        plans(borrow a[1..2], old);"#;
    let invalid = "Invalid{}\nInvalid{}\n";
    let expected = format!("{}true\ntrue\n{invalid}{invalid}", invalid.repeat(5));
    check(source, 3 * 8, &expected);
}

#[test]
fn retry_after_failed_preparation_and_full_queue_keeps_duplicates_in_order() {
    let source = r#"import "std:collections::fifo" as fifo;
        import "std:runtime" as rt;
        mut slots: [i64] = array_copy([99, 0, 0, 77]);
        mut c: = fifo::start(borrow slots[1..3]);
        commands: = [2, 0, 2, 1, -1, 1, -1, -1, -1];
        for (d: i64 in borrow commands) {
            if d < 0 {
                match fifo::plan_pop(borrow slots[1..3], c) {
                    fifo::Pop::Ready { index: i, next: after } => {
                        value: = slots[1 + i];
                        c = after;
                        print(value);
                    },
                    fifo::Pop::Empty {} => { print("empty"); },
                    fifo::Pop::Invalid {} => { print("invalid"); },
                }
            } else {
                match fifo::plan_push(borrow slots[1..3], c) {
                    fifo::Push::Ready { index: j, next: next_state } => {
                        match rt::attempt::<i64>(14 / d) {
                            rt::result::Result::<i64, rt::Stop>::Err { error: e } => {
                                print(e.code);
                                print(slots);
                                print(c.len);
                            },
                            rt::result::Result::<i64, rt::Stop>::Ok { value: item } => {
                                slots[1 + j] = item;
                                c = next_state;
                            },
                        }
                    },
                    fifo::Push::Full {} => { print("full"); },
                    fifo::Push::Invalid {} => { print("invalid"); },
                }
            }
        }
        print((slots[0], slots[3]));"#;
    // 元の配列の4要素だけで、2枠の再利用と前後の値を確認する。
    check(
        source,
        4 * 8,
        "division-by-zero\n[99, 7, 0, 77]\n1\nfull\n7\n7\n14\nempty\n(99, 77)\n",
    );
}
