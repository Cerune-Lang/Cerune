use std::fmt::Write;

use crate::runtime::{FailureCode, RuntimeFailure};

use super::ir::{Instruction, Origin};

pub(super) fn helper_name(instruction: &Instruction, origin: Origin) -> String {
    let base = match instruction {
        Instruction::Output { kind, newline, .. } => {
            format!("cerune_output_{kind}_lf{}", u8::from(*newline))
        }
        Instruction::ArrayReserve { width, stride } => {
            format!("cerune_array_reserve_w{width}_s{stride}")
        }
        Instruction::ArrayAllocate { width, stride } => {
            format!("cerune_array_allocate_w{width}_s{stride}")
        }
        Instruction::ArrayAddress => "cerune_array_index".into(),
        Instruction::ArrayIndexCheck => "cerune_slice_index".into(),
        Instruction::ArrayRangeCheck => "cerune_array_range".into(),
        Instruction::MonotonicNs => "cerune_monotonic_ns".into(),
        Instruction::ArgumentCount => "cerune_arguments_count".into(),
        Instruction::ArgumentGet => "cerune_arguments_get".into(),
        Instruction::DatabaseRun { request, outcome } => {
            format!("cerune_db_run_{request}_{outcome}")
        }
        Instruction::Tcp { operation, outcome } => {
            format!("cerune_tcp_{}_{outcome}", operation.name())
        }
        Instruction::ProcessRun { request, outcome } => {
            format!("cerune_process_run_{request}_{outcome}")
        }
        Instruction::ReadLine => "cerune_input_read_line".into(),
        Instruction::FileReadBytes => "cerune_file_read_bytes".into(),
        Instruction::FileWriteBytesNew => "cerune_file_write_bytes_new".into(),
        Instruction::FileReadText => "cerune_file_read_text".into(),
        Instruction::FileWriteNew => "cerune_file_write_new".into(),
        Instruction::StringByteAt => "cerune_string_byte_at".into(),
        Instruction::StringConcat => "cerune_string_concat".into(),
        Instruction::StringFromUtf8Bytes => "cerune_string_from_utf8_bytes".into(),
        Instruction::ConvertNumeric { conversion } => conversion.helper(),
        Instruction::IntegerBinary { op, ty } => op.helper(*ty),
        Instruction::CheckIntegerRange { ty, failure } => {
            format!("cerune_check_{}_{}", ty.name(), failure.name())
        }
        Instruction::CheckedI64Add => "cerune_i64_add".into(),
        Instruction::CheckedI64Sub => "cerune_i64_sub".into(),
        Instruction::CheckedI64Mul => "cerune_i64_mul".into(),
        Instruction::CheckedI64DivS => "cerune_i64_div".into(),
        _ => unreachable!("only checked operations have specialized helpers"),
    };
    format!(
        "{base}_n{}_b{}_{}",
        origin.node_id.0,
        origin.span.start(),
        origin.span.end()
    )
}

/// 停止した式の位置と理由から、診断に出力するバイト列とトレースの記録を生成します。
pub(super) fn emit(record: RuntimeFailure, prefix: &str, output: &mut super::trace::WatText) {
    if output.tracing() {
        output.event(
            crate::codegen::trace::stop_row(record.code, record.node_id, record.span),
            prefix,
        );
    }
    // バイト定数を手で復号せず、生成物から理由とソース位置を読めるようにします。
    writeln!(output, "{prefix};; cerune: {}", record.record()).unwrap();
    for byte in format!("cerune: {}\n", record.record()).bytes() {
        writeln!(
            output,
            "{prefix}i32.const {byte}\n{prefix}call $write_error_byte"
        )
        .unwrap();
    }
    writeln!(output, "{prefix}unreachable").unwrap();
}

pub(super) fn emit_if(
    condition: &str,
    code: FailureCode,
    origin: Origin,
    output: &mut super::trace::WatText,
) {
    output.push_str(condition);
    output.push_str("    if\n");
    emit(
        RuntimeFailure {
            code,
            node_id: origin.node_id,
            span: origin.span,
        },
        "      ",
        output,
    );
    output.push_str("    end\n");
}
