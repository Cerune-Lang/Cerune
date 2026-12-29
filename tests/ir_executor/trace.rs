use cerune_lang::{
    bytecode, compile_to_ir, ir_executor, mir, mir_executor, run_bytecode,
    runtime::trace::{Event, Incomplete},
    ssa_executor,
};

#[test]
fn host_operations_use_the_callers_even_without_a_depth_limit() {
    let source = r#"import "std:process::task" as jobs;
        import "std:ffi" as ffi;
        print(jobs::wait(41u64));
        print(jobs::wait(42u64));
        print(jobs::poll(41u64));
        args: = [ffi::Value::U8 { value: 1u8 }];
        print(ffi::call("test", borrow args).status);
        data: = [1u8];
        print(ffi::call_bytes("test", borrow data, 8u64).status);"#;
    let program = compile_to_ir(source).unwrap();
    let expected = ir_executor::run(&program).unwrap();
    let (result, trace) = ir_executor::run_with_trace(&program, 128);
    assert_eq!(result.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    let actions: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| {
            let (node_id, span) = match event {
                Event::Task(report) => {
                    assert_eq!(report.action, Some(report.origin));
                    (report.origin.node_id, report.origin.span)
                }
                Event::Ffi(report) => (report.origin.node_id, report.origin.span),
                Event::FfiBytes(report) => (report.origin.node_id, report.origin.span),
                _ => return None,
            };
            assert!(
                trace
                    .events()
                    .iter()
                    .any(|event| matches!(event, Event::Call { site, .. }
                if site.node == Some(node_id) && site.span == span))
            );
            Some((span.start(), span.end()))
        })
        .collect();
    let spans = [
        "jobs::wait(41u64)",
        "jobs::wait(42u64)",
        "jobs::poll(41u64)",
        r#"ffi::call("test", borrow args)"#,
        r#"ffi::call_bytes("test", borrow data, 8u64)"#,
    ]
    .map(|expr| {
        let start = source.find(expr).unwrap();
        (start, start + expr.len())
    });
    assert_eq!(actions, spans);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn process_report_identifies_start_without_a_depth_limit() {
    // No registered targets. The denied request still produces a report.
    let config = serde_json::json!({
        "schema": "cerune-process-v1", "platform": std::env::consts::OS,
        "limits": {"arguments":0,"argument_bytes":0,"stdin_bytes":0,"output_bytes":0,
                   "timeout_ms":1,"cleanup_timeout_ms":1},
        "linux_supervisor": if cfg!(target_os="linux") { Some("/unused") } else { None },
        "transfer_bytes":0,"targets":[]
    })
    .to_string();
    let connect = || {
        cerune_lang::runtime::process::configuration::decode(config.as_bytes())
            .unwrap()
            .0
    };
    let source = include_str!("../../examples/process_execution/async_registered.ceru").replace(
        "print(result.report.failure);",
        "print(result.report.origin.start);print(result.report.origin);",
    );
    let ir = compile_to_ir(&source).unwrap();
    let mir = mir::lower(&ir).unwrap();
    let ssa = mir::ssa::construct(&mir).unwrap();
    let vm = bytecode::lower(&ir).unwrap();
    let results = [
        ir_executor::run_with_processes(&ir, &mut connect(), 0).unwrap(),
        mir_executor::run_with_processes(&mir, &mut connect(), 0).unwrap(),
        ssa_executor::run_with_processes(&ssa, &mut connect(), 0).unwrap(),
        cerune_lang::vm::run_with_processes(&vm, &mut connect(), 0).unwrap(),
    ];
    let start = source.find("jobs::start(request)").unwrap();
    assert!(
        results[0].starts_with(&format!("before\n{start}\n")),
        "{results:?}"
    );
    assert!(results.iter().all(|r| r == &results[0]), "{results:?}");
}

#[test]
fn packet_size_calls_build_the_constant_table_and_run_in_the_loop() {
    use cerune_lang::ir::ExprKind;

    let (source, expected) = super::string_cases::constant_cases::PACKET_SIZES;
    let program = compile_to_ir(source).unwrap();
    let table = program
        .constant_definitions
        .iter()
        .find(|constant| constant.name == "TABLE")
        .unwrap();
    let (ExprKind::Array(calls), ExprKind::Array(values)) =
        (&table.initializer.kind, &table.value.kind)
    else {
        panic!("expected a table of packet sizes")
    };
    assert_eq!((calls.len(), values.len()), (4, 4));
    for (payload, size) in [4, 4, 4, 8].into_iter().enumerate() {
        let span = calls[payload].span;
        assert_eq!(
            &source[span.start()..span.end()],
            format!("packet_size({payload})")
        );
        assert_eq!(values[payload].kind, ExprKind::Integer(size));
    }

    let (output, trace) = ir_executor::run_with_trace(&program, 64);
    assert_eq!(output.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    let calls: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::Call { function, site } => {
                assert!(
                    site.span.end() <= table.span.start() || site.span.start() >= table.span.end()
                );
                Some(program.function_definitions[function.0].name.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls, ["packet_size", "block_count"].repeat(4));
}

#[test]
fn packet_offsets_trace_contains_only_the_two_runtime_calls() {
    use cerune_lang::ir::ExprKind;

    let (source, expected) = super::string_cases::constant_cases::PACKET_OFFSETS;
    let program = compile_to_ir(source).unwrap();
    let offsets = program
        .constant_definitions
        .iter()
        .find(|c| c.name == "OFFSETS")
        .unwrap();
    let ExprKind::Call { function_id, .. } = offsets.initializer.kind else {
        panic!()
    };
    assert_eq!(
        &source[offsets.initializer.span.start()..offsets.initializer.span.end()],
        "packet_offsets(SIZES)"
    );
    assert!(offsets.evaluation_steps.is_some());

    let (output, trace) = ir_executor::run_with_trace(&program, 128);
    assert_eq!(output.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    let sites: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::Call { function, site } if *function == function_id => Some(site.span),
            _ => None,
        })
        .collect();
    assert_eq!(sites.len(), 2);
    assert!(sites[0].end() < sites[1].start());
    for span in sites {
        assert_eq!(&source[span.start()..span.end()], "packet_offsets(sizes)");
    }
}

#[test]
fn packet_label_trace_starts_with_the_runtime_comparison() {
    use cerune_lang::ir::ExprKind;

    let (source, expected) = super::string_cases::constant_cases::PACKET_LABELS;
    let program = compile_to_ir(source).unwrap();
    let [_, labels, total] = program.constant_definitions.as_slice() else {
        panic!("expected KINDS, LABELS and TOTAL")
    };
    for (constant, expression) in [
        (labels, "packet_labels(KINDS)"),
        (total, "label_bytes(LABELS)"),
    ] {
        let span = constant.initializer.span;
        assert_eq!(&source[span.start()..span.end()], expression);
        assert!(constant.evaluation_steps.is_some());
    }
    let ExprKind::Array(values) = &labels.value.kind else {
        panic!("expected a fixed array of packet labels")
    };
    assert_eq!(values.len(), 2);
    assert_eq!(values[0].kind, ExprKind::String("東京\0気温".into()));
    assert_eq!(values[1].kind, ExprKind::String("東京\0風".into()));
    assert_eq!(total.value.kind, ExprKind::Integer(23));

    let (output, trace) = ir_executor::run_with_trace(&program, 256);
    assert_eq!(output.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    let calls: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| {
            let Event::Call { function, site } = event else {
                return None;
            };
            let f = &program.function_definitions[function.0];
            f.is_const.then_some((f.name.as_str(), site.span.start()))
        })
        .collect();
    // 同じ呼び出しが初期式と比較式に現れます。後ろの比較式から実行が始まります。
    let comparison = source.rfind("packet_labels(KINDS)").unwrap();
    let item = source.find("packet_label(kind)").unwrap();
    let rain = source.find(r#"packet_label("雨")"#).unwrap();
    assert_eq!(
        calls,
        [
            ("packet_labels", comparison),
            ("packet_label", item),
            ("packet_label", item),
            ("packet_label", rain),
        ]
    );
}

#[test]
fn recursive_example_records_the_executed_path() {
    let source = include_str!("../../examples/recursion/factorial.ceru");
    let program = compile_to_ir(source).unwrap();
    let (output, trace) = ir_executor::run_with_trace(&program, 18);
    assert_eq!(trace.incomplete(), None);
    assert_eq!(output, Ok("120\n1\n".into()));
    let output = output.unwrap();
    assert_eq!(ir_executor::run(&program).unwrap(), output);
    let mir = mir::lower(&program).unwrap();
    assert_eq!(mir_executor::run(&mir).unwrap(), output);
    assert_eq!(
        ssa_executor::run(&mir::ssa::construct(&mir).unwrap()).unwrap(),
        output
    );
    assert_eq!(
        run_bytecode(&bytecode::lower(&program).unwrap()).unwrap(),
        output
    );

    let mut seen = Vec::new();
    for &event in trace.events() {
        let (kind, site) = match event {
            Event::Call { function, site } | Event::Return { function, site } => {
                assert_eq!(program.function_definitions[function.0].name, "factorial");
                (
                    if matches!(event, Event::Call { .. }) {
                        "call"
                    } else {
                        "return"
                    },
                    site,
                )
            }
            Event::Branch { taken, site } => (if taken { "true" } else { "false" }, site),
            Event::Stop(_)
            | Event::HostStop { .. }
            | Event::Database(_)
            | Event::FfiBytes(_)
            | Event::Ffi(_)
            | Event::Clock { .. }
            | Event::Task(_)
            | Event::Tcp(_) => {
                panic!("unexpected event in factorial: {event:?}")
            }
        };
        assert!(site.node.is_some());
        seen.push((kind, &source[site.span.start()..site.span.end()]));
    }
    let inner = ("call", "factorial(n - 1)");
    let no = ("false", "n <= 1");
    let yes = ("true", "n <= 1");
    let base = ("return", "return 1;");
    let recur = ("return", "return n * factorial(n - 1);");
    assert_eq!(
        seen,
        [
            ("call", "factorial(5)"),
            no,
            inner,
            no,
            inner,
            no,
            inner,
            no,
            inner,
            yes,
            base,
            recur,
            recur,
            recur,
            recur,
            ("call", "factorial(0)"),
            yes,
            base
        ]
    );
}

#[test]
fn truncated_traces_preserve_failure_origin_and_prior_output() {
    let source = "// 日本語\r\nfn value()->i64 { print(7); return 1 / 0; } print(false && value() == 0); print(value());";
    let program = compile_to_ir(source).unwrap();
    let expected = ir_executor::run(&program).unwrap_err();
    assert_eq!(expected.output(), "false\n7\n");
    let stop = expected.runtime_failure().unwrap();
    for limit in [0, 1, 2] {
        let (result, trace) = ir_executor::run_with_trace(&program, limit);
        assert_eq!(result.unwrap_err(), expected);
        assert_eq!(trace.events().len(), limit);
        assert_eq!(
            trace.incomplete(),
            (limit < 2).then_some(Incomplete::EventLimit)
        );
        if limit == 2 {
            assert!(matches!(trace.events()[0], Event::Call { .. }));
            assert_eq!(trace.events()[1], Event::Stop(stop));
        }
    }
}

#[test]
fn implicit_entry_and_fallthrough_use_the_function_declaration() {
    let program = compile_to_ir("fn main()->void { print(42); }").unwrap();
    let f = &program.function_definitions[0];
    let (output, trace) = ir_executor::run_with_trace(&program, 2);
    assert_eq!(output.unwrap(), "42\n");
    let site = cerune_lang::runtime::trace::Site {
        node: None,
        span: f.span,
    };
    assert_eq!(
        trace.events(),
        [
            Event::Call {
                function: f.id,
                site
            },
            Event::Return {
                function: f.id,
                site
            }
        ]
    );
}

#[test]
fn zero_limit_without_events_is_a_complete_trace() {
    let program = compile_to_ir("print(7);").unwrap();
    let (output, trace) = ir_executor::run_with_trace(&program, 0);
    assert_eq!(output.unwrap(), "7\n");
    assert_eq!(trace.incomplete(), None);
    assert!(trace.events().is_empty());
}

#[test]
fn call_arguments_finish_left_to_right_before_entry_and_keep_named_origins() {
    let source = "// 日本語\r\nfn arg(n:i64)->i64 {print(n); return n;} fn sum(a:i64,b:i64)->i64 {return a+b;} print(sum(arg(2),arg(3)));";
    let mut sources = cerune_lang::source::SourceMap::new();
    let id = sources.add("order.ceru", source);
    let program = cerune_lang::compile_source_to_ir(sources.get(id).unwrap()).unwrap();
    let (output, trace) = ir_executor::run_with_trace(&program, 6);
    assert_eq!(output.unwrap(), "2\n3\n5\n");
    assert_eq!(trace.incomplete(), None);
    let mut visits = Vec::new();
    for &event in trace.events() {
        let (function, site) = match event {
            Event::Call { function, site } | Event::Return { function, site } => (function, site),
            _ => panic!("unexpected event: {event:?}"),
        };
        assert_eq!(site.span.source_id(), id);
        visits.push((
            program.function_definitions[function.0].name.as_str(),
            &source[site.span.start()..site.span.end()],
        ));
    }
    assert_eq!(
        visits,
        [
            ("arg", "arg(2)"),
            ("arg", "return n;"),
            ("arg", "arg(3)"),
            ("arg", "return n;"),
            ("sum", "sum(arg(2),arg(3))"),
            ("sum", "return a+b;")
        ]
    );
}

#[test]
fn compiler_generated_helpers_do_not_add_calls_to_the_trace() {
    let program = compile_to_ir("values:[i64]=array_copy([1,2]); print(values);").unwrap();
    assert!(
        program
            .function_definitions
            .iter()
            .any(|f| f.lowering.is_some())
    );
    let (result, trace) = ir_executor::run_with_trace(&program, 50);
    assert_eq!(result, ir_executor::run(&program));
    assert!(result.is_ok());
    assert_eq!(trace.incomplete(), None);
    assert!(
        trace
            .events()
            .iter()
            .all(|event| !matches!(event, Event::Call { .. } | Event::Return { .. }))
    );
}
