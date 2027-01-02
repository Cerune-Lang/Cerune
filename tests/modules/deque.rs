use cerune_lang::compile_to_ir;
use std::fmt::Write;

fn check_without_array_heap(source: &str, expected: &str) {
    let mut ir = compile_to_ir(source).unwrap();
    ir.array_heap_limit = 0;
    super::check_output(&ir, expected);
}

#[test]
fn both_ends_match_the_occupied_and_free_slots_for_every_small_cursor() {
    let source = r#"import "std:collections::deque" as deque;
        slots: [u8; 6] = [99, 0, 0, 0, 0, 0];
        for (mut n: i64 = 0; n <= 5; n = n + 1) {
            print(deque::start(borrow slots[1..1 + n]));
            heads: = if n == 0 { 1 } else { n };
            for (mut h: i64 = 0; h < heads; h = h + 1) {
                for (mut k: i64 = 0; k <= n; k = k + 1) {
                    c: = deque::Cursor { head: h, len: k, capacity: n };
                    print(deque::plan_push_front(borrow slots[1..1 + n], c));
                    print(deque::plan_push_back(borrow slots[1..1 + n], c));
                    print(deque::plan_pop_front(borrow slots[1..1 + n], c));
                    print(deque::plan_pop_back(borrow slots[1..1 + n], c));
                }
            }
        }"#;
    let mut expected = String::new();
    for n in 0usize..=5 {
        writeln!(expected, "{{head: 0, len: 0, capacity: {n}}}").unwrap();
        let ready = |index: usize, head: usize, len: usize| {
            let next = format!("{{head: {head}, len: {len}, capacity: {n}}}");
            format!("Ready{{index: {index}, next: {next}}}\n")
        };
        for head in 0..n.max(1) {
            // 先頭から枠番号を並べると、空き枠の末尾が先頭への追加先になる。
            let mut order = (0..n).collect::<Vec<_>>();
            order.rotate_left(head);
            for len in 0..=n {
                let (used, free) = order.split_at(len);
                if let Some(&front) = free.last() {
                    expected.push_str(&ready(front, front, len + 1));
                    expected.push_str(&ready(free[0], head, len + 1));
                } else {
                    expected.push_str("Full{}\nFull{}\n");
                }
                if let Some(&back) = used.last() {
                    let next_head = order.get(1).copied().unwrap_or(head);
                    expected.push_str(&ready(used[0], next_head, len - 1));
                    expected.push_str(&ready(back, head, len - 1));
                } else {
                    expected.push_str("Empty{}\nEmpty{}\n");
                }
            }
        }
    }
    check_without_array_heap(source, &expected);
}

#[test]
fn invalid_cursors_take_priority_over_full_and_empty_at_both_ends() {
    let source = r#"import "std:collections::deque" as deque;
        fn plans(borrow a: [i64], c: deque::Cursor) -> void {
            print((deque::plan_push_front(borrow a, c), deque::plan_push_back(borrow a, c),
                   deque::plan_pop_front(borrow a, c), deque::plan_pop_back(borrow a, c)));
        }
        mut a: [i64] = array_copy([7, 8]);
        old: = deque::start(borrow a);
        plans(borrow a, deque::Cursor { ..old, head: -1 });
        plans(borrow a, deque::Cursor { ..old, head: 2, len: 2 });
        plans(borrow a, deque::Cursor { ..old, len: -1 });
        plans(borrow a, deque::Cursor { ..old, head: 1, len: 9223372036854775807 });
        plans(borrow a[0..0], deque::Cursor { head: 1, len: 0, capacity: 0 });
        plans(borrow a[0..1], old);
        array_reserve(a, 3);
        print(deque::plan_push_front(borrow a, old));
        print(array_try_push(a, 9));
        plans(borrow a, old);
        print(a);
        print(old);"#;
    let invalid = "(Invalid{}, Invalid{}, Invalid{}, Invalid{})\n";
    let expected = format!(
        "{}Ready{{index: 1, next: {{head: 1, len: 1, capacity: 2}}}}\ntrue\n{invalid}[7, 8, 9]\n{{head: 0, len: 0, capacity: 2}}\n",
        invalid.repeat(6)
    );
    super::check_output(&compile_to_ir(source).unwrap(), &expected);
}

#[test]
fn fifo_and_deque_share_plans_while_a_saved_copy_keeps_its_slots_and_cursor() {
    let source = r#"import "std:collections::deque" as deque;
        import "std:collections::fifo" as fifo;
        fn main() -> void {
            mut slots: [i64; 4] = [91, 0, 0, 92];
            mut c: fifo::Cursor = deque::start(borrow slots[1..3]);
            first: fifo::Push = deque::plan_push_front(borrow slots[1..3], c);
            deque::Push::Ready { index: i, next: one } = first else { return; };
            slots[1 + i] = 7;
            c = one;
            second: deque::Push = fifo::plan_push(borrow slots[1..3], c);
            fifo::Push::Ready { index: j, next: two } = second else { return; };
            slots[1 + j] = 7;
            c = two;
            saved_slots: = slots;
            saved: deque::Cursor = c;
            print(deque::plan_push_front(borrow slots[1..3], c));
            print(deque::plan_push_back(borrow slots[1..3], c));
            print((slots, c));

            last: fifo::Pop = deque::plan_pop_back(borrow slots[1..3], c);
            deque::Pop::Ready { index: k, next: rest } = last else { return; };
            print(slots[1 + k]);
            c = rest;
            deque::Push::Ready { index: m, next: full } =
                deque::plan_push_front(borrow slots[1..3], c) else { return; };
            slots[1 + m] = 9;
            c = full;
            front: deque::Pop = fifo::plan_pop(borrow slots[1..3], c);
            fifo::Pop::Ready { index: p, next: tail } = front else { return; };
            print(slots[1 + p]);
            print((slots, tail));
            print((saved_slots, saved));
            print(deque::plan_pop_front(borrow saved_slots[1..3], saved));
        }"#;
    check_without_array_heap(
        source,
        concat!(
            "Full{}\nFull{}\n([91, 7, 7, 92], {head: 1, len: 2, capacity: 2})\n",
            "7\n9\n([91, 9, 7, 92], {head: 1, len: 1, capacity: 2})\n",
            "([91, 7, 7, 92], {head: 1, len: 2, capacity: 2})\n",
            "Ready{index: 1, next: {head: 0, len: 1, capacity: 2}}\n",
        ),
    );
}
