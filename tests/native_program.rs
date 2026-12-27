use cerune_lang::codegen::x86_64::{self as native, Target};
use sashimi_assembler::program::{EntryKind, Section};

#[test]
fn typed_program_keeps_every_lir_origin_and_observation_does_not_change_objects() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/modules/main.ceru");
    let hir = cerune_lang::modules::load(&source)
        .unwrap()
        .to_ir()
        .unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    for target in [Target::X86_64PcWindowsMsvc, Target::X86_64UnknownLinuxGnu] {
        let mut lir = native::lower_mir(&mir, target).unwrap();
        let source = lir
            .origins
            .iter()
            .copied()
            .find(|o| matches!(o, native::ir::Origin::Source { .. }))
            .unwrap();
        let observed = lir.instructions.len();
        lir.instructions.push(native::ir::Instruction::ObserveOnly);
        lir.origins.push(source);
        lir.mir_origins.push(None);
        for annotate in [false, true] {
            let program = native::build_program_from_lir(&lir, annotate).unwrap();
            let snapshot = program.program().clone();
            let before = program.assemble().unwrap();
            let asm = program.render_asm().unwrap();
            assert_eq!(snapshot, *program.program());
            assert_eq!(before, program.assemble().unwrap());
            assert_eq!(
                before.object,
                native::emit_object_from_lir(&lir, annotate).unwrap()
            );
            assert_eq!(asm, native::emit_asm_from_lir(&lir, annotate).unwrap());
            assert_eq!(
                program.origins().len(),
                lir.instructions.len()
                    + lir
                        .functions
                        .iter()
                        .map(|f| f.instructions.len())
                        .sum::<usize>()
            );
            let mut source_ids = std::collections::BTreeSet::new();
            for (id, origin) in program.origins().iter().enumerate() {
                let (expected_source, expected_mir) = if let Some(function) = origin.function {
                    (
                        lir.functions[function].origins[origin.instruction],
                        lir.functions[function].mir_origins[origin.instruction],
                    )
                } else {
                    (
                        lir.origins[origin.instruction],
                        lir.mir_origins[origin.instruction],
                    )
                };
                assert_eq!(origin.source, expected_source);
                assert_eq!(origin.mir, expected_mir);
                if let native::ir::Origin::Source { span, .. } = origin.source {
                    source_ids.insert(span.source_id().record_field());
                }
                let entries: Vec<_> = before
                    .entries
                    .iter()
                    .filter(|e| e.provenance.origins.iter().any(|o| o.0 == id as u64))
                    .collect();
                assert!(
                    !entries.is_empty(),
                    "LIR operation must retain at least a zero-byte marker"
                );
                if origin.function.is_none() && origin.instruction == observed {
                    assert!(entries.iter().all(|e| {
                        e.range
                            .is_some_and(|r| r.section == Section::Text && r.start == r.end)
                    }));
                    assert!(
                        entries
                            .iter()
                            .any(|e| matches!(snapshot.entries[e.entry.0].kind, EntryKind::Marker))
                    );
                }
            }
            assert!(
                source_ids.len() > 1,
                "module SourceId must not collapse into the entry source"
            );
            for entry in &before.entries {
                for id in &entry.provenance.origins {
                    assert!((id.0 as usize) < program.origins().len());
                }
            }
            let main = snapshot
                .symbols
                .iter()
                .position(|s| s.name == "main")
                .unwrap();
            let entry = snapshot
                .entries
                .iter()
                .position(|e| {
                    e.kind == EntryKind::Label(sashimi_assembler::program::SymbolId(main))
                })
                .unwrap();
            assert!(
                snapshot.entries[entry..]
                    .iter()
                    .take_while(|e| !matches!(e.kind, EntryKind::Marker))
                    .all(|e| e.provenance.synthetic && e.provenance.origins.is_empty())
            );
            let failure_data: Vec<_> = snapshot.entries.iter().filter(|e| matches!(&e.kind, EntryKind::CString(s) if s.starts_with(" node=") || s.starts_with("cerune: runtime-v1"))).collect();
            assert!(!failure_data.is_empty());
            assert!(
                failure_data
                    .iter()
                    .all(|e| !e.provenance.synthetic && !e.provenance.origins.is_empty())
            );
            assert!(
                before
                    .references
                    .iter()
                    .any(|r| !before.entries[r.entry.0].provenance.origins.is_empty())
            );
        }
    }
}

#[test]
fn external_streams_and_trace_callbacks_keep_their_address_and_origin() {
    use sashimi_assembler::program::ReferenceKind::{CoffRel32, ElfGotPcRel, ElfPlt32};
    let source = r#"import "std:net::tcp" as tcp;
                    import "std:db::run" as database;
                    flush();"#;
    let hir = cerune_lang::compile_to_ir(source).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    for target in [Target::X86_64UnknownLinuxGnu, Target::X86_64PcWindowsMsvc] {
        let linux = target == Target::X86_64UnknownLinuxGnu;
        let lir =
            native::lower_mir_with_call_limit(&mir, target, std::num::NonZeroU32::MIN).unwrap();
        for trace in [false, true] {
            let program = native::build_program_for_execution(&lir, true, trace).unwrap();
            let artifact = program.assemble().unwrap();
            let asm = program.render_asm().unwrap();
            assert_eq!(program.assemble().unwrap(), artifact);
            let references = |name: &str| {
                artifact
                    .references
                    .iter()
                    .filter(|r| program.program().symbols[r.symbol.0].name == name)
                    .collect::<Vec<_>>()
            };
            for name in ["cerune_tcp_v1_trace_row", "cerune_db_v1_trace_rows"] {
                let refs = references(name);
                assert_eq!(!refs.is_empty(), trace, "{target:?} {name}");
                for r in refs {
                    assert_eq!(r.kind, if linux { ElfGotPcRel } else { CoffRel32 });
                    assert_eq!(r.addend, -4);
                }
            }
            let stderr = references("stderr");
            let stdout = references("stdout");
            if linux {
                assert_eq!(stderr.len(), 2);
                assert_eq!(stdout.len(), 1);
                for r in stderr.iter().chain(&stdout) {
                    assert_eq!(r.kind, ElfGotPcRel);
                    assert_eq!(r.addend, -4);
                    let entry = r.entry.0;
                    assert_eq!(
                        artifact.entries[entry].provenance,
                        artifact.entries[entry + 1].provenance
                    );
                }
                assert!(artifact.entries[stderr[0].entry.0].provenance.synthetic);
                let origins = &artifact.entries[stdout[0].entry.0].provenance.origins;
                assert!(matches!(
                    program.origins()[origins[0].0 as usize].source,
                    native::ir::Origin::Source { .. }
                ));
                assert!(asm.contains("movq stdout@GOTPCREL(%rip), %rdi\n  movq 0(%rdi), %rdi"));
                assert!(references("fflush").iter().any(|r| r.kind == ElfPlt32));
            } else {
                assert!(stderr.is_empty() && stdout.is_empty());
                assert!(!asm.contains("@GOTPCREL"));
            }
        }
    }
}

#[test]
fn forwarding_retains_lir_ids_and_zero_byte_origins_on_both_targets() {
    let src = include_str!("../experiments/timing/registers.ceru");
    let hir = cerune_lang::compile_to_ir(src).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    for target in [Target::X86_64PcWindowsMsvc, Target::X86_64UnknownLinuxGnu] {
        let lir = native::lower_mir(&mir, target).unwrap();
        let original = lir.clone();
        for annotate in [false, true] {
            for trace in [false, true] {
                let base = native::build_program_for_execution(&lir, annotate, trace).unwrap();
                let selected =
                    native::build_program_with_register_reuse(&lir, annotate, trace).unwrap();
                assert!(base.reused_loads().is_none());
                assert_eq!(base.origins(), selected.origins());
                let reused = selected.reused_loads().unwrap();
                use native::ScalarRegister::*;
                for reg in [Rax, Xmm0F32, Xmm0F64] {
                    assert!(reused.iter().any(|r| r.register == reg));
                }
                let count = |p: &native::NativeProgram| {
                    p.program()
                        .entries
                        .iter()
                        .filter(|e| matches!(e.kind, EntryKind::Instruction(_)))
                        .count()
                };
                assert_eq!(count(&base) - count(&selected), reused.len());
                let artifact = selected.assemble().unwrap();
                for load in reused {
                    assert_eq!(load.store_origin + 1, load.load_origin);
                    let before = &selected.origins()[load.store_origin];
                    let after = &selected.origins()[load.load_origin];
                    assert_eq!(before.function, after.function);
                    assert_eq!(before.instruction + 1, after.instruction);
                    let entries = artifact
                        .entries
                        .iter()
                        .filter(|e| {
                            e.provenance
                                .origins
                                .iter()
                                .any(|o| o.0 == load.load_origin as u64)
                        })
                        .collect::<Vec<_>>();
                    assert!(!entries.is_empty());
                    assert!(entries.iter().all(|e| {
                        e.range
                            .is_some_and(|r| r.section == Section::Text && r.start == r.end)
                    }));
                }
                selected.render_asm().unwrap();
                assert_eq!(artifact, selected.assemble().unwrap());
                assert_eq!(original, lir);
            }
        }
        let mut malformed = lir.clone();
        malformed.functions[0].origins.pop();
        assert!(native::build_program_with_register_reuse(&malformed, true, false).is_err());
    }
}

#[path = "native_build/mod.rs"]
mod native_build;
#[path = "support/native_library.rs"]
mod native_library;
