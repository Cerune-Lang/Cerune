//! Lean経路の設計実験。公開backendや全言語の証明と混同しません。
#[path = "../experiments/lean/emit.rs"]
mod experiment;
#[path = "support/process.rs"]
mod process;

use cerune_lang::{bytecode, compile_to_ir, ir_executor, run_bytecode, runtime::FailureCode};
use std::{fs, path::Path, process::Command, time::Duration};

#[test]
fn experiment_uses_completed_ir_and_rejects_unsupported_expressions() {
    let program = compile_to_ir(experiment::SOURCE).unwrap();
    let mir = cerune_lang::mir::lower(&program).unwrap();
    let generated = experiment::emit_with_mir(&program, &mir).unwrap();
    assert!(generated.contains("theorem translation_correct"));
    assert!(generated.contains("theorem mir_translation_correct"));
    assert_eq!(
        cerune_lang::mir_executor::run(&mir).unwrap(),
        "1\n42\n255\n"
    );
    assert_eq!(ir_executor::run(&program).unwrap(), "1\n42\n255\n");
    assert_eq!(
        run_bytecode(&bytecode::lower(&program).unwrap()).unwrap(),
        "1\n42\n255\n"
    );
    let unsupported = experiment::SOURCE.replace("value + 1", "value * 2");
    let program = compile_to_ir(&unsupported).unwrap();
    assert!(
        experiment::emit(&program)
            .unwrap_err()
            .contains("unsupported expression")
    );
    let wrong_type = experiment::SOURCE.replace("u8", "u16");
    assert!(experiment::emit(&compile_to_ir(&wrong_type).unwrap()).is_err());
    let extra_statement = experiment::SOURCE.replace("return value", "print(value); return value");
    assert!(experiment::emit(&compile_to_ir(&extra_statement).unwrap()).is_err());
}

// 通常のcargo testで未実行を成功扱いしません。専用CI jobで必ず実行します。
#[test]
#[ignore = "requires pinned Lean; cargo test --test lean_verification -- --ignored"]
fn lean_checks_correspondence_properties_execution_and_mutations() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/lean-verification-test");
    fs::create_dir_all(&directory).unwrap();
    let lean = std::env::var_os("CERUNE_TEST_LEAN").unwrap_or_else(|| "lean".into());
    let run = |file: &Path, execute: bool| {
        let mut command = Command::new(&lean);
        command.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("experiments/lean"));
        if execute {
            command.arg("--run");
        }
        command.arg(file);
        process::bounded_output(
            &mut command,
            &directory,
            "lean-check",
            Duration::from_secs(45),
        )
        .unwrap()
    };
    let mut version = Command::new(&lean);
    version
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("experiments/lean"))
        .arg("--version");
    let version = process::bounded_output(
        &mut version,
        &directory,
        "lean-version",
        Duration::from_secs(15),
    )
    .expect("install the pinned Lean toolchain before running this test");
    assert!(version.status.success());
    let expected = experiment::TOOLCHAIN.trim().split(":v").nth(1).unwrap();
    assert!(
        String::from_utf8_lossy(&version.stdout).contains(&format!("version {expected},")),
        "unexpected Lean version: {:?}",
        version
    );

    let program = compile_to_ir(experiment::SOURCE).unwrap();
    fs::write(
        directory.join("increment.ceir"),
        cerune_lang::ir::text::emit(&program),
    )
    .unwrap();
    fs::write(directory.join("lean-toolchain"), experiment::TOOLCHAIN).unwrap();
    let mir = cerune_lang::mir::lower(&program).unwrap();
    fs::write(
        directory.join("increment.mir.txt"),
        cerune_lang::mir::text::emit(&mir),
    )
    .unwrap();
    let generated = experiment::emit_with_mir(&program, &mir).unwrap();
    let verified = format!("{generated}\n{}", experiment::PROPERTIES);
    let proof = directory.join("Verified.lean");
    fs::write(&proof, &verified).unwrap();
    let output = run(&proof, false);
    assert!(output.status.success(), "{output:?}");
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(output.stderr.is_empty(), "{output:?}");
    assert!(
        !log.contains("warning:") && !log.contains("error:"),
        "{log}"
    );
    for theorem in [
        "translation_correct",
        "increment_exact",
        "ir_increment_exact",
        "overflow_detected",
    ] {
        assert!(
            log.contains(&format!(
                "'CeruneProof.{theorem}' does not depend on any axioms"
            )),
            "{log}"
        );
    }

    // MIRの有限領域の証明はLean標準のpropextだけに依存します。sorryや独自公理は拒否します。
    for theorem in [
        "mir_translation_correct",
        "mir_increment_exact",
        "mir_overflow_detected",
    ] {
        assert!(
            log.contains(&format!(
                "'CeruneProof.{theorem}' depends on axioms: [propext]"
            )),
            "{log}"
        );
    }

    // The Lean file also checks the diagnostic span on the invalid literal 256.
    let literals = directory.join("U8Literals.lean");
    fs::write(&literals, experiment::with_u8_literals(&verified)).unwrap();
    let output = run(&literals, false);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(
        !log.contains("warning:") && !log.contains("error:"),
        "{log}"
    );
    for theorem in ["literal_success", "literal_overflow"] {
        assert!(
            log.contains(&format!(
                "'CeruneProof.{theorem}' does not depend on any axioms"
            )),
            "{log}"
        );
    }

    // 生成された定義を実行し、256入力すべてをIR・MIR・VM・既知の期待値と照合します。
    let executable = directory.join("Execute.lean");
    fs::write(
        &executable,
        format!("{generated}\ndef main : IO Unit := do\n  for input in List.range 256 do\n    IO.println (CeruneProof.render (CeruneProof.generated input))\n    IO.println (CeruneProof.renderMir (CeruneProof.evalMir CeruneProof.mirReference input))\n"),
    ).unwrap();
    let output = run(&executable, true);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let lean_output = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = lean_output.lines().collect();
    assert_eq!(lines.len(), 512, "{lean_output}");
    let function = experiment::SOURCE.split("\nprint(").next().unwrap();
    for (input, pair) in lines.as_chunks::<2>().0.iter().enumerate() {
        let actual = pair[0];
        assert_eq!(actual, pair[1], "Lean HIR/MIR at input {input}");
        let source = format!("{function}\nprint(increment({input}));");
        let program = compile_to_ir(&source).unwrap();
        let direct = ir_executor::run(&program);
        let mir_result =
            cerune_lang::mir_executor::run(&cerune_lang::mir::lower(&program).unwrap());
        let vm = run_bytecode(&bytecode::lower(&program).unwrap());
        if input < 255 {
            let expected = format!("{}\n", input + 1);
            assert_eq!(direct.unwrap(), expected);
            assert_eq!(mir_result.unwrap(), expected);
            assert_eq!(vm.unwrap(), expected);
            assert_eq!(actual, format!("ok {}", input + 1));
        } else {
            let direct = direct.unwrap_err();
            let vm = vm.unwrap_err();
            let failure = direct.runtime_failure().unwrap();
            assert_eq!(failure.code, FailureCode::IntegerOverflow);
            assert_eq!(vm.runtime_failure(), Some(failure));
            let mir_error = mir_result.unwrap_err();
            assert_eq!(mir_error.runtime_failure(), Some(failure));
            assert_eq!(mir_error.output(), "");
            assert_eq!(direct.output(), "");
            assert_eq!(vm.vm_error().output(), "");
            assert_eq!(
                actual,
                format!(
                    "integer-overflow node={} source={} bytes={}..{}",
                    failure.node_id.0,
                    failure.span.source_id().index(),
                    failure.span.start(),
                    failure.span.end()
                )
            );
        }
    }

    // HIRを固定してRustのMIR snapshotだけを改変し、再生成された定理が失敗するか確認します。
    for name in ["Value", "Origin", "Source", "Span", "Return"] {
        let changed = changed_mir(&mir, name);
        let bad = experiment::emit_with_mir(&program, &changed).unwrap();
        assert_ne!(generated, bad);
        let path = directory.join(format!("RejectedMir{name}.lean"));
        fs::write(&path, bad).unwrap();
        fs::write(
            directory.join(format!("RejectedMir{name}.mir.txt")),
            cerune_lang::mir::text::emit(&changed),
        )
        .unwrap();
        let output = run(&path, false);
        assert!(!output.status.success(), "invalid MIR {name} accepted");
        let errors = String::from_utf8_lossy(&output.stdout);
        assert!(
            errors.contains("error:") && errors.contains("decide") && errors.contains("false"),
            "expected a false correspondence, not an infrastructure failure: {output:?}"
        );
    }

    // 偽の定理が通っていないか、正しいファイルの一箇所だけを壊して検査します。
    let generated_start = verified.find("def generated ").unwrap();
    let (prefix, body) = verified.split_at(generated_start);
    let bad_value = format!("{prefix}{}", body.replacen("(pure 1)", "(pure 2)", 1));
    let bad_origin = format!(
        "{prefix}{}",
        body.replacen(
            "throw (.integerOverflow ⟨",
            "throw (.integerOverflow ⟨9999 + ",
            1
        )
    );
    let bad_property = verified.replacen(
        "generated x.val = .ok (x.val + 1)",
        "generated x.val = .ok (x.val + 2)",
        1,
    );
    for (name, bad) in [
        ("Value", bad_value),
        ("Origin", bad_origin),
        ("Property", bad_property),
    ] {
        assert_ne!(bad, verified, "mutation was not applied");
        let path = directory.join(format!("Rejected{name}.lean"));
        fs::write(&path, bad).unwrap();
        let output = run(&path, false);
        assert!(!output.status.success(), "invalid {name} accepted");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(if name == "Property" {
                "error: Type mismatch"
            } else {
                "error: Tactic `rfl` failed"
            }),
            "expected a proof error, not an infrastructure failure: {output:?}"
        );
    }
    check_image_slots(&directory, &run);
    check_image_fields(&directory, &run);
    check_slice_window(&directory, &run);
    check_file_read(&directory, &run);
    check_file_write(&directory, &run);
    check_little_endian(&directory, &run);
    check_object_tables(&directory, &run);
    check_i64_arithmetic(&directory, &run);
    check_branch_proofs(&directory, &run);
    check_loop_proofs(&directory, &run);
    check_loop_control_proofs(&directory, &run);
    check_for_proofs(&directory, &run);
}

fn check_model(
    directory: &Path,
    run: &impl Fn(&Path, bool) -> std::process::Output,
    namespace: &str,
    model: &str,
    theorems: &[(&str, &str)],
    mutations: &[(&str, &str, &str, &str)],
) {
    let path = directory.join(format!("{namespace}.lean"));
    fs::write(&path, model).unwrap();
    let output = run(&path, false);
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && output.stderr.is_empty() && !log.contains("warning:"),
        "{output:?}"
    );
    for (theorem, axioms) in theorems {
        assert!(
            log.contains(&format!(
                "'{namespace}.{theorem}' depends on axioms: [{axioms}]"
            )),
            "{log}"
        );
    }
    for &(name, old, new, expected_error) in mutations {
        assert_eq!(model.matches(old).count(), 1, "mutation {name}");
        let path = directory.join(format!("Rejected{namespace}{name}.lean"));
        fs::write(&path, model.replace(old, new)).unwrap();
        let output = run(&path, false);
        let log = String::from_utf8_lossy(&output.stdout);
        assert!(
            !output.status.success() && log.contains(expected_error),
            "expected a proof error for {namespace}.{name}: {output:?}"
        );
    }
}

fn check_file_read(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let axioms = "propext, Classical.choice, Quot.sound";
    let inequality = "error: omega could not prove the goal";
    check_model(
        directory,
        run,
        "FileRead",
        include_str!("../experiments/lean/FileRead.lean"),
        &[
            ("buffer_fits", axioms),
            ("probe", "propext, Quot.sound"),
            ("slot_fits", axioms),
            ("same_address", axioms),
        ],
        &[
            (
                "Request",
                "min (limit - done) 4096",
                "min (limit - done) 4097",
                inequality,
            ),
            (
                "Probe",
                "done + count ≤ limit",
                "done + count ≤ limit + 1",
                inequality,
            ),
            (
                "Unpack",
                "(count - total) * 8",
                "(count - total) * 4",
                "error: `grind` failed",
            ),
        ],
    );
}

fn check_file_write(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    check_model(
        directory,
        run,
        "FileWrite",
        include_str!("../experiments/lean/FileWrite.lean"),
        &[
            ("accepted", "propext, Classical.choice, Quot.sound"),
            ("unconfirmed", "propext, Quot.sound"),
        ],
        &[
            (
                "Skip",
                "payload.drop done",
                "payload.drop (done + 1)",
                "error: Type mismatch",
            ),
            (
                "Known",
                "else (done, false)",
                "else (done, true)",
                "error: unsolved goals",
            ),
        ],
    );
}

fn check_object_tables(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let axioms = "propext, Classical.choice, Quot.sound";
    let inequality = "error: omega could not prove the goal";
    check_model(
        directory,
        run,
        "ObjectTables",
        include_str!("../experiments/lean/ObjectTables.lean"),
        &[
            ("elfRows", axioms),
            ("coffRows", axioms),
            ("longName", axioms),
        ],
        &[
            (
                "FirstGlobal",
                "locals < 4294967295",
                "locals ≤ 4294967295",
                inequality,
            ),
            ("ReservedRow", "(count + 1) * 24", "count * 24", inequality),
            ("ShortRecord", "18 * i + 18", "18 * i + 19", inequality),
            (
                "Terminator",
                "used + n + 1 ≤ strings",
                "used + n ≤ strings",
                inequality,
            ),
        ],
    );
}

fn check_little_endian(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let axioms = "propext, Classical.choice, Quot.sound";
    let inequality = "error: omega could not prove the goal";
    let shift = "error: Tactic `rewrite` failed";
    check_model(
        directory,
        run,
        "LittleEndian",
        include_str!("../experiments/lean/LittleEndian.lean"),
        &[
            ("positions", axioms),
            ("selected_bits", axioms),
            ("roundtrip", axioms),
            ("relative_target", axioms),
        ],
        &[
            (
                "ZeroWidth",
                "1 ≤ width ∧ width ≤ 8 ∧ 0 ≤ offset ∧ offset ≤",
                "0 ≤ width ∧ width ≤ 8 ∧ 0 ≤ offset ∧ offset ≤",
                inequality,
            ),
            (
                "PastEnd",
                "offset ≤ size - width",
                "offset ≤ size - width + 1",
                inequality,
            ),
            ("WrongStep", "x >>> 8", "x >>> 7", shift),
            ("WrongShift", "read rest <<< 8", "read rest <<< 7", shift),
            (
                "FieldStart",
                "((target - field) + (-(width : Int)))",
                "(target - field)",
                inequality,
            ),
            (
                "OnePastSignedMax",
                "target - field - width < (2^",
                "target - field - width ≤ (2^",
                inequality,
            ),
            (
                "NegativeDisplacement",
                "then d + 2^32 else d",
                "then d + 2^32 - 1 else d",
                inequality,
            ),
        ],
    );
}

fn check_slice_window(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let axioms = "propext, Classical.choice, Quot.sound";
    let inequality = "error: omega could not prove the goal";
    check_model(
        directory,
        run,
        "SliceWindow",
        include_str!("../experiments/lean/SliceWindow.lean"),
        &[
            ("same_row", axioms),
            ("same_elements", axioms),
            ("range_fits", axioms),
        ],
        &[
            ("WrongEnd", "lo + last.toNat", "last.toNat", inequality),
            (
                "RejectEmpty",
                "first ≤ last ∧ last ≤ (hi",
                "first < last ∧ last ≤ (hi",
                inequality,
            ),
            (
                "PastParent",
                "last ≤ (hi : Int) - lo then",
                "last ≤ (hi : Int) - lo + 1 then",
                inequality,
            ),
            ("PastRow", "i < (hi : Int)", "i ≤ (hi : Int)", inequality),
            (
                "LostOrigin",
                "lo + i.toNat",
                "i.toNat",
                "error: unsolved goals",
            ),
        ],
    );
}

fn check_image_fields(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let axioms = "propext, Quot.sound";
    let inequality = "error: omega could not prove the goal";
    check_model(
        directory,
        run,
        "Instruction",
        include_str!("../experiments/lean/Instruction.lean"),
        &[("extract", axioms)],
        &[
            ("Shift", "<<< 24", "<<< 23", "error: unsolved goals"),
            ("Mask", "&&& 65535", "&&& 32767", "error: unsolved goals"),
        ],
    );
    check_model(
        directory,
        run,
        "ImageNodes",
        include_str!("../experiments/lean/ImageNodes.lean"),
        &[
            ("restore", "propext"),
            ("fits", "propext, Classical.choice, Quot.sound"),
            ("read_fits", "propext, Classical.choice, Quot.sound"),
            ("bind_fits", "propext, Classical.choice, Quot.sound"),
            ("source_step", "propext, Classical.choice, Quot.sound"),
        ],
        &[
            (
                "ReverseOffsets",
                "n.start, n.stop",
                "n.stop, n.start",
                "error: Type mismatch",
            ),
            ("OvercountKeys", "count * 31", "count * 32", inequality),
            ("OvercountReadKeys", "reads * 17", "reads * 18", inequality),
            ("MissingFalseFlag", "owned * 45", "owned * 51", inequality),
            (
                "MissingBorrowKey",
                "borrowed * 62",
                "borrowed * 51",
                inequality,
            ),
            (
                "WrongSourceTotal",
                "then bundled else user",
                "then user else bundled",
                inequality,
            ),
        ],
    );
    check_model(
        directory,
        run,
        "ImageFields",
        include_str!("../experiments/lean/ImageFields.lean"),
        &[
            ("count_expanded", axioms),
            ("step_fits", axioms),
            ("fixed_copies", "propext"),
            ("last_dynamic", "propext"),
            ("fixed_width", "propext"),
            ("first_dynamic", "propext"),
            ("descriptor_count", "propext"),
            ("visits_once", axioms),
            ("dispatch_count", axioms),
            ("copy_transfers", axioms),
        ],
        &[
            (
                "DuplicateWrite",
                "if tag = n then [write n]",
                "if tag = n then [write n, write n]",
                "error: unsolved goals",
            ),
            (
                "TransferInactive",
                "fields.map (· == t)",
                "fields.map (· != t)",
                "error: unsolved goals",
            ),
            (
                "IgnoreItemSize",
                "used + f.copies * f.items",
                "used + f.copies",
                inequality,
            ),
            ("RejectExactLimit", "next > 4096", "next ≥ 4096", inequality),
            (
                "ZeroForEmpty",
                "some (max 1 used)",
                "some used",
                "error: unsolved goals",
            ),
            (
                "CarryOuterCount",
                "none :: ds => leafCopies 1 ds",
                "none :: ds => leafCopies outer ds",
                "error: unsolved goals",
            ),
            (
                "InlineDynamicRow",
                "none :: _ => 16",
                "none :: _ => bytes",
                "error: unsolved goals",
            ),
            (
                "CountDynamicContents",
                "none :: _ => outer",
                "none :: _ => outer * items",
                "error: unsolved goals",
            ),
            (
                "RetainTwice",
                "if b then [start] else []",
                "if b then [start, start] else []",
                "error: unsolved goals",
            ),
        ],
    );
}

fn check_image_slots(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let error = "error: unsolved goals";
    check_model(
        directory,
        run,
        "ImageSlots",
        include_str!("../experiments/lean/ImageSlots.lean"),
        &[
            ("read_empty", "propext, Quot.sound"),
            ("read_insert", "propext, Classical.choice, Quot.sound"),
            ("read_join", "propext, Quot.sound"),
        ],
        &[
            ("ClearOtherBits", "s w ||| ((", "s w &&& ((", error),
            (
                "ReadFirstWord",
                "(s (word i)).getLsbD",
                "(s ⟨0, by decide⟩).getLsbD",
                error,
            ),
            ("Union", "s w &&& t w", "s w ||| t w", error),
            ("LeftOnly", "s w &&& t w", "s w &&& s w", error),
        ],
    );
}

fn check_i64_arithmetic(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let axioms = "propext, Classical.choice, Quot.sound";
    check_model(
        directory,
        run,
        "CheckedI64",
        include_str!("../experiments/lean/CheckedI64.lean"),
        &[
            ("add_correct", axioms),
            ("sub_correct", axioms),
            ("mul_correct", axioms),
            ("neg_correct", axioms),
            ("div_correct", axioms),
        ],
        &[
            (
                "AddSign",
                "x.msb == y.msb",
                "x.msb != y.msb",
                "error: Type mismatch",
            ),
            (
                "SubSign",
                "!x.msb && y.msb",
                "!x.msb && !y.msb",
                "error: Type mismatch",
            ),
            (
                "ProductSign",
                "x.signExtend 128 * y.signExtend 128",
                "x.signExtend 128 * y.zeroExtend 128",
                "error: Tactic `rfl` failed",
            ),
            (
                "NegMinimum",
                "x == BitVec.intMin 64",
                "x == BitVec.intMax 64",
                "error: Tactic `decide` proved",
            ),
            (
                "DivZero",
                "if y = 0#64 then .byZero",
                "if y = 0#64 then .overflow",
                "error: unsolved goals",
            ),
            (
                "DivMinimum",
                "∧ y = -1#64 then .overflow",
                "∧ y = 1#64 then .overflow",
                "error: Tactic `decide` proved",
            ),
            (
                "RoundDown",
                "(n.tdiv d)",
                "(n.fdiv d)",
                "error: Tactic `rewrite` failed",
            ),
            (
                "Branch",
                "if !overflow then",
                "if overflow then",
                "error: unsolved goals",
            ),
            (
                "ExcludeMinimum",
                "n < -(2 ^ 63)",
                "n ≤ -(2 ^ 63)",
                "error: 'change' tactic failed",
            ),
        ],
    );
}

fn changed_mir(original: &cerune_lang::mir::Program, change: &str) -> cerune_lang::mir::Program {
    use cerune_lang::{
        ir::BinaryOp,
        mir::{InstructionKind as I, Operation as O, Origin, TerminatorKind},
    };
    let mut program = original.clone();
    let f = program
        .functions
        .iter_mut()
        .find(|f| f.name == "increment")
        .unwrap();
    let block = &mut f.blocks[f.entry.0];
    match change {
        "Value" => {
            let i = block
                .instructions
                .iter_mut()
                .find(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Literal(_),
                            ..
                        }
                    )
                })
                .unwrap();
            let I::Assign {
                value: O::Literal(cerune_lang::mir::Literal::Integer(n)),
                ..
            } = &mut i.kind
            else {
                unreachable!()
            };
            *n = 2;
        }
        "Origin" | "Source" | "Span" => {
            let i = block
                .instructions
                .iter_mut()
                .find(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Binary {
                                op: BinaryOp::Add,
                                ..
                            },
                            ..
                        }
                    )
                })
                .unwrap();
            let mut origin = i.origin.source().unwrap();
            if change == "Origin" {
                origin.node_id.0 += 1000;
            } else if change == "Source" {
                let mut sources = cerune_lang::source::SourceMap::new();
                let other = sources.add("different.ceru", "");
                origin.span = origin.span.with_source(other);
            } else {
                origin.span = cerune_lang::source::Span::in_source(
                    origin.span.source_id(),
                    origin.span.start() + 1,
                    origin.span.end(),
                );
            }
            i.origin = Origin::Source(origin);
        }
        "Return" => block.terminator.kind = TerminatorKind::Return(Some(f.parameters[0])),
        "Order" => block.instructions.swap(0, 2),
        "Unsupported" => {
            let i = block
                .instructions
                .iter_mut()
                .find(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Binary { .. },
                            ..
                        }
                    )
                })
                .unwrap();
            let I::Assign {
                value: O::Binary { op, .. },
                ..
            } = &mut i.kind
            else {
                unreachable!()
            };
            *op = BinaryOp::Subtract;
        }
        _ => panic!("unknown mutation"),
    }
    program
}

#[test]
fn mir_export_uses_the_supplied_snapshot_and_rejects_unsupported_or_invalid_mir() {
    let hir = compile_to_ir(experiment::SOURCE).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let before = mir.clone();
    let valid = experiment::emit_with_mir(&hir, &mir).unwrap();
    for mutation in ["Value", "Origin", "Source", "Span", "Return"] {
        let changed = changed_mir(&mir, mutation);
        cerune_lang::mir::validate(&changed).unwrap();
        assert_ne!(valid, experiment::emit_with_mir(&hir, &changed).unwrap());
    }
    assert_eq!(before, mir);
    for mutation in ["Order", "Unsupported"] {
        assert!(experiment::emit_with_mir(&hir, &changed_mir(&mir, mutation)).is_err());
    }
}

#[test]
fn branch_example_executes_and_export_rejects_cycles_and_unsupported_conditions() {
    let hir = compile_to_ir(experiment::branch::SOURCE).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let before = mir.clone();
    let generated = experiment::branch::emit(&hir, &mir).unwrap();
    let expected = "1\n127\n129\n130\n255\n";
    assert_eq!(ir_executor::run(&hir).unwrap(), expected);
    assert_eq!(cerune_lang::mir_executor::run(&mir).unwrap(), expected);
    assert_eq!(
        run_bytecode(&bytecode::lower(&hir).unwrap()).unwrap(),
        expected
    );
    for mutation in ["Targets", "Eager", "Comparison", "FailureOrigin"] {
        let changed = changed_branch_mir(&mir, mutation);
        cerune_lang::mir::validate(&changed).unwrap();
        assert_ne!(generated, experiment::branch::emit(&hir, &changed).unwrap());
    }
    assert_eq!(mir, before);
    let cyclic = changed_branch_mir(&mir, "Cycle");
    cerune_lang::mir::validate(&cyclic).unwrap();
    assert!(
        experiment::branch::emit(&hir, &cyclic)
            .unwrap_err()
            .contains("cyclic MIR")
    );
    let unsupported = experiment::branch::SOURCE.replace("value < 128", "value == 128");
    let hir = compile_to_ir(&unsupported).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    assert!(
        experiment::branch::emit(&hir, &mir)
            .unwrap_err()
            .contains("unsupported HIR condition")
    );
}

fn changed_branch_mir(
    original: &cerune_lang::mir::Program,
    change: &str,
) -> cerune_lang::mir::Program {
    use cerune_lang::{
        ir::BinaryOp,
        mir::{InstructionKind as I, Operation as O, Origin, TerminatorKind as T},
    };
    let mut program = original.clone();
    let f = program
        .functions
        .iter_mut()
        .find(|f| f.name == "choose")
        .unwrap();
    match change {
        "Targets" => {
            let t = &mut f
                .blocks
                .iter_mut()
                .filter(|b| matches!(b.terminator.kind, T::Branch { .. }))
                .nth(1)
                .unwrap()
                .terminator
                .kind;
            let T::Branch {
                then_block,
                else_block,
                ..
            } = t
            else {
                unreachable!()
            };
            std::mem::swap(then_block, else_block);
        }
        "Eager" => {
            let t = &mut f.blocks[f.entry.0].terminator.kind;
            let T::Branch { then_block, .. } = *t else {
                unreachable!()
            };
            *t = T::Jump(then_block);
        }
        "Comparison" => {
            let i = f.blocks[f.entry.0]
                .instructions
                .iter_mut()
                .find(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Binary {
                                op: BinaryOp::Less,
                                ..
                            },
                            ..
                        }
                    )
                })
                .unwrap();
            let I::Assign {
                value: O::Binary { left, right, .. },
                ..
            } = &mut i.kind
            else {
                unreachable!()
            };
            std::mem::swap(left, right);
        }
        "FailureOrigin" => {
            let i = f
                .blocks
                .iter_mut()
                .flat_map(|b| &mut b.instructions)
                .filter(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Binary {
                                op: BinaryOp::Add,
                                ..
                            },
                            ..
                        }
                    )
                })
                .last()
                .unwrap();
            let mut origin = i.origin.source().unwrap();
            origin.node_id.0 += 1000;
            i.origin = Origin::Source(origin);
        }
        "Cycle" => {
            let last = cerune_lang::mir::BlockId(f.blocks.len() - 1);
            f.blocks[last.0].terminator.kind = T::Jump(last);
        }
        _ => panic!("unknown branch mutation"),
    }
    program
}

fn check_branch_proofs(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let hir = compile_to_ir(experiment::branch::SOURCE).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let generated = experiment::branch::emit(&hir, &mir).unwrap();
    fs::write(
        directory.join("branch.ceir"),
        cerune_lang::ir::text::emit(&hir),
    )
    .unwrap();
    fs::write(
        directory.join("branch.mir.txt"),
        cerune_lang::mir::text::emit(&mir),
    )
    .unwrap();
    fs::write(directory.join("BranchGenerated.lean"), &generated).unwrap();
    let verified = format!(
        "{generated}\n{}\n\
        example : CeruneProof.evalMirWithFuel CeruneProof.mirReference 0 0 = .exhausted := by rfl\n\
        example : CeruneProof.evalMir ⟨0, 0, []⟩ 0 = .exhausted := by rfl\n\
        example : CeruneProof.evalMirWithFuel ⟨0, 0, []⟩ 1 0 = .invalid := by rfl\n",
        experiment::branch::PROPERTIES
    );
    let file = directory.join("BranchVerified.lean");
    fs::write(&file, &verified).unwrap();
    let output = run(&file, false);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(
        !log.contains("warning:") && !log.contains("error:"),
        "{log}"
    );
    for theorem in ["branch_translation_correct", "mir_branch_expected"] {
        assert!(
            log.contains(&format!(
                "'CeruneProof.{theorem}' depends on axioms: [propext]"
            )),
            "{log}"
        );
    }
    assert!(
        log.contains("'CeruneProof.branch_expected' does not depend on any axioms"),
        "{log}"
    );

    let file = directory.join("BranchExecute.lean");
    fs::write(&file, format!("{generated}\ndef main : IO Unit := do\n  for input in List.range 256 do\n    IO.println (CeruneProof.render (CeruneProof.evalBranch CeruneProof.branchReference input))\n    IO.println (CeruneProof.renderMir (CeruneProof.evalMir CeruneProof.mirReference input))\n")).unwrap();
    let output = run(&file, true);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 512, "{text}");
    let function = experiment::branch::SOURCE.split("\nprint(").next().unwrap();
    for (input, pair) in lines.as_chunks::<2>().0.iter().enumerate() {
        assert_eq!(pair[0], pair[1], "Lean HIR/MIR at input {input}");
        let hir = compile_to_ir(&format!("{function}\nprint(choose({input}));")).unwrap();
        let direct = ir_executor::run(&hir);
        let mir = cerune_lang::mir_executor::run(&cerune_lang::mir::lower(&hir).unwrap());
        let vm = run_bytecode(&bytecode::lower(&hir).unwrap());
        if input < 254 {
            let value = input + if input < 127 { 1 } else { 2 };
            let expected = format!("{value}\n");
            assert_eq!(direct.unwrap(), expected);
            assert_eq!(mir.unwrap(), expected);
            assert_eq!(vm.unwrap(), expected);
            assert_eq!(pair[0], format!("ok {value}"));
        } else {
            let direct = direct.unwrap_err();
            let mir = mir.unwrap_err();
            let vm = vm.unwrap_err();
            let failure = direct.runtime_failure().unwrap();
            assert_eq!(failure.code, FailureCode::IntegerOverflow);
            assert_eq!(mir.runtime_failure(), Some(failure));
            assert_eq!(vm.runtime_failure(), Some(failure));
            assert_eq!(direct.output(), "");
            assert_eq!(mir.output(), "");
            assert_eq!(vm.vm_error().output(), "");
            assert_eq!(
                pair[0],
                format!(
                    "integer-overflow node={} source={} bytes={}..{}",
                    failure.node_id.0,
                    failure.span.source_id().index(),
                    failure.span.start(),
                    failure.span.end()
                )
            );
        }
    }

    // HIRは固定し、分岐先・短絡・条件・停止位置だけをMIR側で壊します。
    for name in ["Targets", "Eager", "Comparison", "FailureOrigin"] {
        let changed = changed_branch_mir(&mir, name);
        let bad = experiment::branch::emit(&hir, &changed).unwrap();
        assert_ne!(generated, bad);
        let path = directory.join(format!("RejectedBranch{name}.lean"));
        fs::write(&path, bad).unwrap();
        fs::write(
            directory.join(format!("RejectedBranch{name}.mir.txt")),
            cerune_lang::mir::text::emit(&changed),
        )
        .unwrap();
        assert_false_proof(run(&path, false));
    }
    let path = directory.join("RejectedBranchProperty.lean");
    let bad = verified.replacen("input < 127", "input < 128", 1);
    assert_ne!(verified, bad);
    fs::write(&path, bad).unwrap();
    assert_false_proof(run(&path, false));

    // ||でも、選ばれない右辺を評価しない対応を検査します。
    let source = experiment::branch::SOURCE.replace(
        "value < 128 && value + 128 < 255",
        "127 < value || value + 128 < 255",
    );
    let hir = compile_to_ir(&source).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let path = directory.join("BranchOrVerified.lean");
    fs::write(&path, experiment::branch::emit(&hir, &mir).unwrap()).unwrap();
    let output = run(&path, false);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
}

fn assert_false_proof(output: std::process::Output) {
    assert!(!output.status.success(), "invalid proof accepted");
    let errors = String::from_utf8_lossy(&output.stdout);
    assert!(
        errors.contains("error:") && errors.contains("decide") && errors.contains("false"),
        "expected a false proposition, not an infrastructure failure: {output:?}"
    );
}

#[test]
fn loop_example_executes_and_exports_the_actual_cycle() {
    let hir = compile_to_ir(experiment::loops::SOURCE).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let before = mir.clone();
    let generated = emit_loop(&hir, &mir);
    assert!(generated.contains("theorem loop_completed"));
    assert!(generated.contains(".store "));
    let expected = "4\n5\n254\n255\n";
    assert_eq!(ir_executor::run(&hir).unwrap(), expected);
    assert_eq!(cerune_lang::mir_executor::run(&mir).unwrap(), expected);
    assert_eq!(
        run_bytecode(&bytecode::lower(&hir).unwrap()).unwrap(),
        expected
    );
    for name in [
        "Iterations",
        "Update",
        "Backedge",
        "Divergent",
        "FailureOrigin",
    ] {
        let changed = changed_loop_mir(&mir, name);
        cerune_lang::mir::validate(&changed).unwrap();
        assert_ne!(generated, emit_loop(&hir, &changed));
    }
    assert_eq!(before, mir);
    let unsupported = experiment::loops::SOURCE.replace("index < 4", "index != 4");
    let hir = compile_to_ir(&unsupported).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    assert!(
        experiment::loops::emit(&hir, &mir, 16, 11)
            .unwrap_err()
            .contains("less-than")
    );
}

fn emit_loop(hir: &cerune_lang::ir::Program, mir: &cerune_lang::mir::Program) -> String {
    experiment::loops::emit(
        hir,
        mir,
        experiment::loops::HIR_FUEL,
        experiment::loops::MIR_FUEL,
    )
    .unwrap()
}

fn changed_loop_mir(original: &cerune_lang::mir::Program, name: &str) -> cerune_lang::mir::Program {
    use cerune_lang::{
        ir::BinaryOp,
        mir::{
            BlockId, InstructionKind as I, Literal, Operation as O, Origin, TerminatorKind as T,
        },
    };
    let mut program = original.clone();
    let f = program
        .functions
        .iter_mut()
        .find(|f| f.name == "advance")
        .unwrap();
    let condition = f
        .blocks
        .iter()
        .position(|b| matches!(b.terminator.kind, T::Branch { .. }))
        .unwrap();
    let T::Branch {
        then_block: body,
        else_block: exit,
        ..
    } = f.blocks[condition].terminator.kind
    else {
        unreachable!()
    };
    match name {
        "Iterations" => {
            let i = f.blocks[condition]
                .instructions
                .iter_mut()
                .find(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Literal(Literal::Integer(4)),
                            ..
                        }
                    )
                })
                .unwrap();
            let I::Assign {
                value: O::Literal(Literal::Integer(value)),
                ..
            } = &mut i.kind
            else {
                unreachable!()
            };
            *value = 3;
        }
        "Update" => {
            // indexへのstoreを古いindexのままにします。MIRの型は正しいままです。
            let i = f.blocks[body.0]
                .instructions
                .iter_mut()
                .filter(|i| matches!(i.kind, I::Store { .. }))
                .last()
                .unwrap();
            let I::Store { root, value, .. } = &mut i.kind else {
                unreachable!()
            };
            *value = *root;
        }
        "Backedge" => f.blocks[body.0].terminator.kind = T::Jump(exit),
        "Divergent" => f.blocks[condition].terminator.kind = T::Jump(BlockId(condition)),
        "FailureOrigin" => {
            let i = f.blocks[body.0]
                .instructions
                .iter_mut()
                .find(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Binary {
                                op: BinaryOp::Add,
                                ..
                            },
                            ..
                        }
                    )
                })
                .unwrap();
            let mut origin = i.origin.source().unwrap();
            origin.node_id.0 += 1000;
            i.origin = Origin::Source(origin);
        }
        _ => panic!("unknown loop mutation"),
    }
    program
}

fn check_loop_proofs(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    let hir = compile_to_ir(experiment::loops::SOURCE).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let generated = emit_loop(&hir, &mir);
    fs::write(
        directory.join("loop.ceir"),
        cerune_lang::ir::text::emit(&hir),
    )
    .unwrap();
    fs::write(
        directory.join("loop.mir.txt"),
        cerune_lang::mir::text::emit(&mir),
    )
    .unwrap();
    fs::write(directory.join("LoopGenerated.lean"), &generated).unwrap();
    let verified = format!("{generated}\n{}", experiment::loops::PROPERTIES);
    let file = directory.join("LoopVerified.lean");
    fs::write(&file, &verified).unwrap();
    let output = run(&file, false);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(
        !log.contains("warning:") && !log.contains("error:"),
        "{log}"
    );
    for name in [
        "loop_translation_correct",
        "loop_completed",
        "mir_loop_expected",
    ] {
        assert!(
            log.contains(&format!(
                "'CeruneProof.{name}' depends on axioms: [propext]"
            )),
            "{log}"
        );
    }
    assert!(
        log.contains("'CeruneProof.loop_expected' depends on axioms: [propext]"),
        "{log}"
    );

    check_loop_execution(
        directory,
        run,
        &generated,
        experiment::loops::SOURCE,
        "Loop",
        |input| (input < 252).then_some(input + 4),
    );

    // HIRは固定します。停止しない誤変換もLeanの有限fuelで検査し、実行ファイルは起動しません。
    for name in [
        "Iterations",
        "Update",
        "Backedge",
        "Divergent",
        "FailureOrigin",
    ] {
        let changed = changed_loop_mir(&mir, name);
        let bad = emit_loop(&hir, &changed);
        assert_ne!(generated, bad);
        let path = directory.join(format!("RejectedLoop{name}.lean"));
        fs::write(&path, bad).unwrap();
        fs::write(
            directory.join(format!("RejectedLoop{name}.mir.txt")),
            cerune_lang::mir::text::emit(&changed),
        )
        .unwrap();
        assert_false_proof(run(&path, false));
    }
    // 両辺ともfuel不足なら対応だけは一致します。独立した完了定理で必ず拒否します。
    for (name, hir_fuel, mir_fuel) in [("HirFuel", 15, 11), ("MirFuel", 16, 10), ("BothZero", 0, 0)]
    {
        let bad = experiment::loops::emit(&hir, &mir, hir_fuel, mir_fuel).unwrap();
        let path = directory.join(format!("RejectedLoop{name}.lean"));
        fs::write(&path, bad).unwrap();
        let output = run(&path, false);
        if name == "BothZero" {
            assert_eq!(
                String::from_utf8_lossy(&output.stdout)
                    .matches("error:")
                    .count(),
                1,
                "{output:?}"
            );
        }
        assert_false_proof(output);
    }
    let bad = verified.replacen("input < 252", "input < 253", 1);
    assert_ne!(bad, verified);
    let path = directory.join("RejectedLoopProperty.lean");
    fs::write(&path, bad).unwrap();
    assert_false_proof(run(&path, false));

    // 指定より1少ない上限では正常入力が未完了であることを独立に検査します。
    let generated = loop_definitions(&generated);
    let path = directory.join("LoopBounds.lean");
    fs::write(&path, format!("{generated}\n\
        example : CeruneProof.evalLoop CeruneProof.loopReference 15 0 = .exhausted := by decide\n\
        example : CeruneProof.evalMirWithFuel CeruneProof.mirReference 10 0 = .exhausted := by decide\n")).unwrap();
    let output = run(&path, false);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
}

fn check_loop_execution(
    directory: &Path,
    run: &impl Fn(&Path, bool) -> std::process::Output,
    generated: &str,
    source: &str,
    stem: &str,
    expected_value: impl Fn(usize) -> Option<usize>,
) {
    let generated = loop_definitions(generated);
    let file = directory.join(format!("{stem}Execute.lean"));
    fs::write(&file, format!("{generated}\ndef main : IO Unit := do\n  for input in List.range 256 do\n    IO.println (CeruneProof.renderMir (CeruneProof.evalLoop CeruneProof.loopReference CeruneProof.hirFuel input))\n    IO.println (CeruneProof.renderMir (CeruneProof.evalMirWithFuel CeruneProof.mirReference CeruneProof.mirFuel input))\n")).unwrap();
    let output = run(&file, true);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 512, "{text}");
    let function = source.split("\nprint(").next().unwrap();
    for (input, pair) in lines.as_chunks::<2>().0.iter().enumerate() {
        assert_eq!(pair[0], pair[1], "Lean HIR/MIR at loop input {input}");
        let hir = compile_to_ir(&format!("{function}\nprint(advance({input}));")).unwrap();
        let direct = ir_executor::run(&hir);
        let mir = cerune_lang::mir_executor::run(&cerune_lang::mir::lower(&hir).unwrap());
        let vm = run_bytecode(&bytecode::lower(&hir).unwrap());
        if let Some(value) = expected_value(input) {
            let expected = format!("{value}\n");
            assert_eq!(direct.unwrap(), expected);
            assert_eq!(mir.unwrap(), expected);
            assert_eq!(vm.unwrap(), expected);
            assert_eq!(pair[0], format!("ok {value}"));
        } else {
            let direct = direct.unwrap_err();
            let mir = mir.unwrap_err();
            let vm = vm.unwrap_err();
            let failure = direct.runtime_failure().unwrap();
            assert_eq!(failure.code, FailureCode::IntegerOverflow);
            assert_eq!(mir.runtime_failure(), Some(failure));
            assert_eq!(vm.runtime_failure(), Some(failure));
            assert_eq!(direct.output(), "");
            assert_eq!(mir.output(), "");
            assert_eq!(vm.vm_error().output(), "");
            assert_eq!(
                pair[0],
                format!(
                    "integer-overflow node={} source={} bytes={}..{}",
                    failure.node_id.0,
                    failure.span.source_id().index(),
                    failure.span.start(),
                    failure.span.end()
                )
            );
        }
    }
}

#[test]
fn loop_control_examples_execute_and_mir_mutations_remain_valid() {
    for (source, expected, changes) in [
        (
            experiment::loops::CONTROL_SOURCE,
            "6\n7\n254\n255\n",
            ["ContinueExit", "BreakCondition", "BranchTargets"].as_slice(),
        ),
        (
            experiment::loops::NESTED_SOURCE,
            "2\n3\n254\n255\n",
            ["ContinueOuter", "BreakOuter"].as_slice(),
        ),
    ] {
        let hir = compile_to_ir(source).unwrap();
        let mir = cerune_lang::mir::lower(&hir).unwrap();
        let before = mir.clone();
        assert_eq!(ir_executor::run(&hir).unwrap(), expected);
        assert_eq!(cerune_lang::mir_executor::run(&mir).unwrap(), expected);
        assert_eq!(
            run_bytecode(&bytecode::lower(&hir).unwrap()).unwrap(),
            expected
        );
        let generated = experiment::loops::emit(&hir, &mir, 32, 32).unwrap();
        for change in changes {
            let changed = changed_control_mir(&hir, &mir, change);
            cerune_lang::mir::validate(&changed).unwrap();
            assert_ne!(
                generated,
                experiment::loops::emit(&hir, &changed, 32, 32).unwrap()
            );
        }
        assert_eq!(before, mir);
    }
}

fn control_node(
    body: &[cerune_lang::ir::Statement],
    is_break: bool,
) -> Option<cerune_lang::ir::NodeId> {
    use cerune_lang::ir::StatementKind as S;
    body.iter().find_map(|s| match &s.kind {
        S::Break if is_break => Some(s.id),
        S::Continue if !is_break => Some(s.id),
        S::While { body, .. } | S::For { body, .. } => control_node(body, is_break),
        S::If {
            then_body,
            else_body,
            ..
        } => control_node(then_body, is_break).or_else(|| control_node(else_body, is_break)),
        _ => None,
    })
}

fn changed_control_mir(
    hir: &cerune_lang::ir::Program,
    original: &cerune_lang::mir::Program,
    change: &str,
) -> cerune_lang::mir::Program {
    use cerune_lang::mir::{BlockId, Origin, TerminatorKind as T};
    let mut program = original.clone();
    let f = program
        .functions
        .iter_mut()
        .find(|f| f.name == "advance")
        .unwrap();
    let head = f
        .blocks
        .iter()
        .position(|b| matches!(b.terminator.kind, T::Branch { .. }))
        .unwrap();
    let T::Branch {
        else_block: exit, ..
    } = f.blocks[head].terminator.kind
    else {
        unreachable!()
    };
    if change == "BranchTargets" {
        let t = &mut f
            .blocks
            .iter_mut()
            .filter(|b| matches!(b.terminator.kind, T::Branch { .. }))
            .nth(2)
            .unwrap()
            .terminator
            .kind;
        let T::Branch {
            then_block,
            else_block,
            ..
        } = t
        else {
            unreachable!()
        };
        std::mem::swap(then_block, else_block);
    } else {
        let body = &hir
            .function_definitions
            .iter()
            .find(|f| f.name == "advance")
            .unwrap()
            .body;
        let node = control_node(body, change.starts_with("Break")).unwrap();
        let block = f
            .blocks
            .iter_mut()
            .find(|b| matches!(b.terminator.origin, Origin::Source(s) if s.node_id == node))
            .unwrap();
        block.terminator.kind = T::Jump(match change {
            "ContinueExit" | "BreakOuter" => exit,
            "BreakCondition" | "ContinueOuter" => BlockId(head),
            _ => panic!("unknown control mutation"),
        });
    }
    program
}

fn check_loop_control_proofs(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    for (
        source,
        source_name,
        stem,
        properties,
        hir_fuel,
        mir_fuel,
        increment,
        normal_limit,
        specification,
        changes,
    ) in [
        (
            experiment::loops::CONTROL_SOURCE,
            "loop_control",
            "LoopControl",
            experiment::loops::CONTROL_PROPERTIES,
            experiment::loops::CONTROL_HIR_FUEL,
            experiment::loops::CONTROL_MIR_FUEL,
            6,
            250,
            "control",
            ["ContinueExit", "BreakCondition", "BranchTargets"].as_slice(),
        ),
        (
            experiment::loops::NESTED_SOURCE,
            "nested_loop_control",
            "NestedControl",
            experiment::loops::NESTED_PROPERTIES,
            experiment::loops::NESTED_HIR_FUEL,
            experiment::loops::NESTED_MIR_FUEL,
            2,
            254,
            "nested",
            ["ContinueOuter", "BreakOuter"].as_slice(),
        ),
    ] {
        let hir = compile_to_ir(source).unwrap();
        let mir = cerune_lang::mir::lower(&hir).unwrap();
        let generated = experiment::loops::emit(&hir, &mir, hir_fuel, mir_fuel).unwrap();
        fs::write(
            directory.join(format!("{source_name}.ceir")),
            cerune_lang::ir::text::emit(&hir),
        )
        .unwrap();
        fs::write(
            directory.join(format!("{source_name}.mir.txt")),
            cerune_lang::mir::text::emit(&mir),
        )
        .unwrap();
        fs::write(directory.join(format!("{stem}Generated.lean")), &generated).unwrap();
        let verified = format!("{generated}\n{properties}");
        let file = directory.join(format!("{stem}Verified.lean"));
        fs::write(&file, &verified).unwrap();
        let output = run(&file, false);
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
        let log = String::from_utf8_lossy(&output.stdout);
        assert!(
            !log.contains("warning:") && !log.contains("error:"),
            "{log}"
        );
        for name in [
            "loop_translation_correct".to_owned(),
            "loop_completed".to_owned(),
            format!("{specification}_expected"),
            format!("mir_{specification}_expected"),
        ] {
            assert!(
                log.contains(&format!(
                    "'CeruneProof.{name}' depends on axioms: [propext]"
                )),
                "{log}"
            );
        }
        check_loop_execution(directory, run, &generated, source, stem, |input| {
            (input < normal_limit).then_some(input + increment)
        });

        for change in changes {
            let changed = changed_control_mir(&hir, &mir, change);
            let bad = experiment::loops::emit(&hir, &changed, hir_fuel, mir_fuel).unwrap();
            let path = directory.join(format!("Rejected{stem}{change}.lean"));
            fs::write(&path, bad).unwrap();
            fs::write(
                directory.join(format!("Rejected{stem}{change}.mir.txt")),
                cerune_lang::mir::text::emit(&changed),
            )
            .unwrap();
            assert_false_proof(run(&path, false));
        }

        // 正常に完了する最小の上限と、その直前の未完了を観測します。
        let path = directory.join(format!("{stem}Bounds.lean"));
        let definitions = loop_definitions(&generated);
        fs::write(&path, format!("{definitions}\n\
            example : CeruneProof.evalLoop CeruneProof.loopReference {} 0 = .exhausted := by decide\n\
            example : CeruneProof.evalMirWithFuel CeruneProof.mirReference {} 0 = .exhausted := by decide\n\
            example : CeruneProof.evalLoop ⟨0, [.breakLoop]⟩ 1 0 = .invalid := by decide\n\
            example : CeruneProof.evalLoop ⟨0, [.continueLoop]⟩ 1 0 = .invalid := by decide\n", hir_fuel - 1, mir_fuel - 1)).unwrap();
        let output = run(&path, false);
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );

        let path = directory.join(format!("Rejected{stem}Property.lean"));
        let old = format!("input < {normal_limit}");
        let bad = verified.replacen(&old, &format!("input < {}", normal_limit + 1), 1);
        assert_ne!(bad, verified);
        fs::write(&path, bad).unwrap();
        assert_false_proof(run(&path, false));
    }
}

fn loop_definitions(generated: &str) -> &str {
    // 証明で使った定義をそのまま実行します。別のモデルを生成し直しません。
    generated
        .strip_suffix(experiment::loops::CORRESPONDENCE)
        .expect("generated loop proof suffix")
}

#[test]
fn for_examples_preserve_updates_and_expected_failures() {
    let hir = compile_to_ir(experiment::loops::FOR_SOURCE).unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    assert_eq!(ir_executor::run(&hir).unwrap(), "5\n6\n254\n255\n");
    assert_eq!(
        cerune_lang::mir_executor::run(&mir).unwrap(),
        "5\n6\n254\n255\n"
    );
    assert_eq!(
        run_bytecode(&bytecode::lower(&hir).unwrap()).unwrap(),
        "5\n6\n254\n255\n"
    );
    for (source, changes) in [
        (
            experiment::loops::FOR_SOURCE,
            [
                "ContinueCondition",
                "BreakUpdate",
                "BodyCondition",
                "Initializer",
            ]
            .as_slice(),
        ),
        (
            experiment::loops::FOR_FAILURE_SOURCE,
            ["ContinueCondition", "UpdateOrigin"].as_slice(),
        ),
    ] {
        let hir = compile_to_ir(source).unwrap();
        let mir = cerune_lang::mir::lower(&hir).unwrap();
        let before = mir.clone();
        let generated = experiment::loops::emit(&hir, &mir, 32, 48).unwrap();
        for change in changes {
            let changed = changed_for_mir(&hir, &mir, change);
            cerune_lang::mir::validate(&changed).unwrap();
            assert_ne!(
                generated,
                experiment::loops::emit(&hir, &changed, 32, 48).unwrap()
            );
        }
        assert_eq!(before, mir);
    }
    let hir = compile_to_ir(experiment::loops::FOR_FAILURE_SOURCE).unwrap();
    let direct = ir_executor::run(&hir).unwrap_err();
    let mir = cerune_lang::mir_executor::run(&cerune_lang::mir::lower(&hir).unwrap()).unwrap_err();
    let vm = run_bytecode(&bytecode::lower(&hir).unwrap()).unwrap_err();
    assert_eq!(
        direct.runtime_failure().unwrap().code,
        FailureCode::IntegerOverflow
    );
    assert_eq!(mir.runtime_failure(), direct.runtime_failure());
    assert_eq!(vm.runtime_failure(), direct.runtime_failure());
    assert_eq!(direct.output(), "");
    assert_eq!(mir.output(), "");
    assert_eq!(vm.vm_error().output(), "");
}

fn changed_for_mir(
    hir: &cerune_lang::ir::Program,
    original: &cerune_lang::mir::Program,
    change: &str,
) -> cerune_lang::mir::Program {
    use cerune_lang::{
        ir::BinaryOp,
        mir::{BlockId, InstructionKind as I, Operation as O, Origin, TerminatorKind as T},
    };
    let mut program = original.clone();
    let f = program
        .functions
        .iter_mut()
        .find(|f| f.name == "advance")
        .unwrap();
    let update = f
        .blocks
        .iter()
        .position(|b| {
            matches!(
                b.origin,
                Origin::Derived {
                    reason: "for-update",
                    ..
                }
            )
        })
        .unwrap();
    let head = f
        .blocks
        .iter()
        .position(|b| matches!(b.terminator.kind, T::Branch { .. }))
        .unwrap();
    match change {
        "ContinueCondition" | "BreakUpdate" => {
            let body = &hir
                .function_definitions
                .iter()
                .find(|f| f.name == "advance")
                .unwrap()
                .body;
            let node = control_node(body, change == "BreakUpdate").unwrap();
            let block = f
                .blocks
                .iter_mut()
                .find(|b| matches!(b.terminator.origin, Origin::Source(s) if s.node_id == node))
                .unwrap();
            block.terminator.kind = T::Jump(BlockId(if change == "BreakUpdate" {
                update
            } else {
                head
            }));
        }
        "BodyCondition" => {
            let block = f
                .blocks
                .iter_mut()
                .find(|b| {
                    matches!(b.terminator.kind, T::Jump(id) if id.0 == update)
                        && matches!(
                            b.terminator.origin,
                            Origin::Derived {
                                reason: "loop-back",
                                ..
                            }
                        )
                })
                .unwrap();
            block.terminator.kind = T::Jump(BlockId(head));
        }
        "Initializer" => {
            let i = f.blocks[f.entry.0]
                .instructions
                .iter_mut()
                .find(|i| matches!(i.kind, I::Store { .. }))
                .unwrap();
            let I::Store { root, value, .. } = &mut i.kind else {
                unreachable!()
            };
            *value = *root;
        }
        "UpdateOrigin" => {
            let i = f.blocks[update]
                .instructions
                .iter_mut()
                .find(|i| {
                    matches!(
                        i.kind,
                        I::Assign {
                            value: O::Binary {
                                op: BinaryOp::Add,
                                ..
                            },
                            ..
                        }
                    )
                })
                .unwrap();
            let mut origin = i.origin.source().unwrap();
            origin.node_id.0 += 1000;
            i.origin = Origin::Source(origin);
        }
        _ => panic!("unknown for mutation"),
    }
    program
}

fn check_for_proofs(directory: &Path, run: &impl Fn(&Path, bool) -> std::process::Output) {
    for (source, source_name, stem, properties, hir_fuel, mir_fuel, specification, changes) in [
        (
            experiment::loops::FOR_SOURCE,
            "for_control",
            "For",
            experiment::loops::FOR_PROPERTIES,
            experiment::loops::FOR_HIR_FUEL,
            experiment::loops::FOR_MIR_FUEL,
            "for",
            [
                "ContinueCondition",
                "BreakUpdate",
                "BodyCondition",
                "Initializer",
            ]
            .as_slice(),
        ),
        (
            experiment::loops::FOR_FAILURE_SOURCE,
            "for_update_failure",
            "ForFailure",
            experiment::loops::FOR_FAILURE_PROPERTIES,
            experiment::loops::FOR_FAILURE_HIR_FUEL,
            experiment::loops::FOR_FAILURE_MIR_FUEL,
            "for_failure",
            ["ContinueCondition", "UpdateOrigin"].as_slice(),
        ),
    ] {
        let hir = compile_to_ir(source).unwrap();
        let mir = cerune_lang::mir::lower(&hir).unwrap();
        let generated = experiment::loops::emit(&hir, &mir, hir_fuel, mir_fuel).unwrap();
        assert_eq!(
            loop_definitions(&generated).trim_end(),
            experiment::loops::definitions(&hir, &mir, hir_fuel, mir_fuel)
                .unwrap()
                .trim_end()
        );
        fs::write(
            directory.join(format!("{source_name}.ceir")),
            cerune_lang::ir::text::emit(&hir),
        )
        .unwrap();
        fs::write(
            directory.join(format!("{source_name}.mir.txt")),
            cerune_lang::mir::text::emit(&mir),
        )
        .unwrap();
        fs::write(directory.join(format!("{stem}Generated.lean")), &generated).unwrap();
        let verified = format!("{generated}\n{properties}");
        let file = directory.join(format!("{stem}Verified.lean"));
        fs::write(&file, &verified).unwrap();
        let output = run(&file, false);
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
        let log = String::from_utf8_lossy(&output.stdout);
        assert!(
            !log.contains("warning:") && !log.contains("error:"),
            "{log}"
        );
        for name in [
            "loop_translation_correct".to_owned(),
            "loop_completed".to_owned(),
            format!("{specification}_expected"),
            format!("mir_{specification}_expected"),
        ] {
            assert!(
                log.contains(&format!(
                    "'CeruneProof.{name}' depends on axioms: [propext]"
                )),
                "{log}"
            );
        }
        check_loop_execution(directory, run, &generated, source, stem, |input| {
            (stem == "For" && input < 251).then_some(input + 5)
        });
        for change in changes {
            let changed = changed_for_mir(&hir, &mir, change);
            // 有限に完了する誤変換は増やした上限でも意味が違うことを検査します。
            let bad = experiment::loops::emit(&hir, &changed, hir_fuel, mir_fuel + 16).unwrap();
            let path = directory.join(format!("Rejected{stem}{change}.lean"));
            fs::write(&path, bad).unwrap();
            fs::write(
                directory.join(format!("Rejected{stem}{change}.mir.txt")),
                cerune_lang::mir::text::emit(&changed),
            )
            .unwrap();
            assert_false_proof(run(&path, false));
        }
        let definitions = loop_definitions(&generated);
        let path = directory.join(format!("{stem}Bounds.lean"));
        fs::write(&path, format!("{definitions}\n\
            example : CeruneProof.evalLoop CeruneProof.loopReference {} 0 = .exhausted := by decide\n\
            example : CeruneProof.evalMirWithFuel CeruneProof.mirReference {} 0 = .exhausted := by decide\n", hir_fuel - 1, mir_fuel - 1)).unwrap();
        let output = run(&path, false);
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );

        let (old, replacement) = if stem == "For" {
            ("input < 251", "input < 252")
        } else {
            ("input < 255", "input < 254")
        };
        let bad = verified.replacen(old, replacement, 1);
        assert_ne!(verified, bad);
        let path = directory.join(format!("Rejected{stem}Property.lean"));
        fs::write(&path, bad).unwrap();
        assert_false_proof(run(&path, false));
    }
}
