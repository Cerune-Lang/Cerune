// ヘッダを足した 2、3、4、5 バイトを 4 バイト単位に切り上げた結果も照合します。
pub const PACKET_SIZES: (&str, &str) = (
    include_str!("../../examples/packet_sizes.ceru"),
    "[4, 4, 4, 8]\ntrue\n",
);

// 4個の開始位置と合計バイト数を求め、コピーした送信長を変更した後も元の値を確かめます。
pub const PACKET_OFFSETS: (&str, &str) = (
    include_str!("../../examples/packet_offsets.ceru"),
    "[0, 4, 8, 12, 20]\ntrue\n[0, 4, 12, 16, 24]\n[4, 4, 4, 8]\n",
);

// 観測所名と項目名の間にある NUL も含めて、気温の 13 バイトと風の 10 バイトを数えます。
pub const PACKET_LABELS: (&str, &str) = (
    include_str!("../../experiments/images/packet_labels.ceru"),
    concat!(
        "[\"東京\\0気温\", \"東京\\0風\"]\n",
        "23\ntrue\n",
        "[\"東京\\0気温\", \"東京\\0雨\"]\n",
        "[\"東京\\0気温\", \"東京\\0風\"]\n",
    ),
);

// 気温が 21 度になると、8 番には [20, 21] が入り、7 番には [18, 20] が残ります。
pub const PACKET_RECORD: (&str, &str) = (
    include_str!("../../experiments/images/packet_record.ceru"),
    concat!(
        "{number: 8, label: \"東京\\0気温\", readings: [20, 21]}\n",
        "true\n",
        "{number: 7, label: \"東京\\0気温\", readings: [18, 20]}\n",
    ),
);

// 8 バイトのパケットを 5 バイト受信した時点と、受信を終えた時点の残りを比べます。
pub const PACKET_STATUS: (&str, &str) = (
    include_str!("../../experiments/images/packet_status.ceru"),
    "Need{bytes: 3}\nComplete{}\n[3, 0]\ntrue\ntrue\n",
);

// 定数は既知の答えと実行時の同じ演算の両方へ照合します。
pub const PACKETS: &[(&str, &str)] = &[
    PACKET_SIZES,
    PACKET_OFFSETS,
    PACKET_LABELS,
    PACKET_RECORD,
    PACKET_STATUS,
];

pub const CASES: &[(&str, &str)] = &[
    (
        include_str!("../../examples/constants.ceru"),
        "128\n18446744073709551615\n9\nfalse\n15\n1.5\n2\n10\n10\n99\n定数\0\r\n\n",
    ),
    (
        r#"
        const INF: f64 = 1.0 / 0.0;
        const NEG: f32 = -1.0 / 0.0;
        const NAN: f64 = 0.0 / 0.0;
        const ZERO: f64 = -0.0;
        const ROUNDED: f32 = 0.1 + 0.2;
        const DATA: [[u64; 2]; 1] = [[0, 18446744073709551615]];
        const LETTER: bool = "\u{e9}" == "e\u{301}";
        fn identity(v: f32) -> f32 { return v; }
        print(INF > 0.0); print(NEG < 0.0); print(NAN != NAN);
        print(1.0 / ZERO < 0.0);
        print(identity(ROUNDED) == 0.1f32 + 0.2f32);
        print(DATA[0][1]); print(LETTER);
    "#,
        "true\ntrue\ntrue\ntrue\ntrue\n18446744073709551615\nfalse\n",
    ),
    (
        // 秒針の例と一緒に実行し、外部ツールの起動を1例分に抑えます。
        concat!(
            "import \"std:num::limits\" as ints;\n",
            include_str!("../../examples/standard_constants.ceru"),
            r#"
            print([ints::I8_MIN, ints::I8_MAX]); print([ints::U8_MIN, ints::U8_MAX]);
            print([ints::I16_MIN, ints::I16_MAX]); print([ints::U16_MIN, ints::U16_MAX]);
            print([ints::I32_MIN, ints::I32_MAX]); print([ints::U32_MIN, ints::U32_MAX]);
            print([ints::I64_MIN, ints::I64_MAX]); print([ints::U64_MIN, ints::U64_MAX]);

            print([limits::F32_NEG_INFINITY < limits::F32_MIN,
                   limits::F32_INFINITY > limits::F32_MAX,
                   limits::F32_NAN != limits::F32_NAN,
                   0.0f32 < limits::F32_MIN_SUBNORMAL,
                   limits::F32_MIN_SUBNORMAL < limits::F32_MIN_POSITIVE]);
            print([limits::F64_NEG_INFINITY < limits::F64_MIN,
                   limits::F64_INFINITY > limits::F64_MAX,
                   limits::F64_NAN != limits::F64_NAN,
                   0.0f64 < limits::F64_MIN_SUBNORMAL,
                   limits::F64_MIN_SUBNORMAL < limits::F64_MIN_POSITIVE]);

            print([1.0f32 + limits::F32_EPSILON > 1.0f32,
                   1.0f32 + limits::F32_EPSILON / 2.0f32 > 1.0f32,
                   1.0f64 + limits::F64_EPSILON > 1.0f64,
                   1.0f64 + limits::F64_EPSILON / 2.0f64 > 1.0f64]);
            print([f64(math::F32_PI) > math::F64_PI, f64(math::F32_E) > math::F64_E,
                   f64(math::F32_SQRT_2) > math::F64_SQRT_2, f64(math::F32_TAU) > math::F64_TAU]);

            print([ascii::NUL, ascii::TAB, ascii::LF, ascii::CR, ascii::SPACE,
                   ascii::MINUS, ascii::ZERO, ascii::NINE]);
            print([bytes::BYTES_PER_KIB, bytes::BYTES_PER_MIB, bytes::BYTES_PER_GIB]);
            print([time::SECONDS_PER_HOUR, time::MILLISECONDS_PER_MINUTE,
                   time::MICROSECONDS_PER_SECOND, time::NANOSECONDS_PER_SECOND]);
            "#
        ),
        concat!(
            "30\nhalf turn\n480\n",
            "[-128, 127]\n[0, 255]\n",
            "[-32768, 32767]\n[0, 65535]\n",
            "[-2147483648, 2147483647]\n[0, 4294967295]\n",
            "[-9223372036854775808, 9223372036854775807]\n[0, 18446744073709551615]\n",
            "[true, true, true, true, true]\n[true, true, true, true, true]\n",
            "[true, false, true, false]\n[true, false, false, true]\n",
            "[0, 9, 10, 13, 32, 45, 48, 57]\n",
            "[1024, 1048576, 1073741824]\n",
            "[3600, 60000, 1000000, 1000000000]\n",
        ),
    ),
];
