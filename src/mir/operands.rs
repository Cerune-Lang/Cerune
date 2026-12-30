//! 演算の意味を変えずに、局所値参照の表現だけを写します。
use super::{InstructionKind as I, Operation as O};

impl<R: Copy> O<R> {
    pub fn map_operands<S>(&self, mut f: impl FnMut(R) -> S) -> O<S> {
        match self {
            O::Literal(v) => O::Literal(v.clone()),
            O::Copy(v) => O::Copy(f(*v)),
            O::Unary { op, value } => O::Unary {
                op: *op,
                value: f(*value),
            },
            O::Binary { op, left, right } => O::Binary {
                op: *op,
                left: f(*left),
                right: f(*right),
            },
            O::ConvertInteger {
                value,
                from,
                to,
                syntax,
            } => O::ConvertInteger {
                value: f(*value),
                from: *from,
                to: *to,
                syntax: *syntax,
            },
            O::ConvertNumeric {
                value,
                from,
                to,
                mode,
                syntax,
            } => O::ConvertNumeric {
                value: f(*value),
                from: *from,
                to: *to,
                mode: *mode,
                syntax: *syntax,
            },
            O::Array(v) => O::Array(v.iter().map(|v| f(*v)).collect()),
            O::Construct { ty, base, fields } => O::Construct {
                ty: *ty,
                base: base.map(&mut f),
                fields: fields.iter().map(|(id, v)| (*id, f(*v))).collect(),
            },
            O::Field { base, ty, field } => O::Field {
                base: f(*base),
                ty: *ty,
                field: *field,
            },
            O::Index { base, index } => O::Index {
                base: f(*base),
                index: f(*index),
            },
            O::Call {
                function,
                arguments,
                ownership,
            } => O::Call {
                function: *function,
                arguments: arguments.iter().map(|v| f(*v)).collect(),
                ownership: ownership.clone(),
            },
            O::BorrowFixed { source, path } => O::BorrowFixed {
                source: f(*source),
                path: path.clone(),
            },
            O::ArrayCapacity(v) => O::ArrayCapacity(f(*v)),
            O::ArrayLength(v) => O::ArrayLength(f(*v)),
            O::MonotonicNs => O::MonotonicNs,
            O::ArgumentCount => O::ArgumentCount,
            O::ArgumentGet(v) => O::ArgumentGet(f(*v)),
            O::DatabaseRun {
                request,
                request_type,
                outcome_type,
            } => O::DatabaseRun {
                request: f(*request),
                request_type: *request_type,
                outcome_type: *outcome_type,
            },
            O::FfiCall {
                operation,
                arguments,
                outcome_type,
            } => O::FfiCall {
                operation: *operation,
                arguments: arguments.iter().map(|v| f(*v)).collect(),
                outcome_type: *outcome_type,
            },
            O::Task {
                operation,
                arguments,
                outcome_type,
            } => O::Task {
                operation: *operation,
                arguments: arguments.iter().map(|v| f(*v)).collect(),
                outcome_type: *outcome_type,
            },
            O::Tcp {
                operation,
                arguments,
                outcome_type,
            } => O::Tcp {
                operation: *operation,
                arguments: arguments.iter().map(|v| f(*v)).collect(),
                outcome_type: *outcome_type,
            },
            O::ProcessRun {
                request,
                request_type,
                outcome_type,
            } => O::ProcessRun {
                request: f(*request),
                request_type: *request_type,
                outcome_type: *outcome_type,
            },
            O::FileReadText { name, max_bytes } => O::FileReadText {
                name: f(*name),
                max_bytes: f(*max_bytes),
            },
            O::FileReadBytes { name, max_bytes } => O::FileReadBytes {
                name: f(*name),
                max_bytes: f(*max_bytes),
            },
            O::ReadLine(v) => O::ReadLine(f(*v)),
            O::StringByteAt { value, index } => O::StringByteAt {
                value: f(*value),
                index: f(*index),
            },
            O::StringByteLength(v) => O::StringByteLength(f(*v)),
            O::StringFromUtf8Bytes { bytes, start, end } => O::StringFromUtf8Bytes {
                bytes: f(*bytes),
                start: f(*start),
                end: f(*end),
            },
            O::StringConcat { left, right } => O::StringConcat {
                left: f(*left),
                right: f(*right),
            },
            O::ArrayReserve {
                array,
                total,
                element_width,
            } => O::ArrayReserve {
                array: f(*array),
                total: f(*total),
                element_width: *element_width,
            },
            O::ArrayAllocate {
                length,
                element_width,
            } => O::ArrayAllocate {
                length: f(*length),
                element_width: *element_width,
            },
            O::ArrayReleaseOwner(v) => O::ArrayReleaseOwner(f(*v)),
        }
    }
}
impl<R: Copy> I<R> {
    /// 書込み先も含みます。読取り集合とは区別します。
    pub fn map_operands<S>(&self, mut f: impl FnMut(R) -> S) -> I<S> {
        match self {
            I::Assign { destination, value } => I::Assign {
                destination: f(*destination),
                value: value.map_operands(f),
            },
            I::Call {
                function,
                arguments,
                ownership,
            } => I::Call {
                function: *function,
                arguments: arguments.iter().map(|v| f(*v)).collect(),
                ownership: ownership.clone(),
            },
            I::CheckIndex { root, path } => I::CheckIndex {
                root: f(*root),
                path: path.iter().map(|v| f(*v)).collect(),
            },
            I::Store { root, path, value } => I::Store {
                root: f(*root),
                path: path.iter().map(|v| f(*v)).collect(),
                value: f(*value),
            },
            I::FileWriteNew {
                name,
                text,
                max_bytes,
            } => I::FileWriteNew {
                name: f(*name),
                text: f(*text),
                max_bytes: f(*max_bytes),
            },
            I::FileWriteBytesNew {
                name,
                bytes,
                max_bytes,
            } => I::FileWriteBytesNew {
                name: f(*name),
                bytes: f(*bytes),
                max_bytes: f(*max_bytes),
            },
            I::Flush => I::Flush,
            I::Output {
                value,
                newline,
                quoted,
            } => I::Output {
                value: f(*value),
                newline: *newline,
                quoted: *quoted,
            },
            I::ArrayInitialize { array, value } => I::ArrayInitialize {
                array: f(*array),
                value: f(*value),
            },
            I::ArrayOpenSlot { value } => I::ArrayOpenSlot { value: f(*value) },
            I::ArrayRetain { value } => I::ArrayRetain { value: f(*value) },
            I::ArrayFree { value } => I::ArrayFree { value: f(*value) },
            I::ArrayIndexCheck { length, index } => I::ArrayIndexCheck {
                length: f(*length),
                index: f(*index),
            },
            I::ArrayRangeCheck { length, start, end } => I::ArrayRangeCheck {
                length: f(*length),
                start: f(*start),
                end: f(*end),
            },
            I::StringManage { value, retain } => I::StringManage {
                value: f(*value),
                retain: *retain,
            },
        }
    }
}
