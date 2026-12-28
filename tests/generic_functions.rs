use cerune_lang::{compile, compile_to_ir, run_vm};
#[path = "support/binding_else.rs"]
mod binding_else;
#[path = "support/closures.rs"]
mod closures;
#[path = "support/generic_constraints.rs"]
mod constraints;
#[path = "support/function_refs.rs"]
mod function_refs;
#[path = "support/generic_callbacks.rs"]
mod generic_callbacks;
#[path = "support/generic_cases.rs"]
mod generic_cases;
#[path = "support/generic_inference.rs"]
mod inference;
#[path = "support/propagate.rs"]
mod propagate;
#[path = "support/scope_exit.rs"]
mod scope_exit;
#[path = "support/tuple_bindings.rs"]
mod tuple_bindings;
#[path = "support/value_selection.rs"]
mod value_selection;

#[test]
fn examples_preserve_values_copies_and_evaluation_order() {
    for &(source, expected) in generic_cases::all() {
        assert_eq!(run_vm(source).unwrap(), expected);
    }
}

#[test]
fn equivalent_arguments_reuse_instances_and_keep_every_call_site() {
    let source = r#"
        const COUNT: u8 = 2;
        fn echo<T>(v: T) -> T { return v; }
        fn first<T, const N: i64>(v: [T; N]) -> T { return v[0]; }
        print(echo::<[i64; COUNT]>([1, 2])[0]);
        print(echo::<[i64; 2]>([3, 4])[1]);
        print(first::<i64, COUNT>([5, 6]));
        print(first::<i64, 2>([7, 8]));
    "#;
    let ir = compile_to_ir(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "1\n4\n5\n7\n");
    assert_eq!(ir.function_definitions.len(), 2);
    for function in &ir.function_definitions {
        let origin = function.generic_origin.as_ref().unwrap();
        assert_eq!(origin.calls.len(), 2);
        assert!(source[origin.definition.start()..origin.definition.end()].starts_with("fn "));
        for call in &origin.calls {
            assert!(source[call.span.start()..call.span.end()].contains("::<"));
            assert_eq!(call.argument_spans.len(), origin.arguments.len());
        }
    }
    let text = cerune_lang::ir::text::emit(&ir);
    assert!(text.contains("instantiate echo::<[i64; 2]>"));
    assert!(text.contains("instantiate first::<i64, 2>"));
    assert_eq!(text.matches(";   call [").count(), 4);
}

#[test]
fn void_functions_defaults_nested_calls_and_length_forwarding_work() {
    let source = r#"
        fn show<T>(v: T) -> void { print(v); }
        fn echo<T>(v: T) -> T { return v; }
        fn count<T, const N: i64>(v: [T; N]) -> i64 { return N; }
        fn forward<T, const M: i64>(v: [T; M]) -> i64 { return count::<T, M>(v); }
        type Label { text: string = echo::<string>("既定") }
        show::<string>((Label { }).text);
        show::<u64>(echo::<u64>(echo::<u64>(18446744073709551615)));
        print(forward::<bool, 2>([true, false]));
    "#;
    // 構造体の空構築は既存構文に従い、既定値以外のフィールドを明示します。
    let source = source
        .replace("type Label { text:", "type Label { id: i64, text:")
        .replace("Label { }", "Label { id: 0 }");
    assert_eq!(run_vm(&source).unwrap(), "既定\n18446744073709551615\n2\n");
}

#[test]
fn invalid_generic_programs_fail_before_execution() {
    for (source, reason) in [
        (
            "fn f<T, T>(v:T)->T{return v;}",
            "conflicting generic parameter",
        ),
        (
            "fn f<T>(T:T)->T{return T;}",
            "conflicting function parameter",
        ),
        (
            "fn f<T>(x:T,x:T)->T{return x;}",
            "conflicting function parameter",
        ),
        (
            "fn f<i64>(v:i64)->i64{return v;}",
            "conflicting generic parameter",
        ),
        ("fn main<T>()->void{}", "cannot have generic parameters"),
        ("fn f<const N: u8>()->i64{return 1;}", "const N: i64"),
        ("fn f<T>(v:T)->T{return v;} print(f(1));", "explicit"),
        (
            "fn f<T>(v:T)->T{return v;} print(f::<i64, 2>(1));",
            "generic arguments",
        ),
        (
            "fn f(v:i64)->i64{return v;} print(f::<i64>(1));",
            "not a generic",
        ),
        (
            "fn f<T>(v:T)->T{return v;} print(f::<2>(1));",
            "requires a type",
        ),
        (
            "fn f<T>(v:T)->T{return v;} print(f::<infer>(1));",
            "concrete type",
        ),
        (
            "fn f<T>(v:T)->T{return v;} print(f::<Missing>(1));",
            "concrete type",
        ),
        (
            "fn f<T>(v:T)->T{return v;} print(f::<u8>(256));",
            "does not fit",
        ),
        (
            "fn f<T>(v:T)->T{return v;} print(f::<string>(1));",
            "expects string",
        ),
        (
            "fn f<const N: i64>()->i64{return N;} print(f::<0>());",
            "greater than zero",
        ),
        (
            "fn f<const N: i64>()->i64{return N;} n:i64=2; print(f::<n>());",
            "constant",
        ),
        (
            "fn f<const N: i64>()->i64{return N;} const SIZE:bool=true; print(f::<SIZE>());",
            "integer type",
        ),
        (
            "fn f<T,const N:i64>(v:[T;N])->T{return v[0];} print(f::<i64,2>([1]));",
            "length mismatch",
        ),
        (
            "fn f<T>(v:T)->T{mut T:i64=1;return v;} print(f::<i64>(1));",
            "conflicts with generic",
        ),
        (
            "fn f<T>(v:T)->i64{return T;} print(f::<i64>(1));",
            "type parameter used as a value",
        ),
        (
            "fn f<const N:i64>(v:N)->i64{return 1;} print(f::<2>(1));",
            "length parameter used as a type",
        ),
        (
            "fn f<T>(v:[i64;T])->i64{return 1;} print(f::<i64>([1]));",
            "type parameter used as an array length",
        ),
        (
            "fn f<T>(v:T)->T{return v;} const N:i64=f::<i64>(2);",
            "function calls",
        ),
        (
            "fn f<T>()->i64{return 1;} print(f::<[i64;100001]>());",
            "storage",
        ),
    ] {
        for error in [
            compile(source).unwrap_err(),
            compile_to_ir(source).unwrap_err(),
        ] {
            assert!(error.message().contains(reason), "{source}: {error:?}");
            assert!(error.primary_span().is_some());
        }
    }
}

#[test]
fn excessive_specialization_is_rejected() {
    let mut source = "fn size<const N:i64>()->i64{return N;}\n".to_owned();
    for n in 1..=257 {
        source.push_str(&format!("print(size::<{n}>());\n"));
    }
    assert!(
        compile(&source)
            .unwrap_err()
            .message()
            .contains("256 instances")
    );
}

#[test]
fn dependent_operations_are_checked_at_instantiation_even_in_short_circuited_calls() {
    let definition = "fn add<T>(a:T,b:T)->T{return a+b;}";
    assert!(
        compile_to_ir(definition)
            .unwrap()
            .function_definitions
            .is_empty()
    );
    assert_eq!(
        run_vm(&format!("{definition} print(add::<i64>(1,2));")).unwrap(),
        "3\n"
    );
    let source = format!("{definition} print(false && add::<string>(\"a\",\"b\")==\"x\");");
    let error = compile(&source).unwrap_err();
    let span = error.primary_span().unwrap();
    assert_eq!(&source[span.start()..span.end()], "a+b");
    assert!(error.message().contains("add::<string> called at"));
}

#[test]
fn original_ast_generic_calls_remain_queryable_with_the_semantic_model() {
    let ast = compile(
        "fn echo<T>(v:T)->T{return v;} x:infer=echo::<u64>(echo::<u64>(18446744073709551615));",
    )
    .unwrap();
    let model = cerune_lang::semantic::analyze(&ast).unwrap();
    let cerune_lang::ast::StmtKind::Binding { value, .. } = &ast.statement(0).kind else {
        panic!()
    };
    assert_eq!(
        model.type_name(model.type_of_expr(value, &model.bindings).unwrap()),
        "u64"
    );
}

#[allow(dead_code)]
#[path = "support/runtime_cases.rs"]
mod runtime_cases;
#[test]
fn failures_point_to_the_generic_body_and_keep_prior_output() {
    for &(source, code, output, expression) in runtime_cases::GENERIC_FAILURES {
        let ir = compile_to_ir(source).unwrap();
        let error =
            cerune_lang::run_bytecode(&cerune_lang::bytecode::lower(&ir).unwrap()).unwrap_err();
        let failure = error.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), code);
        assert_eq!(error.vm_error().output(), output);
        assert_eq!(
            &source[failure.span.start()..failure.span.end()],
            expression
        );
    }
}

#[test]
fn unicode_crlf_sources_keep_instantiation_and_body_spans() {
    let source = "// 日本語\r\nfn echo<T>(v:T)->T{return v;}\r\nprint(echo::<i64>(1));\r\nprint(echo::<string>(\"日\"));";
    let mut sources = cerune_lang::source::SourceMap::new();
    let id = sources.add("generic.ceru", source);
    let ir = cerune_lang::compile_source_to_ir(sources.get(id).unwrap()).unwrap();
    assert_eq!(ir.function_definitions.len(), 2);
    assert_ne!(
        ir.function_definitions[0].body[0].id,
        ir.function_definitions[1].body[0].id
    );
    for f in &ir.function_definitions {
        let origin = f.generic_origin.as_ref().unwrap();
        assert_eq!(origin.definition.source_id(), id);
        assert_eq!(
            sources.slice(origin.definition),
            Some("fn echo<T>(v:T)->T{return v;}")
        );
        assert_eq!(sources.slice(f.body[0].span), Some("return v;"));
        assert!(
            sources
                .slice(origin.calls[0].span)
                .unwrap()
                .starts_with("echo::<")
        );
    }
}

#[test]
fn constant_lengths_in_type_arguments_remain_queryable_and_observable() {
    let source =
        "const COUNT:u8=2; fn echo<T>(v:T)->T{return v;} values:infer=echo::<[i64;COUNT]>([1,2]);";
    let ast = compile(source).unwrap();
    let model = cerune_lang::semantic::analyze(&ast).unwrap();
    let cerune_lang::ast::StmtKind::Binding { value, .. } = &ast.statement(0).kind else {
        panic!()
    };
    let cerune_lang::ast::ExprKind::GenericCall(call) = &value.kind else {
        panic!()
    };
    let cerune_lang::ast::GenericArgument::Type(ty) = &call.generic_arguments[0] else {
        panic!()
    };
    assert_eq!(
        model.type_name(model.resolve_type_ref(ty).unwrap()),
        "[i64; 2]"
    );
    let ir = compile_to_ir(source).unwrap();
    let spans = &ir.constant_definitions[0].array_length_uses;
    assert_eq!(spans.len(), 1);
    assert_eq!(&source[spans[0].start()..spans[0].end()], "COUNT");
}

#[test]
fn defaults_keep_recursive_generic_calls() {
    for source in [
        "type Box { value:i64=make::<i64>(), marker:bool } fn make<T>()->i64{return (Box{marker:true}).value;} print(make::<i64>());",
        "type Inner { value:i64=make::<i64>(), marker:bool } type Outer { item:Inner=Inner{marker:true}, marker:bool } fn make<T>()->i64{return (Outer{marker:true}).item.value;} print(make::<i64>());",
    ] {
        compile(source).unwrap();
        let p = compile_to_ir(source).unwrap();
        assert!(
            cerune_lang::ir_executor::run_with_call_limit(
                &p,
                std::num::NonZeroU32::new(8).unwrap()
            )
            .unwrap_err()
            .call_failure()
            .is_some()
        );
    }
    assert_eq!(run_vm("type Box { value:i64=make::<i64>(), marker:bool } fn make<T>()->i64{return (Box{value:7,marker:true}).value;} print(make::<i64>());").unwrap(), "7\n");
    assert_eq!(run_vm("type Box { value:i64=make::<i64>(), marker:bool } fn make<T>()->i64{v:Box=Box{value:7,marker:true};return (Box{..v,marker:false}).value;} print(make::<i64>());").unwrap(), "7\n");
}

#[test]
fn generic_enums_reuse_concrete_types_and_keep_use_sites() {
    let source = r#"
        const N: i64 = 2;
        enum Maybe<T> { None, Some { value: T } }
        fn wrap<T>(v: T) -> Maybe<T> { return Maybe::<T>::Some { value: v }; }
        a: Maybe<[i64; N]> = wrap::<[i64; 2]>([3, 5]);
        b: Maybe<[i64; 2]> = Maybe::<[i64; N]>::None {};
        nested: Maybe<Maybe<[i64; 2]>>=wrap::<Maybe<[i64; N]>>(a);
        print(a == b);
        print(nested == wrap::<Maybe<[i64; 2]>>(a));
        print(8 >> 1);
    "#;
    let ir = compile_to_ir(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "false\ntrue\n4\n");
    assert_eq!(ir.type_definitions.len(), 2);
    let ast = compile(source).unwrap();
    let model = cerune_lang::semantic::analyze(&ast).unwrap();
    for index in 0..3 {
        let cerune_lang::ast::StmtKind::Binding {
            type_spec: cerune_lang::ast::TypeSpec::Explicit(ty),
            name,
            ..
        } = &ast.statement(index).kind
        else {
            panic!()
        };
        assert_eq!(model.resolve_type_ref(ty).unwrap(), model.bindings[name].ty);
    }
    for d in &ir.type_definitions {
        let origin = d.generic_origin.as_ref().unwrap();
        assert_eq!(origin.template, "Maybe");
        assert!(
            source[origin.definition.start()..origin.definition.end()].starts_with("enum Maybe<T>")
        );
        assert!(origin.calls.len() >= 3);
        assert!(origin.calls.iter().all(|u| u.argument_spans.len() == 1));
    }
    let fmt = |s| cerune_lang::format::format(s, cerune_lang::format::LetStyle::Preserve).unwrap();
    let formatted = fmt(source);
    assert_eq!(fmt(&formatted), formatted);
    assert_eq!(run_vm(&formatted).unwrap(), "false\ntrue\n4\n");
}

#[test]
fn enum_type_arguments_and_patterns_are_checked_before_execution() {
    let template = "enum Maybe<T> { None, Some { value: T } }";
    for suffix in [
        "enum Other<T> { A, A }",
        "enum Other<T> { A { field:T, field:T } }",
        "x: Maybe = Maybe::<i64>::None {};",
        "x: Maybe<bool> = Maybe::<i64>::None {};",
        "x: Maybe<i64, bool> = Maybe::<i64>::None {};",
        "x: Maybe<Missing> = Maybe::<Missing>::None {};",
        "x: Maybe<i64> = Maybe::None {};",
        "x: Maybe<i64> = Maybe::<i64>::Some { value: true };",
        "match Maybe::<i64>::None {} { Maybe::<i64>::None {} => {} }",
        "x: Maybe<i64> = Maybe::<i64>::None {}; match x { Maybe::<bool>::None {} => {}, Maybe::<bool>::Some {value: _} => {} }",
        "enum Loop<T> { More { value: Loop<[T]> } } fn f(x: Loop<i64>) -> void {}",
    ] {
        assert!(
            compile_to_ir(&format!("{template} {suffix}")).is_err(),
            "{suffix}"
        );
    }
}

#[test]
fn formatting_keeps_enum_type_arguments_together_inside_match_arms() {
    let source = include_str!("../examples/modules/option_result.ceru");
    let formatted =
        cerune_lang::format::format(source, cerune_lang::format::LetStyle::Preserve).unwrap();
    assert!(formatted.contains("result::Result::<T, string>::Ok"));
    assert!(formatted.contains("result::Result::<i64, string>::Err"));
    assert_eq!(run_vm(&formatted).unwrap(), "42\nempty\n");
}

#[test]
fn capture_returns_the_first_failed_operation_with_its_bytecode_origin() {
    use cerune_lang::bytecode::{InstructionKind, InstructionOrigin};
    let source = r#"import "std:runtime" as rt;
// 雪
fn checked(n: i8, d: i8) -> rt::result::Result<i8, rt::Stop> {
    return rt::attempt::<i8>((n / d) % (n % d));
}
fn report(n: i8, d: i8) -> void {
    match checked(n, d) {
        rt::result::Result::<i8, rt::Stop>::Ok { value: v } => { print(v); },
        rt::result::Result::<i8, rt::Stop>::Err { error: e } => {
            print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
        },
    }
}
report(8, 3); report(8, 0); report(-128, -1); report(8, 2); print("done");"#;
    let program = compile_to_ir(source).unwrap();
    let bytecode = cerune_lang::bytecode::lower(&program).unwrap();
    let origin = |text: &str, division: bool| {
        let pos = source.find(text).unwrap();
        bytecode
            .functions
            .iter()
            .flat_map(|f| &f.instructions)
            .find_map(|i| {
                let InstructionOrigin::Source { node_id, span } = i.origin else {
                    return None;
                };
                if span.start() != pos || span.end() != pos + text.len() {
                    return None;
                }
                if matches!(
                    (&i.kind, division),
                    (InstructionKind::Divide(_), true) | (InstructionKind::Remainder(_), false)
                ) {
                    Some(format!(
                        "{}\n{}\n{}\n{}\n",
                        node_id.0,
                        span.source_id().index(),
                        span.start(),
                        span.end()
                    ))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("missing bytecode origin for {text}"))
    };
    let division = origin("(n / d)", true);
    let rem = origin("(n / d) % (n % d)", false);
    let expected = format!(
        "0\ndivision-by-zero\n{division}division-overflow\n{division}remainder-by-zero\n{rem}done\n"
    );
    let mir = cerune_lang::mir::lower(&program).unwrap();
    let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
    assert_eq!(cerune_lang::ir_executor::run(&program).unwrap(), expected);
    assert_eq!(cerune_lang::mir_executor::run(&mir).unwrap(), expected);
    assert_eq!(cerune_lang::ssa_executor::run(&ssa).unwrap(), expected);
    assert_eq!(cerune_lang::vm::run(&bytecode).unwrap(), expected);
}

#[test]
fn unsupported_capture_is_rejected_and_user_attempt_keeps_normal_evaluation() {
    let source = r#"import "std:runtime" as rt;
fn callee() -> i64 { return array_capacity(array_copy([1])); }
print(rt::attempt::<i64>(callee()));"#;
    assert!(
        compile_to_ir(source)
            .unwrap_err()
            .message()
            .contains("attempt currently supports")
    );
    assert!(
        compile(source)
            .unwrap_err()
            .message()
            .contains("attempt currently supports")
    );
    assert!(
        compile(&source.replace("::<i64>(callee())", "::<string>(\"hello\")"))
            .unwrap_err()
            .message()
            .contains("requires an integer")
    );
    let local = source.replace(
        "return array_capacity(array_copy([1]));",
        "if array_capacity(array_copy([1])) == 0 { return 2; } return 1;",
    );
    for error in [
        compile(&local).unwrap_err(),
        compile_to_ir(&local).unwrap_err(),
    ] {
        assert!(error.message().contains("attempt currently supports"));
        let span = error.primary_span().unwrap();
        assert_eq!(
            &local[span.start()..span.end()],
            "array_capacity(array_copy([1]))"
        );
    }
    let ordinary = r#"fn attempt<T>(value:T)->T { return value; }
print(attempt::<i64>(1 / 0));"#;
    assert!(run_vm(ordinary).is_err());
}

#[test]
fn protected_numeric_conversions_agree_with_ordinary_execution() {
    fn compare(ty: &str, expressions: &[String]) {
        let mut source = String::from(
            r#"import "std:runtime" as rt;
fn show<T>(outcome: rt::result::Result<T, rt::Stop>) -> void {
    match outcome {
        rt::result::Result::<T, rt::Stop>::Ok {value:n} => { print(n); },
        rt::result::Result::<T, rt::Stop>::Err {error:e} => { print(e.code); },
    }
}
"#,
        );
        let mut expected = String::new();
        for expr in expressions {
            match run_vm(&format!("print({expr});")) {
                Ok(s) => expected.push_str(&s),
                Err(cerune_lang::RunError::Execution(e)) => {
                    expected.push_str(e.runtime_failure().unwrap().code.name());
                    expected.push('\n');
                }
                Err(e) => panic!("{expr}: {e:?}"),
            }
            source.push_str(&format!("show::<{ty}>(rt::attempt::<{ty}>({expr}));\n"));
        }
        let hir = compile_to_ir(&source).unwrap();
        assert_eq!(
            cerune_lang::ir_executor::run(&hir).unwrap(),
            expected,
            "{expressions:?}"
        );
        assert_eq!(run_vm(&source).unwrap(), expected, "{expressions:?}");
    }

    for bits in [8, 16, 32, 64] {
        for signed in [false, true] {
            let ty = format!("{}{bits}", if signed { "i" } else { "u" });
            let end = (1u128 << (bits - i32::from(signed))) as f64;
            let min = if signed { -end } else { 0.0 };
            for suffix in ["f32", "f64"] {
                let values = [
                    min - 1.0,
                    min - 0.75,
                    min - 0.5,
                    min - 0.25,
                    min,
                    -0.0,
                    0.5,
                    1.0,
                    end - 1.0,
                    end - 0.75,
                    end - 0.5,
                    end - 0.25,
                    end,
                ];
                for mode in [
                    "convert",
                    "trunc",
                    "floor",
                    "ceil",
                    "round",
                    "round_ties_even",
                ] {
                    let exprs = values.map(|n| format!("{mode}<{ty}>({n:?}{suffix})"));
                    compare(&ty, &exprs);
                }
            }
        }
    }
    for ty in ["f32", "f64"] {
        for n in [24, 53] {
            let limit = 1i128 << n;
            let values = [
                limit - 1,
                limit,
                limit + 1,
                limit + 2,
                2 * limit + 2,
                -limit,
                -limit - 1,
                -limit - 2,
                i64::MIN as i128,
                i64::MAX as i128,
            ];
            compare(ty, &values.map(|v| format!("{ty}({v})")));
        }
        compare(
            ty,
            &[
                "18446744073709551615u64",
                "9223372036854775808u64",
                "0.0 / 0.0",
                "0.0f32 / 0.0f32",
                "1.0 / 0.0",
                "-1.0 / 0.0",
                "-0.0",
                "1.0f32 / 0.0f32",
                "0.0",
                "0.1",
            ]
            .map(|v| format!("{ty}({v})")),
        );
    }
    for n in [f32::from_bits(1), f32::MIN_POSITIVE, 0.5, 1.0, f32::MAX] {
        let x = f64::from(n);
        let values = [
            x.next_down(),
            x,
            x.next_up(),
            -x.next_down(),
            -x,
            -x.next_up(),
        ];
        compare("f32", &values.map(|v| format!("f32({v:?})")));
    }
}

#[test]
fn protected_arithmetic_agrees_with_wide_integer_results() {
    use cerune_lang::types::IntegerType;
    for ty in IntegerType::ALL {
        let name = ty.name();
        let (min, max) = (ty.minimum(), ty.maximum());
        let bits = i128::from(ty.bit_width());
        let mut source = format!(
            r#"import "std:runtime" as rt;
fn show(r:rt::result::Result<{name},rt::Stop>)->void {{
    match r {{
        rt::result::Result::<{name},rt::Stop>::Ok {{value:n}} => {{ print(n); }},
        rt::result::Result::<{name},rt::Stop>::Err {{error:e}} => {{ print(e.code); }},
    }}
}}
fn test(a:{name}, b:{name})->void {{
    show(rt::attempt::<{name}>(a + b));
    show(rt::attempt::<{name}>(a - b));
    show(rt::attempt::<{name}>(a * b));
    show(rt::attempt::<{name}>(a << b));
    show(rt::attempt::<{name}>(a >> b));
    show(rt::attempt::<{name}>((~a & b) | (a ^ b)));
}}
"#
        );
        let mut expected = String::new();
        let values = [
            min,
            min + 1,
            min / 2 - 1,
            min / 2,
            -3,
            -2,
            -1,
            0,
            1,
            2,
            3,
            bits - 1,
            bits,
            max / 2,
            max / 2 + 1,
            max - 1,
            max,
        ];
        for a in values.into_iter().filter(|n| ty.contains(*n)) {
            for b in values.into_iter().filter(|n| ty.contains(*n)) {
                source.push_str(&format!("test({a},{b});\n"));
                let invalid = !(0..bits).contains(&b);
                for (op, result) in [
                    Some(a + b),
                    Some(a - b),
                    a.checked_mul(b),
                    (!invalid).then(|| a << b),
                    (!invalid).then(|| a >> b),
                    Some((!a & b) | (a ^ b)),
                ]
                .into_iter()
                .enumerate()
                {
                    match result {
                        Some(n) if ty.contains(n) => expected.push_str(&n.to_string()),
                        None if matches!(op, 3 | 4) => expected.push_str("invalid-shift-count"),
                        _ => expected.push_str("integer-overflow"),
                    }
                    expected.push('\n');
                }
            }
        }
        assert_eq!(run_vm(&source).unwrap(), expected, "{name}");
        assert_eq!(cerune_lang::run_ir(&source).unwrap(), expected, "{name}");
    }
}

#[test]
fn captures_checked_integer_operations_across_widths() {
    let mut source = String::from(
        r#"import "std:runtime" as rt;
fn show<T>(outcome: rt::result::Result<T, rt::Stop>) -> void {
    match outcome {
        rt::result::Result::<T, rt::Stop>::Ok { value: n } => { print(n); },
        rt::result::Result::<T, rt::Stop>::Err { error: e } => { print(e.code); },
    }
}
"#,
    );
    let mut expected = String::new();
    for width in [8, 16, 32, 64] {
        let signed = format!("i{width}");
        let unsigned = format!("u{width}");
        let min = -(1i128 << (width - 1));
        let max = (1u128 << width) - 1;
        source.push_str(&format!("low{width}: {signed} = {min};\n"));
        for (ty, expr, value) in [
            (
                &signed,
                format!("low{width} / -1"),
                "division-overflow".to_owned(),
            ),
            (&signed, format!("low{width} % -1"), "0".to_owned()),
            (
                &signed,
                format!("-low{width}"),
                "integer-overflow".to_owned(),
            ),
            (
                &unsigned,
                format!("{unsigned}(low{width})"),
                "integer-conversion-out-of-range".to_owned(),
            ),
            (
                &signed,
                format!("convert<{signed}>({max}{unsigned})"),
                "integer-conversion-out-of-range".to_owned(),
            ),
            (
                &signed,
                format!("convert<{signed}>({}{unsigned})", max / 2),
                (max / 2).to_string(),
            ),
            (
                &unsigned,
                format!("convert<{unsigned}>(0{signed})"),
                "0".to_owned(),
            ),
            (&unsigned, format!("{max}{unsigned} / 1"), max.to_string()),
            (
                &unsigned,
                format!("{max}{unsigned} % 0"),
                "remainder-by-zero".to_owned(),
            ),
        ] {
            source.push_str(&format!("show::<{ty}>(rt::attempt::<{ty}>({expr}));\n"));
            expected.push_str(&format!("{value}\n"));
        }
    }
    assert_eq!(run_vm(&source).unwrap(), expected);
    assert_eq!(cerune_lang::run_ir(&source).unwrap(), expected);
}

#[test]
fn captured_calls_forward_the_leaf_origin_before_evaluating_the_next_argument() {
    let source = r#"import "std:runtime" as rt;
fn leaf(d:i8)->i8 { print("leaf"); return 8i8 / d; }
fn right()->i8 { print("right"); return 1i8; }
fn combine(a:i8,b:i8)->i64 { print("combine"); return 15; }
fn outer(d:i8)->i64 { print("outer"); return combine(leaf(d),right()); }
print(outer(2));
match rt::attempt::<i64>(outer(0)) {
    rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<i64,rt::Stop>::Err {error:e} => {
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    },
}
print(outer(0));"#;
    let hir = compile_to_ir(source).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
    let direct = cerune_lang::ir_executor::run(&hir).unwrap_err();
    let failure = direct.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "division-by-zero");
    assert_eq!(&source[failure.span.start()..failure.span.end()], "8i8 / d");
    let expected = format!(
        "outer\nleaf\nright\ncombine\n15\nouter\nleaf\ndivision-by-zero\n{}\n{}\n{}\n{}\nouter\nleaf\n",
        failure.node_id.0,
        failure.span.source_id().index(),
        failure.span.start(),
        failure.span.end()
    );
    assert_eq!(direct.output(), expected);
    let mir_error = cerune_lang::mir_executor::run(&mir).unwrap_err();
    let ssa_error = cerune_lang::ssa_executor::run(&ssa).unwrap_err();
    assert_eq!(mir_error.runtime_failure(), Some(failure));
    assert_eq!(ssa_error.runtime_failure(), Some(failure));
    assert_eq!(mir_error.output(), expected);
    assert_eq!(ssa_error.output(), expected);
    let cerune_lang::RunError::Execution(vm) = run_vm(source).unwrap_err() else {
        panic!()
    };
    assert_eq!(vm.runtime_failure().unwrap(), failure);
    assert_eq!(vm.vm_error().output(), expected);
}

#[test]
fn local_integer_operations_keep_the_first_failed_site_and_prior_output() {
    for (statement, expression, code) in [
        ("print(i8(-0.0));", "i8(-0.0)", "conversion-negative-zero"),
        ("print(f32(0.0 / 0.0));", "f32(0.0 / 0.0)", "conversion-nan"),
        (
            "print(f64(18446744073709551615u64));",
            "f64(18446744073709551615u64)",
            "conversion-inexact",
        ),
        (
            "print(ceil<u8>(255.25));",
            "ceil<u8>(255.25)",
            "conversion-out-of-range",
        ),
        (
            "print(round<i32>(1.0f32 / 0.0f32));",
            "round<i32>(1.0f32 / 0.0f32)",
            "conversion-not-finite",
        ),
        (
            "print(saturating_round<i64>(f64(1 / 0)));",
            "1 / 0",
            "division-by-zero",
        ),
        (
            "print(u8(-1i64));",
            "u8(-1i64)",
            "integer-conversion-out-of-range",
        ),
        (
            "print(convert<i64>(18446744073709551615u64));",
            "convert<i64>(18446744073709551615u64)",
            "integer-conversion-out-of-range",
        ),
        (
            "mut a:[i64;2] = [11,22]; a[-1] = 8 / 0;",
            "[-1]",
            "array-index-out-of-bounds",
        ),
        (
            "mut a:[i64] = array_copy([11,22]); a[4294967296] = 8 / 0;",
            "[4294967296]",
            "array-index-out-of-bounds",
        ),
        (
            "mut a:[[i64;1]] = array_copy([[9]]); a[1][8 / 0] = 2;",
            "[1]",
            "array-index-out-of-bounds",
        ),
        (
            "mut a:[[i64;1]] = array_copy([[9]]); a[0][1] = 2;",
            "[1]",
            "array-index-out-of-bounds",
        ),
        (
            "mut a:[i64;1] = [9]; a[8 / 0] = 2;",
            "8 / 0",
            "division-by-zero",
        ),
        (
            "mut a:[i64;1] = [9]; a[0] = 8 / 0;",
            "8 / 0",
            "division-by-zero",
        ),
        (
            "mut a:[i64;1] = [9]; for (mut j:i64 = 1; j > 0; j = 0) { a[j] = 3; continue; }",
            "[j]",
            "array-index-out-of-bounds",
        ),
        (
            "a:[i64;2] = [11,22]; print(a[-1]);",
            "a[-1]",
            "array-index-out-of-bounds",
        ),
        (
            "a:[i64] = array_copy([11,22]); print(a[2]);",
            "a[2]",
            "array-index-out-of-bounds",
        ),
        (
            "a:[[i64;1];1] = [[9]]; print(a[1][0]);",
            "a[1]",
            "array-index-out-of-bounds",
        ),
        (
            "a:[[i64;1];1] = [[9]]; print(a[0][1]);",
            "a[0][1]",
            "array-index-out-of-bounds",
        ),
        (
            "a:[i64;1] = [9]; print(a[8 / 0]);",
            "8 / 0",
            "division-by-zero",
        ),
        ("print(u8(8i8 / d));", "8i8 / d", "division-by-zero"),
        ("let v:i8 = 8i8 / d;", "8i8 / d", "division-by-zero"),
        ("v = 15i8 % d;", "15i8 % d", "remainder-by-zero"),
        (
            "if d == 0 && 8i8 / d > 0 { print(1); }",
            "8i8 / d",
            "division-by-zero",
        ),
        (
            "if d != 0 || 8i8 % d == 0 { print(1); }",
            "8i8 % d",
            "remainder-by-zero",
        ),
        (
            "while 8i8 / v > 0 { v = d; continue; }",
            "8i8 / v",
            "division-by-zero",
        ),
        (
            "for (mut i:i8 = 8i8 / d; i > 0; i = 0i8) { break; }",
            "8i8 / d",
            "division-by-zero",
        ),
        (
            "for (mut i:i8 = v; 8i8 / i > 0; i = d) { continue; }",
            "8i8 / i",
            "division-by-zero",
        ),
        (
            "for (mut i:i8 = v; i > 0; i = 8i8 / d) { continue; }",
            "8i8 / d",
            "division-by-zero",
        ),
        ("print(127i8 + 1);", "127i8 + 1", "integer-overflow"),
        ("print(0u64 - 1);", "0u64 - 1", "integer-overflow"),
        (
            "print(-9223372036854775808 * -1);",
            "-9223372036854775808 * -1",
            "integer-overflow",
        ),
        ("print(64i8 << 1);", "64i8 << 1", "integer-overflow"),
        ("print(1u64 << 64);", "1u64 << 64", "invalid-shift-count"),
        ("print(8 >> -1);", "8 >> -1", "invalid-shift-count"),
        ("print(1 + 8 / 0);", "8 / 0", "division-by-zero"),
        (
            "print((127i8 + 1) * (8i8 / d));",
            "(127i8 + 1)",
            "integer-overflow",
        ),
        ("print(-(-128i8));", "-(-128i8)", "integer-overflow"),
    ] {
        let source = format!(
            r#"import "std:runtime" as rt;
fn work(d:i8)->i64 {{
    mut v:i8 = 3i8;
    while true {{
        print(v);
        if d == 0 {{ {statement} }}
        print("done"); break;
    }}
    return 7;
}}
print(work(1));
match rt::attempt::<i64>(work(0)) {{
    rt::result::Result::<i64,rt::Stop>::Ok {{value:v}} => {{print(v);}},
    rt::result::Result::<i64,rt::Stop>::Err {{error:e}} => {{
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    }},
}}
print(work(0));"#
        );
        let hir = compile_to_ir(&source).unwrap();
        let mir = cerune_lang::mir::lower(&hir).unwrap();
        let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
        let direct = cerune_lang::ir_executor::run(&hir).unwrap_err();
        let failure = direct.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), code);
        assert_eq!(
            &source[failure.span.start()..failure.span.end()],
            expression
        );
        let output = format!(
            "3\ndone\n7\n3\n{code}\n{}\n{}\n{}\n{}\n3\n",
            failure.node_id.0,
            failure.span.source_id().index(),
            failure.span.start(),
            failure.span.end()
        );
        assert_eq!(direct.output(), output);
        let mir_err = cerune_lang::mir_executor::run(&mir).unwrap_err();
        let ssa_err = cerune_lang::ssa_executor::run(&ssa).unwrap_err();
        assert_eq!(mir_err.runtime_failure(), Some(failure));
        assert_eq!(ssa_err.runtime_failure(), Some(failure));
        assert_eq!(mir_err.output(), output);
        assert_eq!(ssa_err.output(), output);
        let cerune_lang::RunError::Execution(vm) = run_vm(&source).unwrap_err() else {
            panic!()
        };
        assert_eq!(vm.runtime_failure(), Some(failure));
        assert_eq!(vm.vm_error().output(), output);
    }
}

#[test]
fn protected_recursive_calls_keep_logical_depth_and_the_original_call_sites() {
    let prefix = r#"import "std:runtime" as rt;
fn descend(n:i64)->i64 {
    print(n);
    if n == 1 { return 7; }
    return descend(n / 2);
}
"#;
    let source = format!("{prefix}print(rt::attempt::<i64>(descend(4)));");
    let program = compile_to_ir(&source).unwrap();
    let mir = cerune_lang::mir::lower(&program).unwrap();
    let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
    let bytecode = cerune_lang::bytecode::lower(&program).unwrap();
    let limit = |n| std::num::NonZeroU32::new(n).unwrap();
    let hir = cerune_lang::ir_executor::run_with_call_limit(&program, limit(2)).unwrap_err();
    let failure = hir.call_failure().unwrap();
    let leaf = failure.attempted().origin.unwrap().span;
    assert_eq!(&source[leaf.start()..leaf.end()], "descend(n / 2)");
    assert_eq!(
        failure.attempted().function,
        program
            .function_definitions
            .iter()
            .find(|f| f.name.ends_with("_descend"))
            .unwrap()
            .id
    );
    assert_eq!(hir.output(), "4\n2\n");
    assert_eq!(
        cerune_lang::mir_executor::run_with_call_limit(&mir, limit(2))
            .unwrap_err()
            .call_failure(),
        Some(failure)
    );
    assert_eq!(
        cerune_lang::ssa_executor::run_with_call_limit(&ssa, limit(2))
            .unwrap_err()
            .call_failure(),
        Some(failure)
    );
    assert_eq!(
        cerune_lang::vm::run_with_call_limit(&bytecode, limit(2))
            .unwrap_err()
            .call_failure(),
        Some(failure)
    );
    let expected = "4\n2\n1\nOk{value: 7}\n";
    assert_eq!(
        cerune_lang::ir_executor::run_with_call_limit(&program, limit(3)).unwrap(),
        expected
    );
    assert_eq!(
        cerune_lang::mir_executor::run_with_call_limit(&mir, limit(3)).unwrap(),
        expected
    );
    assert_eq!(
        cerune_lang::ssa_executor::run_with_call_limit(&ssa, limit(3)).unwrap(),
        expected
    );
    assert_eq!(
        cerune_lang::vm::run_with_call_limit(&bytecode, limit(3)).unwrap(),
        expected
    );
}

#[test]
fn generic_records_share_resolved_types_and_preserve_every_use() {
    let source = r#"
        const N:i64=2;
        type Box<T> { value:T }
        enum Maybe<T> { None, Some { value:T } }
        a: Box<[i64; N]> = Box::<[i64; 2]> { value:[3,5] };
        b: Box<[i64; 2]> = a;
        c: Box<Maybe<string>> = Box::<Maybe<string>> { value:Maybe::<string>::None {} };
        print(a == b);
        print(c.value == Maybe::<string>::None {});
    "#;
    let ir = compile_to_ir(source).unwrap();
    assert_eq!(ir.type_definitions.len(), 3);
    let origin = ir
        .type_definitions
        .iter()
        .filter_map(|t| t.generic_origin.as_ref())
        .find(|o| o.template == "Box" && o.arguments == ["[i64; 2]"])
        .unwrap();
    assert_eq!(origin.calls.len(), 3);
    assert!(source[origin.definition.start()..origin.definition.end()].starts_with("type Box<T>"));
    assert!(origin.calls.iter().all(|c| c.argument_spans.len() == 1));
    let ast = compile(source).unwrap();
    let model = cerune_lang::semantic::analyze(&ast).unwrap();
    for index in 0..3 {
        let cerune_lang::ast::StmtKind::Binding {
            type_spec: cerune_lang::ast::TypeSpec::Explicit(ty),
            name,
            ..
        } = &ast.statement(index).kind
        else {
            panic!()
        };
        assert_eq!(model.resolve_type_ref(ty).unwrap(), model.bindings[name].ty);
    }
    let fmt = |s| cerune_lang::format::format(s, cerune_lang::format::LetStyle::Preserve).unwrap();
    let formatted = fmt(source);
    assert!(formatted.contains("Box::<Maybe<string>>"));
    assert_eq!(fmt(&formatted), formatted);
    assert_eq!(run_vm(&formatted).unwrap(), "true\ntrue\n");
}

#[test]
fn defaults_in_generic_records_can_request_more_functions_and_types() {
    let source = r#"
        type Box<T> { value:T }
        fn tag<T>() -> i64 { print("tag"); return (Box::<i64>{value:7}).value; }
        type Entry<T> { item:T, id:i64=tag::<T>() }
        entry: = Entry::<string> {item:"海"};
        next: = Entry::<string> {..entry,item:"空"};
        print(next.id);
        print(entry.item);
    "#;
    assert_eq!(run_vm(source).unwrap(), "tag\n7\n海\n");
}

#[test]
fn invalid_generic_records_are_rejected_before_execution() {
    for suffix in [
        "type Other<T>{item:T,item:i64}",
        "enum Maybe<T>{None,Some{value:T}} x: = Maybe::<i64>{};",
        "type Loop<T>{item:Loop<T>} fn fail(v:Loop<i64>)->void{}",
        "type Other<const N:i64>{item:[i64;N]}",
        "x: Box = Box::<i64>{value:1};",
        "x: Box<i64> = Box{value:1};",
        "x: Box<bool> = Box::<i64>{value:1};",
        "x: = Box::<i64, bool>{value:1};",
        "x: = Box::<Missing>{value:1};",
        "x: = Box::<i64>{value:true};",
        "x: = Box::<i64>{};",
        "x: = Box::<i64>::Some{value:1};",
        "type Loop<T> {value:Loop<[T]>} fn f(x:Loop<i64>)->void{}",
    ] {
        assert!(
            compile_to_ir(&format!("type Box<T>{{value:T}} {suffix}")).is_err(),
            "{suffix}"
        );
    }
}

#[test]
fn record_errors_point_to_the_bad_field_value() {
    let source = r#"type Box<T> { value:T }
answer: = Box::<string> { value: false };"#;
    let error = compile_to_ir(source).unwrap_err();
    let span = error.primary_span().unwrap();
    assert_eq!(&source[span.start()..span.end()], "false", "{error:?}");
}
