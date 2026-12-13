pub mod arguments;
pub(crate) mod array_heap;
pub mod call;
pub mod clock;
pub mod db;
pub mod ffi;
pub mod files;
pub mod float_output;
pub mod input;
pub mod net;
pub(crate) mod numeric;
pub mod output;
pub mod process;
pub(crate) mod string_heap;
pub mod task;
pub mod trace;
pub(crate) mod value;

// 出力経路をまたいで照合する、ソースに由来する実行時停止の契約です。

use crate::{ir::NodeId, source::Span, vm::VmErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureCode {
    AllocationSizeOverflow,
    AllocationLimitExceeded,
    AllocationFailed,
    IntegerOverflow,
    DivisionByZero,
    DivisionOverflow,
    RemainderByZero,
    InvalidShiftCount,
    IntegerConversionOutOfRange,
    ConversionOutOfRange,
    ConversionInexact,
    ConversionNotFinite,
    ConversionNaN,
    ConversionNegativeZero,
    ArrayIndexOutOfBounds,
    ArrayRangeOutOfBounds,
    ArrayLengthOutOfRange,
    Clock(clock::Error),
    Foreign(ffi::Error),
}

impl FailureCode {
    pub const fn name(self) -> &'static str {
        match self {
            Self::AllocationSizeOverflow => "allocation-size-overflow",
            Self::AllocationLimitExceeded => "allocation-limit-exceeded",
            Self::AllocationFailed => "allocation-failed",
            Self::IntegerOverflow => "integer-overflow",
            Self::DivisionByZero => "division-by-zero",
            Self::DivisionOverflow => "division-overflow",
            Self::RemainderByZero => "remainder-by-zero",
            Self::InvalidShiftCount => "invalid-shift-count",
            Self::IntegerConversionOutOfRange => "integer-conversion-out-of-range",
            Self::ConversionOutOfRange => "conversion-out-of-range",
            Self::ConversionInexact => "conversion-inexact",
            Self::ConversionNotFinite => "conversion-not-finite",
            Self::ConversionNaN => "conversion-nan",
            Self::ConversionNegativeZero => "conversion-negative-zero",
            Self::ArrayIndexOutOfBounds => "array-index-out-of-bounds",
            Self::ArrayRangeOutOfBounds => "array-range-out-of-bounds",
            Self::Clock(e) => e.name(),
            Self::Foreign(e) => e.name(),
            Self::ArrayLengthOutOfRange => "array-length-out-of-range",
        }
    }

    /// 壊れたbytecode等のVM内部エラーを、言語の停止理由へ偽装しません。
    pub fn from_vm(kind: VmErrorKind) -> Option<Self> {
        use crate::vm::NumericConversionFailure as C;
        Some(match kind {
            VmErrorKind::AllocationSizeOverflow => Self::AllocationSizeOverflow,
            VmErrorKind::AllocationLimitExceeded => Self::AllocationLimitExceeded,
            VmErrorKind::AllocationFailed => Self::AllocationFailed,
            VmErrorKind::IntegerOverflow { .. } => Self::IntegerOverflow,
            VmErrorKind::DivisionByZero => Self::DivisionByZero,
            VmErrorKind::DivisionOverflow => Self::DivisionOverflow,
            VmErrorKind::RemainderByZero => Self::RemainderByZero,
            VmErrorKind::InvalidShiftCount { .. } => Self::InvalidShiftCount,
            VmErrorKind::IntegerConversionOutOfRange { .. } => Self::IntegerConversionOutOfRange,
            VmErrorKind::NumericConversionFailed { reason, .. } => match reason {
                C::OutOfRange => Self::ConversionOutOfRange,
                C::Inexact => Self::ConversionInexact,
                C::NotFinite => Self::ConversionNotFinite,
                C::NaN => Self::ConversionNaN,
                C::NegativeZero => Self::ConversionNegativeZero,
            },
            VmErrorKind::ArrayIndexOutOfBounds { .. } => Self::ArrayIndexOutOfBounds,
            VmErrorKind::ArrayRangeOutOfBounds => Self::ArrayRangeOutOfBounds,
            VmErrorKind::Clock(e) => Self::Clock(e),
            VmErrorKind::Foreign(e) => Self::Foreign(e),
            VmErrorKind::ArrayLengthOutOfRange => Self::ArrayLengthOutOfRange,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeFailure {
    pub code: FailureCode,
    pub node_id: NodeId,
    pub span: Span,
}

impl RuntimeFailure {
    /// ASCIIのみ。パス・ソース本文・実行時の値を含めません。
    pub fn record(self) -> String {
        format!(
            "runtime-v1 code={} node={}{} bytes={}..{}",
            self.code.name(),
            self.node_id.0,
            self.span.source_id().record_field(),
            self.span.start(),
            self.span.end()
        )
    }
}

/// Files, command-line arguments and explicitly opened services for one execution.
pub struct RunResources<'a, B, P> {
    pub clock: clock::Clock,
    pub files: &'a mut files::Files<B>,
    pub ffi: Option<&'a mut crate::runtime::ffi::Registry>,
    pub network: Option<&'a mut net::Network>,
    pub arguments: &'a arguments::Arguments,
    pub processes: Option<(&'a mut process::Processes<P>, usize)>,
    #[cfg(feature = "sqlite")]
    pub database: Option<(&'a mut db::sqlite::Database, &'a mut Option<db::Report>)>,
}
impl<'a, B, P> RunResources<'a, B, P> {
    pub fn new(
        files: &'a mut files::Files<B>,
        arguments: &'a arguments::Arguments,
        processes: Option<(&'a mut process::Processes<P>, usize)>,
    ) -> Self {
        Self {
            clock: clock::Clock::default(),
            files,
            arguments,
            processes,
            ffi: None,
            network: None,
            #[cfg(feature = "sqlite")]
            database: None,
        }
    }
}
/// 実行前に指定するソース関数の深さ上限と、任意の観測件数です。
pub struct RunOptions {
    pub call_depth_limit: std::num::NonZeroU32,
    pub trace_event_limit: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_record_does_not_include_vm_internals_or_source_text() {
        assert_eq!(
            RuntimeFailure {
                code: FailureCode::DivisionByZero,
                node_id: NodeId(2),
                span: Span::new(6, 11)
            }
            .record(),
            "runtime-v1 code=division-by-zero node=2 bytes=6..11"
        );
        assert_eq!(FailureCode::from_vm(VmErrorKind::StackUnderflow), None);
        assert_eq!(
            FailureCode::from_vm(VmErrorKind::InstructionOutOfBounds),
            None
        );
    }
}
