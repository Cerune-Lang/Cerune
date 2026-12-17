// VMと各生成経路で照合する、理由が既知の失敗例です。
pub const FAILURES: &[(&str, &str)] = &[
    (AGGREGATE_FAILURES[0].0, AGGREGATE_FAILURES[0].1),
    (AGGREGATE_FAILURES[1].0, AGGREGATE_FAILURES[1].1),
    (AGGREGATE_FAILURES[2].0, AGGREGATE_FAILURES[2].1),
    (AGGREGATE_FAILURES[3].0, AGGREGATE_FAILURES[3].1),
    (
        "enum E { Value { n: i64 }, Empty } x: E = E::Value { n: 1 / 0 };",
        "division-by-zero",
    ),
    (
        "enum E { Value { n: i64 }, Empty } fn make() -> E { return E::Value { n: 1 / 0 }; } match make() { E::Value { n: n } => { print(n); }, E::Empty {} => {} }",
        "division-by-zero",
    ),
    (
        "enum E { Value { n: i64 }, Empty } x: E = E::Value { n: 0 }; match x { E::Value { n: n } => { print(1 / n); }, E::Empty {} => {} }",
        "division-by-zero",
    ),
    ("print(9223372036854775807 + 1);", "integer-overflow"),
    ("print(-(-9223372036854775808));", "integer-overflow"),
    ("print(127i8 + 1);", "integer-overflow"),
    ("print(0u8 - 1);", "integer-overflow"),
    ("print(18446744073709551615u64 + 1);", "integer-overflow"),
    ("print(0u64 - 1);", "integer-overflow"),
    ("print(18446744073709551615u64 * 2);", "integer-overflow"),
    ("print(1 / 0);", "division-by-zero"),
    ("print(1u64 / 0);", "division-by-zero"),
    ("print(-9223372036854775808 / -1);", "division-overflow"),
    ("print(-128i8 / -1);", "division-overflow"),
    ("print(1 % 0);", "remainder-by-zero"),
    ("print(1u64 % 0);", "remainder-by-zero"),
    ("print(1 << -1);", "invalid-shift-count"),
    ("print(0u8 >> 8);", "invalid-shift-count"),
    ("print(0u64 << 64);", "invalid-shift-count"),
    (
        "print(0u64 >> 18446744073709551615u64);",
        "invalid-shift-count",
    ),
    ("print(64i8 << 1);", "integer-overflow"),
    ("print(9223372036854775808u64 << 1);", "integer-overflow"),
    (r#"print("A"[-1]);"#, "integer-conversion-out-of-range"),
    (r#"print("桜"[3]);"#, "integer-conversion-out-of-range"),
    ("print(i8(128));", "integer-conversion-out-of-range"),
    ("print(u64(-1));", "integer-conversion-out-of-range"),
    (
        "print(i64(9223372036854775808u64));",
        "integer-conversion-out-of-range",
    ),
    ("print(f64(9223372036854775807));", "conversion-inexact"),
    ("print(f32(16777217));", "conversion-inexact"),
    ("print(f64(18446744073709551615u64));", "conversion-inexact"),
    ("print(f32(18446744073709551615u64));", "conversion-inexact"),
    ("print(i64(1.5));", "conversion-inexact"),
    ("print(u64(1.5));", "conversion-inexact"),
    ("print(i8(128.0));", "conversion-out-of-range"),
    ("print(u64(-1.0));", "conversion-out-of-range"),
    (
        "print(u64(18446744073709551616.0));",
        "conversion-out-of-range",
    ),
    ("print(i64(0.0 / 0.0));", "conversion-not-finite"),
    ("print(i64(1.0 / 0.0));", "conversion-not-finite"),
    ("print(i64(-1.0 / 0.0));", "conversion-not-finite"),
    ("print(u64(0.0 / 0.0));", "conversion-not-finite"),
    ("print(u64(1.0 / 0.0));", "conversion-not-finite"),
    ("print(u64(-1.0 / 0.0));", "conversion-not-finite"),
    ("print(i64(-0.0));", "conversion-negative-zero"),
    ("print(u64(-0.0));", "conversion-negative-zero"),
    ("print(f32(0.0 / 0.0));", "conversion-nan"),
    ("x: f32 = 0.0 / 0.0; print(f64(x));", "conversion-nan"),
    ("print(f32(0.1));", "conversion-inexact"),
    // f32へ丸めると最大有限値になる場合でも、元の値は範囲外です。
    (
        "print(f32(3.402823466385289e38));",
        "conversion-out-of-range",
    ),
    (
        "print(f32(-3.402823466385289e38));",
        "conversion-out-of-range",
    ),
    (
        "a: [i64; 1] = [1]; print(a[1]);",
        "array-index-out-of-bounds",
    ),
    (
        "a: [[i64; 1]; 1] = [[1]]; print(a[-1][0]);",
        "array-index-out-of-bounds",
    ),
    (
        "fn value() -> i64 { print(999); return 1; } mut a: [[i64; 1]; 1] = [[1]]; a[0][1] = value();",
        "array-index-out-of-bounds",
    ),
    (
        "fn fail() -> i64 { return 1 / 0; } fn outer() -> i64 { return fail(); } print(outer());",
        "division-by-zero",
    ),
    (
        "type P { marker: bool, value: i64 = 1 / 0, } p: P = P { marker: true, };",
        "division-by-zero",
    ),
    (
        "const ZERO: i64 = 0; value: i64 = 1 / ZERO;",
        "division-by-zero",
    ),
    (
        "const ZERO: f64 = -0.0; value: i64 = i64(ZERO);",
        "conversion-negative-zero",
    ),
    (
        "const DATA: [i64; 1] = [7]; value: i64 = DATA[1];",
        "array-index-out-of-bounds",
    ),
    (ROUNDING_FAILURES[0].0, ROUNDING_FAILURES[0].1),
    (ROUNDING_FAILURES[1].0, ROUNDING_FAILURES[1].1),
    (ROUNDING_FAILURES[2].0, ROUNDING_FAILURES[2].1),
    (ROUNDING_FAILURES[3].0, ROUNDING_FAILURES[3].1),
    (ROUNDING_FAILURES[4].0, ROUNDING_FAILURES[4].1),
    (ROUNDING_FAILURES[5].0, ROUNDING_FAILURES[5].1),
    (ROUNDING_FAILURES[6].0, ROUNDING_FAILURES[6].1),
    (ROUNDING_FAILURES[7].0, ROUNDING_FAILURES[7].1),
    (ROUNDING_FAILURES[8].0, ROUNDING_FAILURES[8].1),
    (ROUNDING_FAILURES[9].0, ROUNDING_FAILURES[9].1),
    (ROUNDING_FAILURES[10].0, ROUNDING_FAILURES[10].1),
    (ROUNDING_FAILURES[11].0, ROUNDING_FAILURES[11].1),
    (ROUNDING_FAILURES[12].0, ROUNDING_FAILURES[12].1),
    (ROUNDING_FAILURES[13].0, ROUNDING_FAILURES[13].1),
    (ROUNDING_FAILURES[14].0, ROUNDING_FAILURES[14].1),
    (ROUNDING_FAILURES[15].0, ROUNDING_FAILURES[15].1),
    (ROUNDING_FAILURES[16].0, ROUNDING_FAILURES[16].1),
    (ROUNDING_FAILURES[17].0, ROUNDING_FAILURES[17].1),
    (ROUNDING_FAILURES[18].0, ROUNDING_FAILURES[18].1),
    (ROUNDING_FAILURES[19].0, ROUNDING_FAILURES[19].1),
    (TRUNCATION_FAILURES[0].0, TRUNCATION_FAILURES[0].1),
    (TRUNCATION_FAILURES[1].0, TRUNCATION_FAILURES[1].1),
    (TRUNCATION_FAILURES[2].0, TRUNCATION_FAILURES[2].1),
    (TRUNCATION_FAILURES[3].0, TRUNCATION_FAILURES[3].1),
    (TRUNCATION_FAILURES[4].0, TRUNCATION_FAILURES[4].1),
    (TRUNCATION_FAILURES[5].0, TRUNCATION_FAILURES[5].1),
    (TRUNCATION_FAILURES[6].0, TRUNCATION_FAILURES[6].1),
    (TRUNCATION_FAILURES[7].0, TRUNCATION_FAILURES[7].1),
    (TRUNCATION_FAILURES[8].0, TRUNCATION_FAILURES[8].1),
    (TRUNCATION_FAILURES[9].0, TRUNCATION_FAILURES[9].1),
    (GENERIC_FAILURES[0].0, GENERIC_FAILURES[0].1),
    (GENERIC_FAILURES[1].0, GENERIC_FAILURES[1].1),
    (GENERIC_FAILURES[2].0, GENERIC_FAILURES[2].1),
    (CONSTANT_LENGTH_FAILURES[0].0, CONSTANT_LENGTH_FAILURES[0].1),
    (ITERATION_FAILURES[0].0, ITERATION_FAILURES[0].1),
    (ITERATION_FAILURES[1].0, ITERATION_FAILURES[1].1),
    (ITERATION_FAILURES[2].0, ITERATION_FAILURES[2].1),
    (ARRAY_LENGTH_FAILURES[0].0, ARRAY_LENGTH_FAILURES[0].1),
    (ARRAY_LENGTH_FAILURES[1].0, ARRAY_LENGTH_FAILURES[1].1),
    (ARRAY_LENGTH_FAILURES[2].0, ARRAY_LENGTH_FAILURES[2].1),
    (UPDATE_FAILURES[0].0, UPDATE_FAILURES[0].1),
    (UPDATE_FAILURES[1].0, UPDATE_FAILURES[1].1),
    (UPDATE_FAILURES[2].0, UPDATE_FAILURES[2].1),
    (UPDATE_FAILURES[3].0, UPDATE_FAILURES[3].1),
    // 右辺で上下の限界を1だけ超える。直後の print は実行されない。
    (
        "mut n: i64 = 9223372036854775807; n = n + 1; print(n);",
        "integer-overflow",
    ),
    (
        "mut n: i64 = -9223372036854775808; n = n + (-1); print(n);",
        "integer-overflow",
    ),
    (
        "mut n: i64 = 9223372036854775807; n = n - (-1); print(n);",
        "integer-overflow",
    ),
    (
        "mut n: i64 = -9223372036854775808; n = n - 1; print(n);",
        "integer-overflow",
    ),
    // 2倍すると上限を1、または下限を2だけ超える。
    (
        "mut n: i64 = 4611686018427387904; n = n * 2; print(n);",
        "integer-overflow",
    ),
    (
        "mut n: i64 = -4611686018427387905; n = n * 2; print(n);",
        "integer-overflow",
    ),
];

// source、停止理由、停止前の出力、失敗する式を固定します。
pub const UPDATE_FAILURES: &[(&str, &str, &str, &str)] = &[
    (
        r#"type P { x: i64, }
        fn base() -> P { print("base"); return P { x: 1 / 0 }; }
        fn later() -> i64 { print("later"); return 2; }
        p: P = P { ..base(), x: later() };"#,
        "division-by-zero",
        "base\n",
        "1 / 0",
    ),
    (
        r#"type P { x: i64, y: i64, }
        fn base() -> P { print("base"); return P { x: 0, y: 0 }; }
        fn field() -> i64 { print("field"); return 1 / 0; }
        fn later() -> i64 { print("later"); return 2; }
        p: P = P { ..base(), y: field(), x: later() };"#,
        "division-by-zero",
        "base\nfield\n",
        "1 / 0",
    ),
    (
        r#"type P { x: i64, }
        fn base() -> P { print("base"); return P { x: 0 }; }
        mut a: [P; 1] = [P { x: 0 }];
        a[1] = P { ..base(), x: 1 / 0 };"#,
        "array-index-out-of-bounds",
        "",
        "[1]",
    ),
    (
        r#"type P { x: i64, }
        fn later() -> i64 { print("later"); return 2; }
        p: P = P { ..[P { x: 0 }][1], x: later() };"#,
        "array-index-out-of-bounds",
        "",
        "[P { x: 0 }][1]",
    ),
];

// 停止理由だけでなく、先行出力と元の失敗式も固定します。
pub const ARRAY_LENGTH_FAILURES: &[(&str, &str, &str, &str)] = &[
    (
        r#"print("before"); print(array_len([1 / 0])); print("after");"#,
        "division-by-zero",
        "before\n",
        "1 / 0",
    ),
    (
        r#"fn make() -> [[i64; 1]; 1] { print("make"); return [[7]]; }
        print(array_len(make()[1]));"#,
        "array-index-out-of-bounds",
        "make\n",
        "make()[1]",
    ),
    (
        r#"type Row { marker: bool, data: [i64; 1] = [1 / 0], }
        print("default"); print(array_len((Row { marker: true }).data));"#,
        "division-by-zero",
        "default\n",
        "1 / 0",
    ),
];

// 反復開始前の評価と、本体内の失敗を区別します。
pub const ITERATION_FAILURES: &[(&str, &str, &str, &str)] = &[
    (
        r#"fn mark(n: i64) -> i64 { print(n); return n; }
        for (v: infer in [mark(1), 1 / 0, mark(3)]) { print(v); break; }"#,
        "division-by-zero",
        "1\n",
        "1 / 0",
    ),
    (
        r#"fn make() -> [[i64; 1]; 1] { print("make"); return [[7]]; }
        for (v: infer in make()[1]) { print(v); }"#,
        "array-index-out-of-bounds",
        "make\n",
        "make()[1]",
    ),
    (
        r#"for (v: infer in [2, 0, 4]) { print(v); print(10 / v); }"#,
        "division-by-zero",
        "2\n5\n0\n",
        "10 / v",
    ),
];

pub const ROUNDING_FAILURES: &[(&str, &str, &str, &str)] = &[
    (
        r#"print("before"); print(floor<u8>(-0.1)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "floor<u8>(-0.1)",
    ),
    (
        r#"print("before"); print(ceil<u8>(255.1)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "ceil<u8>(255.1)",
    ),
    (
        r#"print("before"); print(round<u8>(255.5)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "round<u8>(255.5)",
    ),
    (
        r#"print("before"); print(round_ties_even<u8>(255.5)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "round_ties_even<u8>(255.5)",
    ),
    (
        r#"print("before"); print(round<i8>(-128.5)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "round<i8>(-128.5)",
    ),
    (
        r#"print("before"); print(floor<i64>(9223372036854775808.0)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "floor<i64>(9223372036854775808.0)",
    ),
    (
        r#"print("before"); print(ceil<u64>(18446744073709551616.0)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "ceil<u64>(18446744073709551616.0)",
    ),
    (
        r#"print("before"); print(saturating_round<i64>(f64(1 / 0))); print("after");"#,
        "division-by-zero",
        "before\n",
        "1 / 0",
    ),
    (
        r#"print("before"); print(floor<i64>(0.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "floor<i64>(0.0 / 0.0)",
    ),
    (
        r#"print("before"); print(floor<i64>(1.0f32 / 0.0f32)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "floor<i64>(1.0f32 / 0.0f32)",
    ),
    (
        r#"print("before"); print(floor<i64>(-1.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "floor<i64>(-1.0 / 0.0)",
    ),
    (
        r#"print("before"); print(ceil<i64>(0.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "ceil<i64>(0.0 / 0.0)",
    ),
    (
        r#"print("before"); print(ceil<i64>(1.0f32 / 0.0f32)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "ceil<i64>(1.0f32 / 0.0f32)",
    ),
    (
        r#"print("before"); print(ceil<i64>(-1.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "ceil<i64>(-1.0 / 0.0)",
    ),
    (
        r#"print("before"); print(round<i64>(0.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "round<i64>(0.0 / 0.0)",
    ),
    (
        r#"print("before"); print(round<i64>(1.0f32 / 0.0f32)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "round<i64>(1.0f32 / 0.0f32)",
    ),
    (
        r#"print("before"); print(round<i64>(-1.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "round<i64>(-1.0 / 0.0)",
    ),
    (
        r#"print("before"); print(round_ties_even<i64>(0.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "round_ties_even<i64>(0.0 / 0.0)",
    ),
    (
        r#"print("before"); print(round_ties_even<i64>(1.0f32 / 0.0f32)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "round_ties_even<i64>(1.0f32 / 0.0f32)",
    ),
    (
        r#"print("before"); print(round_ties_even<i64>(-1.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "round_ties_even<i64>(-1.0 / 0.0)",
    ),
];

pub const TRUNCATION_FAILURES: &[(&str, &str, &str, &str)] = &[
    (
        r#"print("before"); print(trunc<i8>(-129.0)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "trunc<i8>(-129.0)",
    ),
    (
        r#"print("before"); print(trunc<u8>(256.0f32)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "trunc<u8>(256.0f32)",
    ),
    (
        r#"print("before"); print(trunc<u64>(-1.0)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "trunc<u64>(-1.0)",
    ),
    (
        r#"print("before"); print(trunc<i64>(9223372036854775808.0)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "trunc<i64>(9223372036854775808.0)",
    ),
    (
        r#"print("before"); print(trunc<i64>(-9223372036854777856.0)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "trunc<i64>(-9223372036854777856.0)",
    ),
    (
        r#"print("before"); print(trunc<u64>(18446744073709551616.0)); print("after");"#,
        "conversion-out-of-range",
        "before\n",
        "trunc<u64>(18446744073709551616.0)",
    ),
    (
        r#"print("before"); print(trunc<i8>(0.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "trunc<i8>(0.0 / 0.0)",
    ),
    (
        r#"print("before"); print(trunc<u64>(0.0f32 / 0.0f32)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "trunc<u64>(0.0f32 / 0.0f32)",
    ),
    (
        r#"print("before"); print(trunc<u64>(1.0 / 0.0)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "trunc<u64>(1.0 / 0.0)",
    ),
    (
        r#"print("before"); print(trunc<i64>(-1.0f32 / 0.0f32)); print("after");"#,
        "conversion-not-finite",
        "before\n",
        "trunc<i64>(-1.0f32 / 0.0f32)",
    ),
];

pub const GENERIC_FAILURES: &[(&str, &str, &str, &str)] = &[
    (
        r#"fn divide<T>(a:T,b:T)->T { print("before"); return a / b; }
        print(divide::<u64>(18446744073709551615, 0));"#,
        "division-by-zero",
        "before\n",
        "a / b",
    ),
    (
        r#"fn at<T,const N:i64>(v:[T;N], i:i64)->T { print("before"); return v[i]; }
        print(at::<string, 2>(["a","b"], 2));"#,
        "array-index-out-of-bounds",
        "before\n",
        "v[i]",
    ),
    (
        r#"fn cast<T>(v:i64)->T { print("before"); return convert<T>(v); }
        print(cast::<u8>(256));"#,
        "integer-conversion-out-of-range",
        "before\n",
        "convert<T>(v)",
    ),
];

pub const CONSTANT_LENGTH_FAILURES: &[(&str, &str, &str, &str)] = &[(
    r#"const COUNT: u8 = 2; mut values: [i64; COUNT] = [1, 2]; print("before"); values[2] = 3;"#,
    "array-index-out-of-bounds",
    "before\n",
    "[2]",
)];

pub const AGGREGATE_FAILURES: &[(&str, &str, &str, &str)] = &[
    (
        r#"fn bad()->[i64;1]{print("before");return [1 / 0];} print(bad());"#,
        "division-by-zero",
        "before\n",
        "1 / 0",
    ),
    (
        r#"enum E{A{n:i64},B} print("before"); x:E=E::A{n:0}; print(match x{E::A{n:n} if 1 / n > 0 => 1, E::A{n:_}=>2,E::B{}=>3});"#,
        "division-by-zero",
        "before\n",
        "1 / n",
    ),
    (
        r#"enum E{A{n:i64},B} print("before"); x:E=E::A{n:2}; print(match x{E::A{n:n}=>[10][n],E::B{}=>0});"#,
        "array-index-out-of-bounds",
        "before\n",
        "[10][n]",
    ),
    (
        r#"enum E{A{n:i64},B} print("before"); x:E=E::A{n:0}; match x{E::A{n:n} if 1 / n > 0 => {print(1);}, E::A{n:_}=>{},E::B{}=>{}}"#,
        "division-by-zero",
        "before\n",
        "1 / n",
    ),
];
