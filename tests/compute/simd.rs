use super::*;

fn opts(backend: Backend<'static>) -> Options<'static> {
    Options {
        backend,
        ..Options::default()
    }
}

#[test]
fn example_checks_missing_support_instead_of_switching_the_backend() {
    let args = [
        "compute",
        "examples/compute/cells.ceru",
        "--function",
        "contrast",
        "--input",
        "examples/compute/contrast.json",
        "--backend",
        "compare-simd",
    ];
    for flag in [
        ["--gpu-api", "vulkan"],
        ["--workers", "2"],
        ["--atol", "0.1"],
    ] {
        let out = cli(&[args.as_slice(), flag.as_slice()].concat());
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    let out = cli(&args);
    if cfg!(all(target_arch = "x86_64", target_feature = "sse2")) {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            json!([0, 32, -114, 127, -255])
        );
        assert!(String::from_utf8_lossy(&out.stderr).contains("\"exact\":5"));
    } else {
        assert!(
            out.stdout.is_empty()
                && String::from_utf8_lossy(&out.stderr).contains("requires an x86-64 build")
        );
    }
}

#[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
mod sse2 {
    use super::*;

    #[test]
    fn full_groups_and_tails_preserve_positions_and_discard_padded_faults() {
        // A zero in any padded position would underflow.
        let p = program("fn f(a:u32)->u32 { x:u32=a; return x-1; }");
        for pass in [
            None,
            Some(ssa::Pass::CopyElim),
            Some(ssa::Pass::ConstFold),
            Some(ssa::Pass::Sccp),
        ] {
            let k = Kernel::compile_with_pass(&p, "f", pass).unwrap();
            for n in [0usize, 1, 2, 3, 4, 5, 65] {
                let cols = [(1..=n).map(Value::from).collect()];
                let result = k.run(&cols, &opts(Backend::CompareSimd));
                assert_eq!(
                    result.output.unwrap(),
                    (0..n).map(Value::from).collect::<Vec<_>>()
                );
                assert_eq!(result.report["simd"]["groups"], n.div_ceil(4));
                assert_eq!(result.report["simd"]["tail"], n % 4);
                assert_eq!(result.report["comparison"]["exact"], n);
                assert_eq!(result.report["failures_total"], 0);
            }
        }
    }

    #[test]
    fn first_fault_per_lane_then_lowest_position_including_later_groups() {
        // Position 1 fails earlier in the instruction stream. Position 0 wins.
        let src = "fn f(x:i32, y:i32)->i32 { a:i32=x+1; b:i32= -y; return a+b; }";
        let p = program(src);
        let k = Kernel::compile(&p, "f", false).unwrap();
        let columns = [
            vec![
                json!(1),
                json!(i32::MAX),
                json!(i32::MIN),
                json!(4),
                json!(i32::MAX),
            ],
            vec![
                json!(i32::MIN),
                json!(i32::MIN),
                json!(2),
                json!(2),
                json!(1),
            ],
        ];
        let cpu = k.run(&columns, &Options::default());
        assert_eq!(
            cpu.report["stop"]["fault"]["origin"]["start"],
            src.find("-y").unwrap()
        );
        assert_eq!(cpu.report["failures_total"], 4);
        for backend in [Backend::Simd, Backend::CompareSimd] {
            let simd = k.run(&columns, &opts(backend));
            assert_eq!(simd.output, cpu.output);
            assert_eq!(simd.report["stop"], cpu.report["stop"]);
            assert_eq!(simd.report["failures_total"], 4);
            if matches!(backend, Backend::CompareSimd) {
                assert_eq!(simd.report["comparison"]["exact"], 5);
            } else {
                assert!(simd.report.get("cpu_ns").is_none());
            }
        }
    }

    #[test]
    fn comparisons_bits_and_arithmetic_include_sign_changes_and_minimums() {
        for (ty, values) in [
            ("i32", [i32::MIN as i64, -1, 0, 1, i32::MAX as i64]),
            ("u32", [0, 1, 2147483647, 2147483648, u32::MAX as i64]),
        ] {
            let mut cols = [vec![], vec![]];
            for a in values {
                for b in values {
                    cols[0].push(json!(a));
                    cols[1].push(json!(b));
                }
            }
            for (ret, body) in [
                (ty, "a+b"),
                (ty, "a-b"),
                (ty, "a*b"),
                (ty, "wrapping_mul(a,b)"),
                (ty, "(~a & b) | (a ^ b)"),
                ("bool", "a<b"),
                ("bool", "a>b"),
                ("bool", "!(a<=b)"),
                ("bool", "a>=b"),
                ("bool", "a==b"),
                ("bool", "a!=b"),
            ] {
                let p = program(&format!("fn f(a:{ty},b:{ty})->{ret} {{ return {body}; }}"));
                let k = Kernel::compile(&p, "f", false).unwrap();
                let result = k.run(&cols, &opts(Backend::CompareSimd));
                assert_eq!(
                    result.report["comparison"]["exact"], 25,
                    "{ty} {body} {:?}",
                    result.output
                );
                if matches!(body, "a+b" | "a-b" | "a*b") {
                    assert!(result.output.unwrap_err().contains("integer-overflow"));
                } else {
                    assert_eq!(result.output.unwrap().len(), 25);
                }
            }
        }
    }

    #[test]
    fn pixel_example_matches_with_and_without_transforms() {
        let p = program(include_str!("../../examples/compute/cells.ceru"));
        let cols: Vec<Vec<Value>> =
            serde_json::from_str(include_str!("../../examples/compute/contrast.json")).unwrap();
        for pass in [
            None,
            Some(ssa::Pass::CopyElim),
            Some(ssa::Pass::ConstFold),
            Some(ssa::Pass::Sccp),
        ] {
            let k = Kernel::compile_with_pass(&p, "squared_difference", pass).unwrap();
            let result = k.run(&cols, &opts(Backend::CompareSimd));
            assert_eq!(
                json!(result.output.unwrap()),
                json!([0, 1024, 12996, 16129, 65025])
            );
            assert_eq!(result.report["comparison"]["exact"], 5);
        }
    }

    #[test]
    fn products_preserve_signed_high_words_and_first_fault_in_every_lane() {
        for (ty, cases) in [
            (
                "i32",
                [
                    (i32::MIN as i64, 1, false),
                    (-1, i32::MIN as i64, true),
                    (-46340, -46340, false),
                    (46341, 46341, true),
                    (-65536, 32768, false),
                    (-65536, 32769, true),
                    (0, i32::MIN as i64, false),
                    (i32::MIN as i64, i32::MIN as i64, true),
                ],
            ),
            (
                "u32",
                [
                    (65535, 65537, false),
                    (65536, 65536, true),
                    (1, u32::MAX as i64, false),
                    (u32::MAX as i64, 2, true),
                    (32768, 65536, false),
                    (65536, 65537, true),
                    (u32::MAX as i64, 0, false),
                    (u32::MAX as i64, u32::MAX as i64, true),
                ],
            ),
        ] {
            let src = format!("fn f(x:{ty}, y:{ty})->{ty} {{ return x*y; }}");
            let p = program(&src);
            let k = Kernel::compile(&p, "f", false).unwrap();
            for (a, b, overflow) in cases {
                // Place a single product after zero or more entire groups. A
                // partially occupied last group must never lose its last error.
                for index in 0..8 {
                    let mut cols = [vec![json!(2); index], vec![json!(3); index]];
                    cols[0].push(json!(a));
                    cols[1].push(json!(b));
                    let run = k.run(&cols, &opts(Backend::CompareSimd));
                    assert_eq!(run.report["comparison"]["exact"], index + 1);
                    assert_eq!(run.report["failures_total"], usize::from(overflow));
                    if overflow {
                        assert!(run.output.unwrap_err().contains("integer-overflow"));
                        assert_eq!(run.report["stop"]["lane"], index);
                        assert_eq!(
                            run.report["stop"]["fault"]["origin"]["start"],
                            src.find("x*y").unwrap()
                        );
                    } else {
                        let mut expected = vec![json!(6); index];
                        expected.push(json!(a * b));
                        assert_eq!(run.output.unwrap(), expected);
                    }
                }
            }
        }
    }

    #[test]
    fn checked_and_wrapping_steps_keep_the_fault_of_the_first_checked_operation() {
        let src = "fn f(x:i32,y:i32)->i32 { a:i32=x+1; b:i32=a*y; return wrapping_add(b,b); }";
        let p = program(src);
        let k = Kernel::compile(&p, "f", false).unwrap();
        let cols = [
            vec![
                json!(46340),
                json!(i32::MAX),
                json!(i32::MAX - 1),
                json!(-2),
                json!(1),
            ],
            vec![
                json!(46341),
                json!(-1),
                json!(1),
                json!(i32::MIN),
                json!(i32::MAX),
            ],
        ];
        for backend in [Backend::Cpu, Backend::Simd, Backend::CompareSimd] {
            let run = k.run(&cols, &opts(backend));
            assert!(run.output.unwrap_err().contains("integer-overflow"));
            assert_eq!(run.report["failures_total"], 4);
            assert_eq!(run.report["stop"]["lane"], 0);
            assert_eq!(
                run.report["stop"]["fault"]["origin"]["start"],
                src.find("a*y").unwrap()
            );
            if matches!(backend, Backend::CompareSimd) {
                assert_eq!(run.report["comparison"]["exact"], 5);
            }
        }
    }

    #[test]
    fn wrapping_products_match_independent_low_words() {
        for ty in ["i32", "u32"] {
            let p = program(&format!(
                "fn f(a:{ty},b:{ty})->{ty} {{ return wrapping_sub(wrapping_add(wrapping_mul(a,b),7{ty}),b); }}"
            ));
            let k = Kernel::compile(&p, "f", false).unwrap();
            let word = |v: u32| {
                if ty == "i32" {
                    json!(v as i32)
                } else {
                    json!(v)
                }
            };
            let mut cols = [vec![], vec![]];
            let mut expected = vec![];
            let mut seed = 0x32ef_581a_u32;
            let mut next = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed
            };
            for _ in 0..1027 {
                let (a, b) = (next(), next());
                cols[0].push(word(a));
                cols[1].push(word(b));
                let wide = i128::from(a) * i128::from(b) + 7 - i128::from(b);
                expected.push(word(wide as u32));
            }
            let run = k.run(&cols, &opts(Backend::CompareSimd));
            assert_eq!(run.output.unwrap(), expected);
            assert_eq!(run.report["comparison"]["exact"], 1027);
        }
    }

    #[test]
    fn empty_columns_still_report_unsupported_operations() {
        for src in [
            "fn f(x:i32)->i32{return x/2;}",
            "fn f(x:i32)->i32{if x>0{return x;} return 0;}",
            "fn f(x:f32)->f32{return x;}",
        ] {
            let p = program(src);
            let k = Kernel::compile(&p, "f", false).unwrap();
            assert!(
                k.run(&[vec![]], &opts(Backend::Simd))
                    .output
                    .unwrap_err()
                    .contains("SIMD")
            );
        }
    }
}
