use super::*;

#[test]
fn database_request_and_result_keep_their_types_and_mir_origin() {
    let hir = cerune_lang::modules::from_source(include_str!("../../examples/sqlite/query.ceru"))
        .unwrap()
        .to_ir()
        .unwrap();
    let baseline = mir::lower(&hir).unwrap();
    let ssa = mir::ssa::construct(&baseline).unwrap();
    let lowered = mir::ssa::lower(&ssa).unwrap();
    for program in [&baseline, &lowered.program] {
        for target in TARGETS {
            let module = x86_64::lower_mir(program, target).unwrap();
            let (f, index) = module
                .functions
                .iter()
                .find_map(|f| {
                    f.instructions
                        .iter()
                        .position(|i| matches!(i, Instruction::DatabaseRun { .. }))
                        .map(|i| (f, i))
                })
                .unwrap();
            let Instruction::DatabaseRun {
                request_offset,
                outcome_offset,
                request_type,
                outcome_type,
            } = f.instructions[index]
            else {
                unreachable!()
            };
            let origin = f.mir_origins[index].unwrap();
            let instruction = program.functions[f.id].blocks[origin.block.0]
                .instructions
                .iter()
                .find(|i| Some(i.id) == origin.instruction)
                .unwrap();
            let mir::InstructionKind::Assign {
                value:
                    mir::Operation::DatabaseRun {
                        request_type: r,
                        outcome_type: o,
                        ..
                    },
                ..
            } = instruction.kind
            else {
                panic!("wrong MIR instruction")
            };
            assert_eq!((request_type, outcome_type), (r, o));
            assert_eq!(instruction.origin, origin.origin);
            assert_eq!(
                origin.origin.source().map(|o| o.span),
                hir.first_database_span()
            );
            assert_ne!(request_offset, outcome_offset);

            let id = f.id;
            rejects(
                module.clone(),
                |m| {
                    let Instruction::DatabaseRun { outcome_offset, .. } =
                        &mut m.functions[id].instructions[index]
                    else {
                        unreachable!()
                    };
                    *outcome_offset = request_offset;
                },
                "overlap",
            );
            rejects(
                module.clone(),
                |m| {
                    let t = m
                        .types
                        .iter_mut()
                        .find(|t| {
                            t.variants
                                .as_ref()
                                .is_some_and(|v| v.first().is_some_and(|s| s == "Null"))
                        })
                        .unwrap();
                    t.variants.as_mut().unwrap().swap(1, 2);
                },
                "database enum",
            );
            rejects(
                module.clone(),
                |m| {
                    let f = m.types[outcome_type.0]
                        .fields
                        .iter_mut()
                        .find(|(_, n, _)| n == "results")
                        .unwrap();
                    f.2 = cerune_lang::ir::Type::String;
                },
                "array of records",
            );
        }
    }
}
