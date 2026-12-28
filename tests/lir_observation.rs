#[path = "support/example_compilation.rs"]
mod example_compilation;

use cerune_lang::{
    codegen::x86_64::{self, Target, ir::*, lir},
    compile_to_ir, mir,
};
fn module(source: &str, target: Target) -> Module {
    x86_64::lower_mir(
        &mir::lower(&compile_to_ir(source).unwrap()).unwrap(),
        target,
    )
    .unwrap()
}
const TARGETS: [Target; 2] = [Target::X86_64PcWindowsMsvc, Target::X86_64UnknownLinuxGnu];

#[test]
fn examples_have_deterministic_lir_and_machine_generation() {
    fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|e| e == "ceru") {
                out.push(p);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = vec![];
    files(&root.join("examples"), &mut all);
    all.sort();
    let mut count = 0;
    for file in all {
        if file.parent() == Some(root.join("examples/source_files").as_path()) {
            continue;
        }
        let compilation = example_compilation::load(&file);
        let tcp_example = file.ends_with("network/echo.ceru")
            || file.ends_with("sqlite/app/tcp_blob.ceru")
            || file.ends_with("sqlite/app/checked_packet.ceru");
        let hir = compilation.to_ir().unwrap();
        let original = mir::lower(&hir).unwrap();
        let ssa = mir::ssa::construct(&original).unwrap();
        let lowered = mir::ssa::lower(&ssa).unwrap();
        let mut unsupported = None;
        let mut clock_site = None;
        for p in [&original, &lowered.program] {
            for target in TARGETS {
                let result = x86_64::lower_mir(p, target);
                if file.ends_with("network/async_echo.ceru")
                    || file.ends_with("network/scoped_receive.ceru")
                    || file.ends_with("process_execution/async_registered.ceru")
                {
                    let error = result.unwrap_err();
                    assert_eq!(
                        error.message(),
                        "Native cannot execute asynchronous tasks yet"
                    );
                    let span = error.primary_span().expect("task source location");
                    assert_eq!(*unsupported.get_or_insert(span), span);
                    continue;
                }
                if file.parent() == Some(root.join("examples/ffi").as_path()) {
                    let error = result.unwrap_err();
                    assert_eq!(
                        error.message(),
                        "Native cannot call registered C functions yet"
                    );
                    let span = error.primary_span().expect("FFI source location");
                    if let Some(f) = hir
                        .function_definitions
                        .iter()
                        .find(|f| f.external.is_some())
                    {
                        assert_eq!(span, f.span);
                    }
                    assert_eq!(*unsupported.get_or_insert(span), span);
                    continue;
                }
                let m = result.unwrap_or_else(|e| panic!("{} {target:?}: {e:?}", file.display()));
                let before = m.clone();
                let text = lir::emit(&m).unwrap();
                assert_eq!(
                    text,
                    lir::emit(&x86_64::lower_mir(p, target).unwrap()).unwrap()
                );
                assert_eq!(m, before);
                if file.ends_with("time/elapsed.ceru") {
                    // Both source calls enter the same std:time function.
                    let reads = m
                        .functions
                        .iter()
                        .flat_map(|f| f.instructions.iter().zip(&f.origins))
                        .filter_map(|(op, origin)| {
                            matches!(op, Instruction::MonotonicNs).then_some(*origin)
                        })
                        .collect::<Vec<_>>();
                    assert!(
                        matches!(reads.as_slice(), [Origin::Source { .. }]),
                        "{reads:?}"
                    );
                    assert_eq!(*clock_site.get_or_insert(reads[0]), reads[0]);
                    assert!(text.contains("MonotonicNs"));
                    let asm = x86_64::emit_asm_from_lir(&m, true).unwrap();
                    assert!(asm.contains("cerune_clock_v1_read"));
                    let object = x86_64::emit_object_from_lir(&m, true).unwrap();
                    let symbol = b"cerune_clock_v1_read";
                    assert!(object.windows(symbol.len()).any(|bytes| bytes == symbol));
                }
                if file.ends_with("network/https.ceru") {
                    assert!(text.contains("Tcp { operation: HttpsGet,"));
                }
                if file.ends_with("network/tls.ceru") {
                    assert!(text.contains("Tcp { operation: ConnectTls,"));
                }
                if tcp_example {
                    for operation in ["Connect", "Send", "Receive", "ReceiveExact", "Disconnect"] {
                        assert!(
                            text.contains(&format!("Tcp {{ operation: {operation},")),
                            "{operation}"
                        );
                    }
                    assert!(!x86_64::emit_object_from_lir(&m, true).unwrap().is_empty());
                }
                assert_eq!(
                    x86_64::emit_asm_from_lir(&m, true).unwrap(),
                    x86_64::emit_asm_from_mir(p, target, true).unwrap()
                );
            }
        }
        if unsupported.is_none() {
            count += 1;
        }
    }
    eprintln!("validated {count} runnable examples, both targets, baseline and SSA");
    assert!(count >= 120);
}

fn rejects(mut m: Module, change: impl FnOnce(&mut Module), expected: &str) {
    change(&mut m);
    let error = lir::emit(&m).unwrap_err();
    assert!(error.message().contains(expected), "{error:?}");
    assert!(x86_64::emit_asm_from_lir(&m, true).is_err());
    assert!(x86_64::emit_object_from_lir(&m, true).is_err());
}
fn append(m: &mut Module, i: Instruction) {
    m.instructions.push(i);
    m.origins.push(Origin::Synthetic);
    m.mir_origins.push(None);
}

#[test]
fn checked_i64_operations_require_their_checks_and_origins() {
    use Instruction::*;
    for target in TARGETS {
        let source =
            "mut n: i64 = 5; n = n + 1; n = n - 2; n = n * 3; n = -n; n = n / 2; print(n);";
        let m = module(source, target);
        let mut pairs = 0;
        for (index, op) in m.instructions.iter().enumerate() {
            match op {
                NegI64 | I64Binary(_) => {
                    pairs += 1;
                    assert!(matches!(m.instructions[index + 1], TrapIfOverflow(_)));
                    rejects(
                        m.clone(),
                        |m| m.instructions[index + 1] = ObserveOnly,
                        "overflow check",
                    );
                    rejects(
                        m.clone(),
                        |m| m.instructions[index] = ObserveOnly,
                        "overflow check",
                    );
                    rejects(
                        m.clone(),
                        |m| {
                            m.origins[index + 1] = Origin::Synthetic;
                            m.mir_origins[index + 1] = None;
                        },
                        "arithmetic origin",
                    );
                }
                TrapIfInvalidI64Division(_) => {
                    rejects(
                        m.clone(),
                        |m| m.instructions.swap(index + 1, index + 2),
                        "division",
                    );
                    rejects(
                        m.clone(),
                        |m| m.mir_origins[index + 2] = None,
                        "arithmetic origin",
                    );
                    for offset in 0..3 {
                        rejects(
                            m.clone(),
                            |m| m.instructions[index + offset] = ObserveOnly,
                            "division",
                        );
                    }
                    rejects(
                        m.clone(),
                        |m| m.instructions[index] = I64Binary(BinaryOp::Divide),
                        "division",
                    );
                }
                _ => {}
            }
        }
        assert_eq!(pairs, 4);
        assert!(m.instructions.iter().any(|op| matches!(op, DivideRaxByRcx)));
    }
}

#[test]
fn floating_point_loads_match_width_and_id_in_main_and_functions() {
    for target in TARGETS {
        let mut m = module("fn f() -> f64 { return 1.25; } print(f());", target);
        let [FloatConstant::F64 { id, .. }] = m.float_constants[..] else {
            panic!("expected one f64 constant");
        };
        // An f32 label can use the same number as the function's f64 label.
        // The f64 label must still resolve after it moves down the list.
        m.float_constants
            .insert(0, FloatConstant::F32 { id, bits: 0 });
        append(&mut m, Instruction::LoadF32Constant(id));
        lir::validate(&m).unwrap();
        rejects(
            m.clone(),
            |m| {
                m.float_constants.remove(0);
            },
            "missing f32 constant",
        );
        rejects(m, |m| m.float_constants.truncate(1), "missing f64 constant");
    }
}

#[test]
fn rejects_invalid_references_origins_frames_and_abi_before_emitting() {
    for target in TARGETS {
        let m = module(
            "fn f(a: i64)->i64{return a;} print(f(1)); print(1.5); print(\"日本語\\0\\r\\n\");",
            target,
        );
        rejects(
            m.clone(),
            |m| {
                m.origins.pop();
            },
            "lengths differ",
        );
        rejects(
            m.clone(),
            |m| {
                m.mir_origins.pop();
            },
            "lengths differ",
        );
        rejects(m.clone(), |m| m.functions[0].id = 10, "IDs");
        rejects(m.clone(), |m| m.frame_size = 1, "aligned");
        rejects(
            m.clone(),
            |m| append(m, Instruction::Jump(usize::MAX)),
            "branch",
        );
        rejects(
            m.clone(),
            |m| {
                append(
                    m,
                    Instruction::Label {
                        id: 0,
                        name: "duplicate",
                    },
                )
            },
            "duplicate block",
        );
        rejects(
            m.clone(),
            |m| append(m, Instruction::LoadI64FromStack(0)),
            "stack operand",
        );
        rejects(
            m.clone(),
            |m| append(m, Instruction::LoadI64FromStack(isize::MIN)),
            "stack operand",
        );
        rejects(
            m.clone(),
            |m| {
                let o = -(m.frame_size as isize) - 8;
                append(m, Instruction::LoadI64FromStack(o));
            },
            "stack operand",
        );
        rejects(
            m.clone(),
            |m| {
                append(
                    m,
                    Instruction::CopyFromPointer {
                        pointer_offset: -8,
                        destination_offset: -8,
                        slots: usize::MAX,
                    },
                )
            },
            "stack operand",
        );
        rejects(
            m.clone(),
            |m| append(m, Instruction::LoadStringConstant(usize::MAX)),
            "string constant",
        );
        rejects(
            m.clone(),
            |m| append(m, Instruction::LoadF32Constant(usize::MAX)),
            "f32 constant",
        );
        rejects(
            m.clone(),
            |m| {
                m.float_constants.push(m.float_constants[0].clone());
            },
            "duplicate float",
        );
        rejects(
            m.clone(),
            |m| {
                append(
                    m,
                    Instruction::Call {
                        function_id: 7,
                        arguments: vec![],
                        aggregate_result_offset: None,
                    },
                )
            },
            "callee",
        );
        rejects(
            m.clone(),
            |m| {
                append(
                    m,
                    Instruction::StoreParameter {
                        location: ArgumentLocation::Register(99),
                        ty: Type::I64,
                        offset: -8,
                    },
                )
            },
            "ABI",
        );
        rejects(
            m.clone(),
            |m| {
                append(
                    m,
                    Instruction::StoreParameter {
                        location: ArgumentLocation::Stack(1),
                        ty: Type::I64,
                        offset: -8,
                    },
                )
            },
            "ABI",
        );
        rejects(
            m.clone(),
            |m| {
                let n = m
                    .mir_origins
                    .iter()
                    .position(|o| o.is_some_and(|o| o.origin.source().is_some()))
                    .unwrap();
                m.origins[n] = Origin::Synthetic;
            },
            "origins disagree",
        );
        rejects(
            m.clone(),
            |m| {
                for _ in 0..2 {
                    append(m, Instruction::NegI64);
                    append(m, Instruction::TrapIfOverflow(999));
                }
            },
            "helper",
        );
        rejects(m.clone(), |m| m.uses_strings = false, "string runtime");
        rejects(
            m.clone(),
            |m| {
                append(
                    m,
                    Instruction::Output {
                        kind: "i64",
                        newline: true,
                    },
                )
            },
            "source origin",
        );
        rejects(
            m.clone(),
            |m| {
                m.uses_write = true;
                append(
                    m,
                    Instruction::Output {
                        kind: "invalid",
                        newline: false,
                    },
                );
                *m.origins.last_mut().unwrap() = m
                    .origins
                    .iter()
                    .copied()
                    .find(|o| matches!(o, Origin::Source { .. }))
                    .unwrap();
            },
            "write kind",
        );
        rejects(m.clone(), |m| m.uses_write = false, "write runtime");
        rejects(
            m.clone(),
            |m| append(m, Instruction::ArrayLength),
            "array runtime",
        );
        rejects(
            m.clone(),
            |m| append(m, Instruction::StringManage { retain: true }),
            "string heap runtime",
        );
        if target == Target::X86_64PcWindowsMsvc {
            rejects(
                m.clone(),
                |m| {
                    let offset = -(m.frame_size as isize);
                    append(m, Instruction::StoreI64ToStack(offset));
                },
                "overlaps",
            );
        }
        let text = lir::emit(&m).unwrap();
        assert!(text.contains("日本語\\0\\r\\n"));
        assert!(text.contains("source_id") && text.contains("MirOrigin"));
    }
}

#[test]
fn target_changes_abi_and_lir_snapshot_drives_native_without_relowering() {
    let source = include_str!("../examples/ir_stages/lir_layout.ceru");
    let windows = module(source, TARGETS[0]);
    let linux = module(source, TARGETS[1]);
    let win = lir::emit(&windows).unwrap();
    let lin = lir::emit(&linux).unwrap();
    assert_ne!(win, lin);
    assert!(win.contains("Stack(32)") && lin.contains("Stack(0)"));
    assert!(win.contains("StoreAggregateReturnPointer") && win.contains("CopyToAggregateReturn"));
    for target in TARGETS {
        let mut m = module("print(1);", target);
        *m.instructions
            .iter_mut()
            .find(|i| matches!(i, Instruction::MovI64ImmediateToRax(1)))
            .unwrap() = Instruction::MovI64ImmediateToRax(42);
        assert!(lir::emit(&m).unwrap().contains("MovI64ImmediateToRax(42)"));
        assert!(
            x86_64::emit_asm_from_lir(&m, false)
                .unwrap()
                .contains("movabsq $42, %rax")
        );
        assert!(!x86_64::emit_object_from_lir(&m, true).unwrap().is_empty());
    }
}

#[path = "lir_observation/process.rs"]
mod process;

#[path = "lir_observation/database.rs"]
mod database;

#[test]
fn tcp_instructions_keep_the_operation_and_origin_from_mir() {
    let compiled =
        cerune_lang::modules::from_source(include_str!("../examples/sqlite/app/tcp_blob.ceru"))
            .unwrap();
    let baseline = mir::lower(&compiled.to_ir().unwrap()).unwrap();
    let ssa = mir::ssa::lower(&mir::ssa::construct(&baseline).unwrap()).unwrap();
    for program in [&baseline, &ssa.program] {
        for target in TARGETS {
            let native = x86_64::lower_mir(program, target).unwrap();
            let mut seen = Vec::new();
            for (mf, nf) in program.functions.iter().zip(&native.functions) {
                for (i, instruction) in nf.instructions.iter().enumerate() {
                    let Instruction::Tcp {
                        operation,
                        outcome_type,
                        ..
                    } = instruction
                    else {
                        continue;
                    };
                    let origin = nf.mir_origins[i].unwrap();
                    let block = &mf.blocks[origin.block.0];
                    let mi = block
                        .instructions
                        .iter()
                        .find(|mi| Some(mi.id) == origin.instruction)
                        .unwrap();
                    let mir::InstructionKind::Assign {
                        value:
                            mir::Operation::Tcp {
                                operation: expected,
                                outcome_type: ty,
                                ..
                            },
                        ..
                    } = &mi.kind
                    else {
                        panic!("TCP instruction must refer to its MIR operation")
                    };
                    assert_eq!((operation, outcome_type), (expected, ty));
                    let source = mi.origin.source().unwrap();
                    assert_eq!(
                        nf.origins[i],
                        Origin::Source {
                            node_id: source.node_id,
                            span: source.span
                        }
                    );
                    seen.push(compiled.sources.slice(source.span).unwrap());
                }
            }
            seen.sort_unstable();
            assert_eq!(
                seen,
                [
                    "__cerune_tcp_connect(name)",
                    "__cerune_tcp_connect_tls(name)",
                    "__cerune_tcp_disconnect(name)",
                    "__cerune_tcp_receive(name, max)",
                    "__cerune_tcp_receive_exact(name, count)",
                    "__cerune_tcp_send(name, bytes)",
                ]
            );
        }
    }
}

#[test]
fn tcp_snapshot_rejects_missing_counts_invalid_outcomes_and_overlapping_slots() {
    use cerune_lang::runtime::net::Operation;
    let source = include_str!("../examples/network/echo.ceru");
    fn receive(m: &mut Module) -> &mut Instruction {
        m.functions
            .iter_mut()
            .flat_map(|f| &mut f.instructions)
            .find(|i| {
                matches!(
                    i,
                    Instruction::Tcp {
                        operation: Operation::ReceiveExact,
                        ..
                    }
                )
            })
            .unwrap()
    }
    for target in TARGETS {
        let m = module(source, target);
        rejects(
            m.clone(),
            |m| {
                if let Instruction::Tcp {
                    argument_offset, ..
                } = receive(m)
                {
                    *argument_offset = None;
                }
            },
            "invalid TCP operands",
        );
        rejects(
            m.clone(),
            |m| {
                if let Instruction::Tcp {
                    argument_offset, ..
                } = receive(m)
                {
                    *argument_offset = Some(isize::MIN);
                }
            },
            "stack operand",
        );
        rejects(
            m.clone(),
            |m| {
                if let Instruction::Tcp {
                    argument_offset,
                    outcome_offset,
                    ..
                } = receive(m)
                {
                    *argument_offset = Some(*outcome_offset - 8);
                }
            },
            "TCP operand overlaps outcome",
        );
        rejects(
            m.clone(),
            |m| {
                if let Instruction::Tcp { outcome_type, .. } = receive(m) {
                    *outcome_type = cerune_lang::ir::TypeId(usize::MAX);
                }
            },
            "invalid TCP outcome type",
        );
        rejects(
            m,
            |m| {
                let status = m
                    .types
                    .iter_mut()
                    .find(|t| {
                        t.variants
                            .as_ref()
                            .is_some_and(|v| v.iter().any(|s| s == "TimedOut"))
                    })
                    .unwrap();
                status
                    .variants
                    .as_mut()
                    .unwrap()
                    .retain(|v| v != "TimedOut");
            },
            "invalid TCP outcome type",
        );
    }
}
