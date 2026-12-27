//! Inventory the operations encoded in a checked image, including unused functions.
use super::Loaded;
use crate::{
    bytecode::{BytecodeProgram, InstructionKind},
    ir::{ExprKind, Program, StatementKind, visit_program},
};
use std::collections::BTreeSet;

const CLOCK: &str = "time.monotonic_ns";
const ARGUMENT_COUNT: &str = "arguments.count";
const ARGUMENT_GET: &str = "arguments.get";
const READ_LINE: &str = "stdin.read-line";
const PRINT: &str = "stdout.print";
const WRITE: &str = "stdout.write";
const FLUSH: &str = "stdout.flush";
const READ_TEXT: &str = "file.read-text";
const READ_BYTES: &str = "file.read-bytes";
const WRITE_NEW: &str = "file.write-new";
const WRITE_BYTES_NEW: &str = "file.write-bytes-new";
const PROCESS_RUN: &str = "process.run";

impl Loaded<Program> {
    /// List I/O operations in the stored IR, including both arms of each branch.
    pub fn operations(&self) -> BTreeSet<&'static str> {
        let mut expressions = BTreeSet::new();
        let mut statements = BTreeSet::new();
        visit_program(
            self.program(),
            &mut |expr| {
                expressions.insert(match &expr.kind {
                    ExprKind::MonotonicNs => CLOCK,
                    ExprKind::ArgumentCount => ARGUMENT_COUNT,
                    ExprKind::ArgumentGet { .. } => ARGUMENT_GET,
                    ExprKind::ReadLine { .. } => READ_LINE,
                    ExprKind::FileReadText { .. } => READ_TEXT,
                    ExprKind::FileReadBytes { .. } => READ_BYTES,
                    ExprKind::ProcessRun { .. } => PROCESS_RUN,
                    ExprKind::Task { operation, .. } => operation.name(),
                    _ => return,
                });
            },
            &mut |stmt| {
                statements.insert(match &stmt.kind {
                    StatementKind::Print { .. } => PRINT,
                    StatementKind::Write { .. } => WRITE,
                    StatementKind::Flush => FLUSH,
                    StatementKind::FileWriteNew { .. } => WRITE_NEW,
                    StatementKind::FileWriteBytesNew { .. } => WRITE_BYTES_NEW,
                    _ => return,
                });
            },
        );
        expressions.append(&mut statements);
        expressions
    }
}

impl Loaded<BytecodeProgram> {
    /// List I/O operations in the VM entry point and all stored function bodies.
    pub fn operations(&self) -> BTreeSet<&'static str> {
        let program = self.program();
        // Constant initializers cannot perform I/O or read a clock.
        program
            .instructions
            .iter()
            .chain(program.functions.iter().flat_map(|f| &f.instructions))
            .filter_map(|step| {
                Some(match &step.kind {
                    InstructionKind::MonotonicNs => CLOCK,
                    InstructionKind::ArgumentCount => ARGUMENT_COUNT,
                    InstructionKind::ArgumentGet => ARGUMENT_GET,
                    InstructionKind::ReadLine => READ_LINE,
                    InstructionKind::Print(_) => PRINT,
                    InstructionKind::Write { .. } => WRITE,
                    InstructionKind::Flush => FLUSH,
                    InstructionKind::FileReadText => READ_TEXT,
                    InstructionKind::FileReadBytes => READ_BYTES,
                    InstructionKind::FileWriteNew => WRITE_NEW,
                    InstructionKind::FileWriteBytesNew => WRITE_BYTES_NEW,
                    InstructionKind::ProcessRun { .. } => PROCESS_RUN,
                    InstructionKind::Task { operation, .. } => operation.name(),
                    _ => return None,
                })
            })
            .collect()
    }
}

#[test]
fn both_images_include_unused_file_functions_and_count_repeated_print_once() {
    use super::{load_ir, load_vm, save_ir_with_sources, save_vm_with_sources};
    use std::num::NonZeroU32;

    let app = crate::modules::from_source(r#"import "std:fs" as fs; print(7); print(8);"#).unwrap();
    let program = app.to_ir().unwrap();
    let ir = save_ir_with_sources(&program, &app.sources, NonZeroU32::MIN).unwrap();
    let vm = save_vm_with_sources(&program, &app.sources, NonZeroU32::MIN).unwrap();
    let expected = BTreeSet::from(["file.read-text", "file.write-new", "stdout.print"]);
    assert_eq!(load_ir(&ir[..]).unwrap().operations(), expected);
    assert_eq!(load_vm(&vm[..]).unwrap().operations(), expected);
}
