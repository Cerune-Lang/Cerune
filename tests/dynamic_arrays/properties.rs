use std::fmt::Write;

#[test]
fn copy_updates_at_every_position() {
    let input = [-7, 0, 12, -7];
    let cases =
        (1..=input.len()).flat_map(|len| (0..len).map(move |at| (input[..len].to_vec(), at)));
    check(cases, None);
}

#[test]
#[ignore = "additional cases, replay with CERUNE_TEST_ARRAY_SEED"]
fn seeded_copy_updates() {
    let seed = std::env::var_os("CERUNE_TEST_ARRAY_SEED").map_or(755, |raw| {
        raw.to_string_lossy()
            .parse::<u64>()
            .expect("CERUNE_TEST_ARRAY_SEED must be an unsigned decimal integer")
    });
    let numbers = 0..32;
    let selected = std::env::var_os("CERUNE_TEST_ARRAY_CASE").map(|raw| {
        raw.to_string_lossy()
            .parse::<usize>()
            .ok()
            .filter(|id| numbers.contains(id))
            .unwrap_or_else(|| panic!("CERUNE_TEST_ARRAY_CASE must be 0..=31, got {raw:?}"))
    });
    eprintln!("CERUNE_TEST_ARRAY_SEED={seed}");
    eprintln!(
        "cargo test --locked --test dynamic_arrays properties::seeded_copy_updates -- --ignored --exact --nocapture"
    );

    let mut state = seed;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as u32
    };
    let cases = numbers.map(|_| {
        let len = (next() % 8 + 1) as usize;
        let at = next() as usize % len;
        let input = (0..len).map(|_| i64::from(next() as i32)).collect();
        (input, at)
    });
    check(cases, selected);
}

fn check(cases: impl IntoIterator<Item = (Vec<i64>, usize)>, selected: Option<usize>) {
    // 各経路が一度のコンパイルで全例を実行できるように、呼び出しを並べます。
    let mut source = String::from(
        r#"fn update(input: [i64], at: i64, replacement: i64) -> void {
    mut values: [i64] = input;
    saved: [i64] = values;
    values[at] = replacement;
    print(values);
    print(saved);
}
"#,
    );
    let mut expected = String::new();
    // 乱数を同じ順で消費するため、指定された番号の手前まで入力を生成します。
    for (number, (saved, at)) in cases.into_iter().enumerate() {
        if selected.is_some_and(|id| id != number) {
            continue;
        }
        // ビットを反転すると必ず元と異なる値になり、コピー先への書き込みを検出できます。
        let mut updated = saved.clone();
        updated[at] = !saved[at];
        writeln!(
            source,
            "update(array_copy({saved:?}), {at}, {}); // {number}",
            updated[at]
        )
        .unwrap();
        writeln!(expected, "{updated:?}\n{saved:?}").unwrap();
        if selected.is_some() {
            eprintln!("CERUNE_TEST_ARRAY_CASE={number}\n{source}");
            break;
        }
    }
    super::success(&source, &expected);
}
