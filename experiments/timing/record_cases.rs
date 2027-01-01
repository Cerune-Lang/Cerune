//! Source inputs for the --records option of vm_arrays.
pub(super) fn measure(run: impl Fn(&str, &str, &str)) {
    // Same parcel weights in every case. Keep the original manifest live.
    let identifiers = "number: 7319, depot: 17, route: 42, truck: 8";
    let reversed = "truck: 8, route: 42, depot: 17, number: 7319";
    let create = |fields: &str| {
        format!(
            "manifest = Manifest {{ {fields}, stop: 3, limit_grams: 900000, wrap_grams: wrap_grams, gross_grams: total }};"
        )
    };
    let update = "manifest = Manifest { ..manifest, gross_grams: total };";
    for (case, fields, step) in [
        ("record_read", identifiers, ""),
        ("record_update", identifiers, update),
        ("record_create", identifiers, &create(identifiers)),
        ("record_reorder", reversed, &create(reversed)),
    ] {
        let (binding, weight, result) = if step.is_empty() {
            ("manifest", "manifest.wrap_grams", "total")
        } else {
            ("mut manifest", "wrap_grams", "manifest.gross_grams")
        };
        let source = format!(
            r#"
            type Manifest {{
                number: i64, depot: i64, route: i64, truck: i64,
                stop: i64, limit_grams: i64, wrap_grams: i64, gross_grams: i64,
            }}
            wrap_grams: i64 = 100;
            initial: = Manifest {{
                {fields}, stop: 3, limit_grams: 900000, wrap_grams: wrap_grams, gross_grams: 0,
            }};
            {binding}: = initial;
            mut total: i64 = 0;
            for (mut i: i64 = 0; i < 1600; i = i + 1) {{
                net_grams: = 250 + 250 * (i % 2);
                total = total + net_grams + {weight};
                {step}
            }}
            print((manifest.route, manifest.wrap_grams, {result}, initial.gross_grams));
            "#
        );
        run(case, &source, "(42, 100, 760000, 0)\n");
    }

    // All predicates have the same result. Two identical bodies at distinct
    // source locations give the compiler two possible targets for invoke.
    for (case, two, capture) in [
        ("one_plain", false, false),
        ("one_capture", false, true),
        ("two_plain", true, false),
        ("two_capture", true, true),
    ] {
        let pred = if capture {
            "return fn [limit: i64](value: i64) -> bool { return value > limit; };"
        } else {
            "return fn [](value: i64) -> bool { return value > 18; };"
        };
        let first = if two {
            format!("if !other {{ {pred} }}")
        } else {
            String::new()
        };
        let source = format!(
            r#"
            fn count(borrow values: [i64], keep: fn(i64) -> bool) -> i64 {{
                mut total: i64 = 0;
                for (value: i64 in borrow values) {{
                    if invoke(keep, value) {{ total = total + 1; }}
                }}
                return total;
            }}
            fn above(limit: i64, other: bool) -> fn(i64) -> bool {{
                {first}
                {pred}
            }}
            fn batch(borrow values: [i64], keep: fn(i64) -> bool) -> i64 {{
                mut sum: i64 = 0;
                for (mut pass: i64 = 0; pass < 128; pass = pass + 1) {{
                    sum = sum + count(borrow values, keep);
                }}
                return sum;
            }}
            fn main() -> void {{
                readings: [i64; 5] = [17, 19, 23, 20, 26];
                keep: = above(18, false);
                print(batch(borrow readings, keep));
            }}
            "#
        );
        run(case, &source, "512\n");
    }
}
