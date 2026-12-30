//! Cerune IR から QBE IL を生成します。`backend-qbe` を省いたビルドでは、各関数が
//! 有効化の手順を示す診断を返します。
use crate::{diagnostic::Diagnostic, ir as cerune_ir};

#[cfg(feature = "backend-qbe")]
use super::emit_configured;

/// このライブラリに QBE IL の生成処理を組み込んだかどうかを示します。
pub const ENABLED: bool = cfg!(feature = "backend-qbe");
/// 生成処理を省いた場合に、Rust API と CLI が共通で返す案内です。
pub const DISABLED_MESSAGE: &str =
    "QBE backend is disabled in this build. Rebuild with --features backend-qbe.";

/// 文字列、動的配列、入出力と診断に使う OS の呼出し規約を選びます。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    X86_64UnknownLinuxGnu,
    X86_64PcWindowsMsvc,
}

impl Target {
    pub const fn triple(self) -> &'static str {
        match self {
            Self::X86_64UnknownLinuxGnu => "x86_64-unknown-linux-gnu",
            Self::X86_64PcWindowsMsvc => "x86_64-pc-windows-msvc",
        }
    }
    pub const fn qbe_name(self) -> &'static str {
        match self {
            Self::X86_64UnknownLinuxGnu => "amd64_sysv",
            Self::X86_64PcWindowsMsvc => "amd64_win",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "x86_64-unknown-linux-gnu" => Some(Self::X86_64UnknownLinuxGnu),
            "x86_64-pc-windows-msvc" => Some(Self::X86_64PcWindowsMsvc),
            _ => None,
        }
    }
}

pub fn emit_qbe(program: &cerune_ir::Program) -> Result<String, Diagnostic> {
    emit_qbe_with_target(program, None)
}

pub fn emit_qbe_with_target(
    program: &cerune_ir::Program,
    target: Option<Target>,
) -> Result<String, Diagnostic> {
    emit_qbe_with_argument_limits(program, target, Default::default())
}

/// 起動時に受け取る引数の個数とバイト数に上限を指定します。
pub fn emit_qbe_with_argument_limits(
    program: &cerune_ir::Program,
    target: Option<Target>,
    limits: crate::runtime::arguments::Limits,
) -> Result<String, Diagnostic> {
    emit_configured(program, target, limits, None, false)
}

/// ソース中の関数を呼び出せる深さを指定します。使用するスタックの量は実行環境によって変わります。
pub fn emit_qbe_with_call_limit(
    program: &cerune_ir::Program,
    target: Target,
    limit: std::num::NonZeroU32,
) -> Result<String, Diagnostic> {
    emit_configured(
        program,
        Some(target),
        Default::default(),
        Some(limit),
        false,
    )
}

/// 引数と関数の呼出しの深さにそれぞれ上限を指定します。
pub fn emit_qbe_with_runtime_limits(
    program: &cerune_ir::Program,
    target: Option<Target>,
    arguments: crate::runtime::arguments::Limits,
    calls: std::num::NonZeroU32,
) -> Result<String, Diagnostic> {
    emit_qbe_for_execution(program, target, arguments, calls, false)
}

/// 実行記録を有効にした IL は、同じ生成先向けの trace-v1 保存処理とリンクします。
pub fn emit_qbe_for_execution(
    program: &cerune_ir::Program,
    target: Option<Target>,
    arguments: crate::runtime::arguments::Limits,
    calls: std::num::NonZeroU32,
    with_trace: bool,
) -> Result<String, Diagnostic> {
    emit_configured(program, target, arguments, Some(calls), with_trace)
}

#[cfg(not(feature = "backend-qbe"))]
fn emit_configured(
    _program: &cerune_ir::Program,
    _target: Option<Target>,
    _limits: crate::runtime::arguments::Limits,
    _call_limit: Option<std::num::NonZeroU32>,
    _with_trace: bool,
) -> Result<String, Diagnostic> {
    Err(Diagnostic::without_span(DISABLED_MESSAGE))
}

#[cfg(all(test, not(feature = "backend-qbe")))]
mod tests {
    use super::*;
    use std::num::NonZeroU32;

    #[test]
    fn public_entry_points_report_the_disabled_backend() {
        let source = "print(7);";
        let program = crate::compile_to_ir(source).unwrap();
        let target = Target::X86_64UnknownLinuxGnu;
        let calls = NonZeroU32::new(8).unwrap();
        for result in [
            crate::compile_to_qbe(source),
            crate::compile_to_qbe_with_target(source, Some(target)),
            crate::codegen::emit_qbe(&program),
            emit_qbe_with_target(&program, Some(target)),
            emit_qbe_with_argument_limits(&program, Some(target), Default::default()),
            emit_qbe_with_call_limit(&program, target, calls),
            emit_qbe_with_runtime_limits(&program, None, Default::default(), calls),
            emit_qbe_for_execution(&program, Some(target), Default::default(), calls, true),
        ] {
            assert_eq!(
                result.unwrap_err(),
                Diagnostic::without_span(DISABLED_MESSAGE)
            );
        }
    }
}
