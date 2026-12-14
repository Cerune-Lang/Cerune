use std::fmt::Write;

use crate::{codegen::IntegerBinaryOp, types::IntegerType};

pub(super) fn emit_support(op: IntegerBinaryOp, ty: IntegerType, output: &mut String) {
    if ty == IntegerType::U64 {
        return super::unsigned::emit_binary(op, output);
    }
    writeln!(
        output,
        "static int64_t {}(int64_t left, int64_t right, const char *origin) {{",
        op.helper(ty)
    )
    .unwrap();
    match op {
        IntegerBinaryOp::Add
        | IntegerBinaryOp::Subtract
        | IntegerBinaryOp::Multiply
        | IntegerBinaryOp::Divide => unreachable!("u64 operations are emitted above"),
        IntegerBinaryOp::BitAnd | IntegerBinaryOp::BitOr | IntegerBinaryOp::BitXor => {
            let symbol = match op {
                IntegerBinaryOp::BitAnd => "&",
                IntegerBinaryOp::BitOr => "|",
                IntegerBinaryOp::BitXor => "^",
                _ => unreachable!(),
            };
            writeln!(output, "    return left {symbol} right;").unwrap();
        }
        IntegerBinaryOp::Wrapping(op) => {
            let mask = (1u128 << ty.bit_width()) - 1;
            writeln!(
                output,
                "    uint64_t bits = ((uint64_t)left {} (uint64_t)right) & UINT64_C({mask});",
                op.symbol()
            )
            .unwrap();
            if ty.is_signed() {
                // Subtract a representable magnitude instead of casting an out-of-range unsigned value.
                writeln!(
                    output,
                    "    if (bits > UINT64_C({})) return -1 - (int64_t)(UINT64_C({mask}) - bits);",
                    ty.maximum()
                )
                .unwrap();
            }
            output.push_str("    return (int64_t)bits;\n");
        }
        IntegerBinaryOp::Remainder => {
            // Cの最小値 / -1は未定義ですが、Ceruneの余りは0になります。
            output.push_str("    if (right == 0) cerune_runtime_fail(\"remainder-by-zero\", origin);\n    if (right == -1) return 0;\n    return left % right;\n");
        }
        IntegerBinaryOp::ShiftLeft | IntegerBinaryOp::ShiftRight => {
            writeln!(
                output,
                "    if (right < 0 || right >= {}) cerune_runtime_fail(\"invalid-shift-count\", origin);",
                ty.bit_width()
            )
            .unwrap();
            if op == IntegerBinaryOp::ShiftLeft {
                // 負数の右シフトや符号ビットへの左シフトをCの実装に委ねません。
                let lower = if ty.is_signed() {
                    format!("-1 - (int64_t)((uint64_t){}LL >> right)", -1 - ty.minimum())
                } else {
                    "0".to_owned()
                };
                writeln!(
                    output,
                    "    if (left < ({lower}) || left > ({}LL >> right)) cerune_runtime_fail(\"integer-overflow\", origin);",
                    ty.maximum()
                )
                .unwrap();
                if ty.bit_width() == 64 {
                    output.push_str("    if (right == 63) return left == 0 ? 0 : INT64_MIN;\n");
                }
                output.push_str("    return left * (INT64_C(1) << right);\n");
            } else {
                output.push_str("    return left >= 0 ? (int64_t)((uint64_t)left >> right)\n        : -1 - (int64_t)((uint64_t)(-1 - left) >> right);\n");
            }
        }
    }
    output.push_str("}\n\n");
}
