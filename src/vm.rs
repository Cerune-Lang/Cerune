use crate::bytecode::InstructionOrigin;
use crate::runtime::arguments::{self, Arguments};
use crate::runtime::call;
use crate::runtime::files;
use crate::runtime::input::{self, Source};
use crate::runtime::output::{self, Capture, Sink};
use crate::runtime::process::{self, access as process_access};
use crate::runtime::{
    RunOptions,
    trace::{Event, Site, Trace},
};
use crate::runtime::{
    array_heap::{ArrayError, ArrayHeap, ArrayValue},
    float_output,
};
use std::num::NonZeroU32;
mod constant_fields;
#[cfg(test)]
mod frame_tests;
mod string_heap;
use string_heap::{StringHeap, StringValue};
mod numeric;
pub mod render;
pub use numeric::NumericConversionFailure;

use crate::bytecode::{ArrayAccess, BytecodeProgram, InstructionKind, ReturnType, Type};
use crate::types::IntegerType;

/// 整数の桁あふれを起こした演算を表します。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegerOperation {
    Add,
    Subtract,
    Multiply,
    Negate,
    ShiftLeft,
}

/// Cerune VMの実行中に発生した問題の種類を表します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmErrorKind {
    CallDepth(Box<call::Failure>),
    Arguments(Box<arguments::Failure>),
    Files(Box<files::Failure>),
    Input(Box<input::Failure>),
    InvalidFfiOperation,
    InvalidTaskOperation,
    InvalidTcpOperation,
    InvalidProcessOperation,
    InvalidDatabaseOperation,
    DatabaseUnconfigured,
    FileOriginMissing,
    InputOriginMissing,
    ArgumentOriginMissing,
    Output(Box<output::Failure>),
    ArrayRangeOutOfBounds,
    Clock(crate::runtime::clock::Error),
    ClockOriginMissing,
    Foreign(crate::runtime::ffi::Error),
    ArrayLengthOutOfRange,
    InvalidArrayOwnership,
    AllocationSizeOverflow,
    AllocationLimitExceeded,
    AllocationFailed,
    /// bytecodeが既に解放した動的文字列を管理しようとしました。
    InvalidStringOwnership,
    /// bytecodeが対応しない型の組み合わせで切り捨てを要求しました。
    InvalidNumericConversion {
        from: crate::types::NumericType,
        to: crate::types::NumericType,
    },
    /// 変換前後の型と、値を保てなかった理由を保持します。
    NumericConversionFailed {
        from: crate::types::NumericType,
        to: crate::types::NumericType,
        reason: NumericConversionFailure,
    },
    /// シフト量は0以上、左辺の型のビット数未満でなければなりません。
    InvalidShiftCount {
        ty: IntegerType,
        count: i128,
    },
    RemainderByZero,
    /// 明示変換の入力を変換先の範囲で表せませんでした。
    IntegerConversionOutOfRange {
        from: IntegerType,
        to: IntegerType,
    },
    /// bytecodeが整数型の範囲外の値を持っていました。
    InvalidIntegerValue {
        ty: IntegerType,
    },
    InvalidNegationType {
        ty: IntegerType,
    },
    /// 実行位置がbytecodeの範囲外へ到達しました。
    InstructionOutOfBounds,

    /// 存在しないスロットへアクセスしました。
    InvalidSlot {
        slot: usize,
    },

    /// 存在しないproduct typeを使おうとしました。
    InvalidType {
        type_id: usize,
    },

    /// product typeに存在しないfieldを使おうとしました。
    InvalidField {
        type_id: usize,
        field_id: usize,
    },

    /// 存在しない関数を呼び出そうとしました。
    InvalidFunction {
        function_id: usize,
    },

    /// 関数へ渡された引数の数が定義と一致しませんでした。
    InvalidArgumentCount {
        expected: usize,
        actual: usize,
    },

    /// 関数の定義と一致しない方法で値を返そうとしました。
    InvalidReturn,

    /// 初期化前のスロットを読み取りました。
    UninitializedSlot {
        slot: usize,
    },

    /// 別の初期化命令が初期化済みのスロットへ書き込みました。
    SlotAlreadyInitialized {
        slot: usize,
    },

    /// 初期化前のスロットへ再代入しようとしました。
    AssignmentToUninitializedSlot {
        slot: usize,
    },

    /// 不変のスロットへ再代入しようとしました。
    AssignmentToImmutableSlot {
        slot: usize,
    },

    /// 必要な値がスタックにありませんでした。
    StackUnderflow,

    /// 命令が期待した型と実際の値の型が一致しませんでした。
    TypeMismatch {
        expected: Type,
        actual: Type,
    },

    /// その型では利用できない比較命令を実行しようとしました。
    InvalidComparisonType {
        ty: Type,
    },

    /// 整数をゼロで除算しようとしました。
    DivisionByZero,

    /// 整数除算の結果を指定された型で表現できませんでした。
    DivisionOverflow,

    /// 整数演算の結果を指定された型で表現できませんでした。
    IntegerOverflow {
        operation: IntegerOperation,
        ty: Type,
    },

    /// 配列の外側を読み取ろうとしました。
    ArrayIndexOutOfBounds {
        index: i64,
        length: usize,
    },

    /// VM停止時に未使用の値がスタックへ残っていました。
    UnusedStackValues {
        count: usize,
    },
}

/// Cerune VMの実行エラーと発生したbytecode命令位置を表します。
#[derive(Clone, PartialEq, Eq)]
pub struct VmError {
    kind: VmErrorKind,
    instruction_index: usize,
    pub(crate) source_override: Option<Box<crate::bytecode::InstructionOrigin>>,
    function_id: Option<usize>,
    output: Box<str>,
    redact_operands: bool,
}

// Keep captured output and raw operands accessible through explicit accessors.
// Debug formatting is also used by the outer ExecutionError and RunError.
impl std::fmt::Debug for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VmError")
            .field("diagnostic", &render::render_compact(self))
            .field("source_override", &self.source_override)
            .finish_non_exhaustive()
    }
}

impl VmError {
    pub(crate) fn kind_ref(&self) -> &VmErrorKind {
        &self.kind
    }

    pub fn call_failure(&self) -> Option<&call::Failure> {
        match &self.kind {
            VmErrorKind::CallDepth(f) => Some(f),
            _ => None,
        }
    }
    fn new(kind: VmErrorKind, instruction_index: usize) -> Self {
        Self {
            kind,
            instruction_index,
            source_override: None,
            function_id: None,
            output: Box::from(""),
            redact_operands: false,
        }
    }

    const fn in_function(mut self, function_id: usize) -> Self {
        if self.function_id.is_none() {
            self.function_id = Some(function_id);
        }
        self
    }

    /// 計算に使った添字やシフト量を含むエラーを返します。ネットワークから受け取った値が
    /// 含まれる場合があります。診断の表示には `render::render_compact` を使います。
    pub fn kind(&self) -> VmErrorKind {
        self.kind.clone()
    }

    /// `emit-bytecode`の表示と対応する0から始まる命令番号を返します。
    pub const fn instruction_index(&self) -> usize {
        self.instruction_index
    }

    /// エラーが関数内で起きた場合、その関数番号を返します。
    pub const fn function_id(&self) -> Option<usize> {
        self.function_id
    }

    /// 停止するまでに実行されたprintの出力です。失敗で取り消しません。
    pub fn output(&self) -> &str {
        &self.output
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Value {
    BorrowedFixed {
        element: Type,
        values: std::rc::Rc<[Value]>,
    },
    DynamicArray {
        element: Type,
        storage: ArrayValue<Value>,
    },
    Bool(bool),
    String(StringValue),
    Integer(i128, IntegerType),
    F32(f32),
    F64(f64),
    Aggregate {
        type_id: usize,
        fields: Vec<Value>,
    },
    Array {
        element: Type,
        values: std::rc::Rc<[Value]>,
    },
}

impl Value {
    fn project_fields(&self, path: &[crate::ir::FixedField]) -> VmResult<&Self> {
        let mut value = self;
        for step in path {
            value = match value {
                Self::Aggregate { type_id, fields } if *type_id == step.type_id.0 => fields
                    .get(step.field_id.0)
                    .ok_or(VmErrorKind::InvalidField {
                        type_id: *type_id,
                        field_id: step.field_id.0,
                    })?,
                _ => {
                    return Err(VmErrorKind::TypeMismatch {
                        expected: Type::Named(step.type_id.0),
                        actual: value.ty(),
                    });
                }
            };
        }
        Ok(value)
    }

    // 成功時は値の要素型と長さを直接比較し、診断を作るときにだけ型を複製する。
    fn fixed_array(&self, element: &Type, length: usize) -> VmResult<&std::rc::Rc<[Value]>> {
        match self {
            Self::Array {
                element: actual,
                values,
            } if actual == element && values.len() == length => Ok(values),
            _ => Err(VmErrorKind::TypeMismatch {
                expected: Type::Array {
                    element: Box::new(element.clone()),
                    length,
                },
                actual: self.ty(),
            }),
        }
    }

    // 固定長配列を借りて渡す場合も、VM はスライスの引数を DynamicArray として照合します。
    // 型が一致すれば、要素型への参照だけで配列の検査を終えられます。
    fn check_type(&self, expected: &Type) -> VmResult<()> {
        let actual = match (self, expected) {
            (_, Type::Array { element, length }) => {
                return self.fixed_array(element, *length).map(|_| ());
            }
            (
                Self::BorrowedFixed {
                    element: actual, ..
                }
                | Self::DynamicArray {
                    element: actual, ..
                },
                Type::DynamicArray { element },
            ) if actual == element.as_ref() => return Ok(()),
            _ => self.ty(),
        };
        if actual == *expected {
            Ok(())
        } else {
            Err(VmErrorKind::TypeMismatch {
                expected: expected.clone(),
                actual,
            })
        }
    }

    fn ty(&self) -> Type {
        match self {
            Self::BorrowedFixed { element, .. } | Self::DynamicArray { element, .. } => {
                Type::DynamicArray {
                    element: Box::new(element.clone()),
                }
            }
            Self::Bool(_) => Type::Bool,
            Self::String(_) => Type::String,
            Self::Integer(_, ty) => Type::Integer(*ty),
            Self::F32(_) => Type::F32,
            Self::F64(_) => Type::F64,
            Self::Aggregate { type_id, .. } => Type::Named(*type_id),
            Self::Array { element, values } => Type::Array {
                element: Box::new(element.clone()),
                length: values.len(),
            },
        }
    }
}

type VmResult<T> = Result<T, VmErrorKind>;

fn at_instruction<T>(result: VmResult<T>, instruction_index: usize) -> Result<T, VmError> {
    result.map_err(|kind| VmError::new(kind, instruction_index))
}

#[derive(Clone, Copy)]
enum Frame {
    Entry,
    Function(usize),
}

pub fn run(program: &BytecodeProgram) -> Result<String, VmError> {
    run_sink(program, &mut Capture::default())
}

/// ソース関数の同時呼出し数を明示した上限で検査します。既定値は選びません。
/// 物理stack・memory消費を制限するAPIではありません。
pub fn run_with_call_limit(
    program: &BytecodeProgram,
    limit: NonZeroU32,
) -> std::result::Result<String, VmError> {
    run_connections_with_limit(
        program,
        &mut Capture::default(),
        &mut input::unconfigured(),
        &Arguments::unconfigured(),
        Some(limit),
    )
}

/// 接続先へ逐次出力し、ソースのflush命令を実行します。終了時の自動flushや再収集は行いません。
pub fn run_with_output<W: std::io::Write>(
    program: &BytecodeProgram,
    output: &mut output::Output<W>,
) -> Result<(), VmError> {
    run_sink(program, output).map(|_| ())
}
fn run_sink(program: &BytecodeProgram, output: &mut dyn Sink) -> Result<String, VmError> {
    run_connections(
        program,
        output,
        &mut crate::runtime::input::unconfigured(),
        &Arguments::unconfigured(),
    )
}
pub fn run_with_io<R: std::io::Read, W: std::io::Write>(
    program: &BytecodeProgram,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
) -> Result<(), VmError> {
    run_connections(program, output, input, &Arguments::unconfigured()).map(|_| ())
}
/// 明示したファイル接続で実行します。標準出力は返却文字列に保持します。
pub fn run_with_files<B: files::Backend>(
    program: &BytecodeProgram,
    files: &mut files::Files<B>,
) -> std::result::Result<String, VmError> {
    run_resources(
        program,
        &mut Capture::default(),
        &mut input::unconfigured(),
        &Arguments::unconfigured(),
        files,
        None,
    )
}
/// 入出力・引数・ファイル接続・呼出し深さを同じ実行に指定します。
pub fn run_with_io_files_arguments_and_call_limit<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
>(
    program: &BytecodeProgram,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    files: &mut files::Files<B>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), VmError> {
    run_resources(program, output, input, arguments, files, Some(limit)).map(|_| ())
}

/// 子プロセス接続も含め、既存の入出力と同じ実行へ渡します。
pub fn run_with_io_files_processes_arguments_and_call_limit<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
    P: crate::runtime::process::Backend,
>(
    program: &BytecodeProgram,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    files: &mut files::Files<B>,
    arguments: &Arguments,
    limit: NonZeroU32,
    processes: Option<(&mut crate::runtime::process::Processes<P>, usize)>,
) -> std::result::Result<(), VmError> {
    run_connected(
        program,
        input,
        output,
        crate::runtime::RunResources::new(files, arguments, processes),
        RunOptions {
            call_depth_limit: limit,
            trace_event_limit: None,
        },
    )
    .0
}

pub(crate) fn run_connected<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
    P: process::Backend,
>(
    program: &BytecodeProgram,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    resources: crate::runtime::RunResources<'_, B, P>,
    options: RunOptions,
) -> (Result<(), VmError>, Option<Trace>) {
    let crate::runtime::RunResources {
        clock,
        files,
        arguments,
        processes,
        ffi,
        network,
        #[cfg(feature = "sqlite")]
        database,
    } = resources;
    let processes =
        processes.map(|(access, available)| process_access::Connection { access, available });
    let mut connection = ExecutionInput::new(
        input,
        files,
        processes,
        arguments,
        Some(options.call_depth_limit),
        (),
    );
    #[cfg(feature = "sqlite")]
    {
        connection.database =
            database.map(
                |(db, last_report)| crate::runtime::db::language_values::Connection {
                    db,
                    last_report,
                },
            );
    }
    connection.clock = clock;
    connection.ffi = ffi;
    connection.network = network;
    connection.trace = options.trace_event_limit.map(Trace::new);
    let result = execute_program(program, output, &mut connection);
    (result.map(|_| ()), connection.trace)
}

pub fn run_with_arguments(
    program: &BytecodeProgram,
    arguments: &Arguments,
) -> Result<String, VmError> {
    run_connections(
        program,
        &mut Capture::default(),
        &mut input::unconfigured(),
        arguments,
    )
}
/// 入出力・引数・ソース関数の呼出し深さを同じ実行に接続します。
pub fn run_with_io_arguments_and_call_limit<R: std::io::Read, W: std::io::Write>(
    program: &BytecodeProgram,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), VmError> {
    run_connections_with_limit(program, output, input, arguments, Some(limit)).map(|_| ())
}
pub fn run_with_io_and_arguments<R: std::io::Read, W: std::io::Write>(
    program: &BytecodeProgram,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
) -> Result<(), VmError> {
    run_connections(program, output, input, arguments).map(|_| ())
}
struct ExecutionInput<'a, S = ()> {
    steps: S,
    clock: crate::runtime::clock::Clock,
    tasks: crate::runtime::task::language::Tasks<Value>,
    #[cfg(feature = "sqlite")]
    database: Option<crate::runtime::db::language_values::Connection<'a>>,
    trace: Option<Trace>,
    calls: Option<call::Stack>,
    #[cfg(test)]
    fail_frame_after: Option<usize>,
    stdin: &'a mut dyn Source,
    files: &'a mut dyn files::Access,
    ffi: Option<&'a mut crate::runtime::ffi::Registry>,
    network: Option<&'a mut crate::runtime::net::Network>,
    processes: Option<process_access::Connection<'a, Value>>,
    arguments: &'a Arguments,
}
impl<'a, S> ExecutionInput<'a, S> {
    fn enter(
        &mut self,
        function_id: usize,
        origin: Option<call::Origin>,
    ) -> Result<bool, VmErrorKind> {
        let Some(calls) = &mut self.calls else {
            return Ok(false);
        };
        calls
            .enter(call::Frame {
                function: crate::ir::FunctionId(function_id),
                origin,
            })
            .map_err(|err| match err {
                call::EnterError::Depth(f) => VmErrorKind::CallDepth(f),
                call::EnterError::Allocation => VmErrorKind::AllocationFailed,
            })?;
        Ok(true)
    }

    fn new(
        stdin: &'a mut dyn Source,
        files: &'a mut dyn files::Access,
        processes: Option<process_access::Connection<'a, Value>>,
        arguments: &'a Arguments,
        limit: Option<NonZeroU32>,
        steps: S,
    ) -> Self {
        Self {
            steps,
            trace: None,
            #[cfg(feature = "sqlite")]
            database: None,
            calls: limit.map(call::Stack::new),
            #[cfg(test)]
            fail_frame_after: None,
            stdin,
            files,
            ffi: None,
            clock: Default::default(),
            tasks: Default::default(),
            network: None,
            processes,
            arguments,
        }
    }
}
/// Execute bytecode with an explicitly opened database and capture the program's output.
#[cfg(feature = "sqlite")]
pub fn run_with_database(
    program: &BytecodeProgram,
    database: &mut crate::runtime::db::sqlite::Database,
    limit: NonZeroU32,
) -> (
    Result<String, crate::ExecutionError>,
    Option<crate::runtime::db::Report>,
) {
    let mut stdin = input::unconfigured();
    let mut files = files::unconfigured();
    let args = Arguments::unconfigured();
    let mut report = None;
    let mut connection = ExecutionInput::new(&mut stdin, &mut files, None, &args, Some(limit), ());
    connection.database = Some(crate::runtime::db::language_values::Connection {
        db: database,
        last_report: &mut report,
    });
    let result = execute_program(program, &mut Capture::default(), &mut connection)
        .map_err(|e| crate::ExecutionError::from_vm_error(program, e));
    (result, report)
}
fn run_connections(
    program: &BytecodeProgram,
    output: &mut dyn Sink,
    input: &mut dyn Source,
    arguments: &Arguments,
) -> Result<String, VmError> {
    run_connections_with_limit(program, output, input, arguments, None)
}
fn run_connections_with_limit(
    program: &BytecodeProgram,
    output: &mut dyn Sink,
    input: &mut dyn Source,
    arguments: &Arguments,
    limit: Option<NonZeroU32>,
) -> Result<String, VmError> {
    run_resources(
        program,
        output,
        input,
        arguments,
        &mut files::unconfigured(),
        limit,
    )
}
fn run_resources(
    program: &BytecodeProgram,
    output: &mut dyn Sink,
    input: &mut dyn Source,
    arguments: &Arguments,
    files: &mut dyn files::Access,
    limit: Option<NonZeroU32>,
) -> Result<String, VmError> {
    run_process_resources(program, output, input, arguments, files, None, limit)
}
fn run_process_resources<'o>(
    program: &BytecodeProgram,
    output: &'o mut dyn Sink,
    input: &'o mut dyn Source,
    arguments: &'o Arguments,
    files: &'o mut dyn files::Access,
    processes: Option<process_access::Connection<'o, Value>>,
    limit: Option<NonZeroU32>,
) -> Result<String, VmError> {
    let mut connection = ExecutionInput::new(input, files, processes, arguments, limit, ());
    execute_program(program, output, &mut connection)
}
fn execute_program(
    program: &BytecodeProgram,
    output: &mut dyn Sink,
    connection: &mut ExecutionInput<'_>,
) -> Result<String, VmError> {
    let mut heap = StringHeap::new(program.string_heap_limit);
    let mut arrays = ArrayHeap::new(program.array_heap_limit);
    let result = execute_frame(
        program,
        Frame::Entry,
        Vec::new(),
        output,
        &mut heap,
        &mut arrays,
        connection,
    );
    connection.tasks.shutdown(
        &mut arrays,
        connection.network.as_deref_mut(),
        connection.trace.as_mut(),
    );
    let captured = output.take_captured();
    if let Err(mut error) = result {
        error.redact_operands = connection
            .network
            .as_deref()
            .is_some_and(|net| net.can_receive());
        error.output = captured.into_boxed_str();
        return Err(error);
    }
    #[cfg(test)]
    arrays.assert_empty();
    Ok(captured)
}

/// 定数式専用の引数なしフレーム。呼出し側が副作用を排除したIRだけを渡します。
pub(crate) fn evaluate_constant(program: &BytecodeProgram) -> Result<Value, VmError> {
    execute_function(program, 0, Vec::new(), None)
        .map(|(value, _output)| value.expect("constant evaluator returns a value"))
}

/// 定数の評価が停止した命令と、初期化式からその関数までの呼出し箇所です。
#[derive(Debug)]
pub(crate) struct ConstantEvalError {
    pub(crate) steps: usize,
    /// 失敗した命令を持つ関数の番号です。
    pub(crate) function_id: usize,
    /// コンパイラが作った補助関数内で停止した場合は、元の関数を指します。
    pub(crate) source_function_id: usize,
    pub(crate) instruction_index: usize,
    pub(crate) call_sites: Vec<InstructionOrigin>,
    pub(crate) array_update_limit: bool,
    pub(crate) record_field_limit: bool,
    pub(crate) string_concat_limit: bool,
    pub(crate) string_result_limit: bool,
    /// 定数計算の上限で停止したときは None です。
    pub(crate) cause: Option<VmError>,
}

// 通常の実行では () を使い、命令を数える処理をコンパイル時に取り除きます。
trait StepCounter {
    #[inline(always)]
    fn step(
        &mut self,
        _program: &BytecodeProgram,
        _instruction: &InstructionKind,
        _current: &Activation<'_>,
        _parents: &[Activation<'_>],
    ) -> bool {
        true
    }
    fn stopped(&mut self, _program: &BytecodeProgram, _active: &[Activation<'_>], _pc: usize) {}
}

impl StepCounter for () {}

// Each indexed write may have to copy every row on its path. Count the
// slots even when Rc happens to own the row exclusively.
pub(crate) const CONSTANT_ARRAY_UPDATE_LIMIT: usize = 100_000;
/// 一つの初期式から呼ぶ定数関数が作成・コピーするフィールド数の合計です。
pub(crate) const CONSTANT_RECORD_FIELD_LIMIT: usize = 100_000;

/// 一つの初期式から呼び出した定数関数が concat で作る UTF-8 バイト数の合計です。
pub(crate) const CONSTANT_STRING_CONCAT_LIMIT: u64 = crate::ir::DEFAULT_STRING_HEAP_LIMIT;
/// 一つの初期式の結果を保存するときにコピーする UTF-8 バイト数の合計です。
pub(crate) const CONSTANT_STRING_RESULT_LIMIT: u64 = crate::ir::DEFAULT_STRING_HEAP_LIMIT;

#[derive(Default)]
struct ConstantSteps {
    updated_slots: usize,
    record_fields: usize,
    remaining_concat_bytes: Option<u64>,
    remaining_result_bytes: Option<u64>,
    limit: usize,
    taken: usize,
    stopped: Option<(usize, usize)>,
    source_function_id: usize,
    call_sites: Vec<InstructionOrigin>,
}

impl StepCounter for &mut ConstantSteps {
    fn step(
        &mut self,
        program: &BytecodeProgram,
        instruction: &InstructionKind,
        current: &Activation<'_>,
        parents: &[Activation<'_>],
    ) -> bool {
        if self.taken == self.limit {
            return false;
        }
        match (instruction, current.buffers.stack.as_slice()) {
            (InstructionKind::ArrayAssign { path, .. }, _) => {
                for access in path {
                    self.updated_slots = self
                        .updated_slots
                        .saturating_add(access.length.unwrap_or(0));
                    if self.updated_slots > CONSTANT_ARRAY_UPDATE_LIMIT {
                        return false;
                    }
                }
            }
            // 定数関数から呼ぶ補助関数も caller を引き継ぎます。初期式に直接
            // 書いた concat には従来どおりヒープと命令数の上限が適用されます。
            (InstructionKind::StringConcat, [.., Value::String(left), Value::String(right)])
                if current.caller.is_some() =>
            {
                self.remaining_concat_bytes = self
                    .remaining_concat_bytes
                    .and_then(|n| n.checked_sub(left.len() as u64))
                    .and_then(|n| n.checked_sub(right.len() as u64));
                if self.remaining_concat_bytes.is_none() {
                    return false;
                }
            }
            // 最後の Return の後で freeze が結果をコピーします。
            (InstructionKind::Return { has_value: true }, [value]) if parents.is_empty() => {
                self.remaining_result_bytes = self
                    .remaining_result_bytes
                    .and_then(|n| string_heap::remaining_frozen_bytes(n, value));
                if self.remaining_result_bytes.is_none() {
                    return false;
                }
            }
            _ => {}
        }
        if current.caller.is_some() {
            self.record_fields = self.record_fields.saturating_add(constant_fields::count(
                program,
                instruction,
                current,
            ));
            if self.record_fields > CONSTANT_RECORD_FIELD_LIMIT {
                return false;
            }
        }
        self.taken += 1;
        true
    }

    fn stopped(&mut self, program: &BytecodeProgram, active: &[Activation<'_>], pc: usize) {
        if let Some(current) = active.last()
            && let Frame::Function(id) = current.frame
        {
            self.stopped = Some((id, pc));
        }
        // 診断には、初期化式から順にソースに書かれた関数呼び出しを載せます。
        for activation in active {
            if let Frame::Function(id) = activation.frame
                && program.functions[id].lowering.is_none()
            {
                self.source_function_id = id;
                self.call_sites.extend(activation.caller);
            }
        }
    }
}

/// 初期化式とそこから呼び出した全関数で、実行に入った命令数を合計します。
pub(crate) fn evaluate_constant_with_limit(
    program: &BytecodeProgram,
    limit: usize,
) -> Result<(Value, usize), Box<ConstantEvalError>> {
    evaluate_constant_at(program, 0, limit)
}

/// 指定した引数なし関数から、一つの定数の初期化式を評価します。
pub(crate) fn evaluate_constant_at(
    program: &BytecodeProgram,
    function: usize,
    limit: usize,
) -> Result<(Value, usize), Box<ConstantEvalError>> {
    evaluate_constant_with_limits(
        program,
        function,
        limit,
        CONSTANT_STRING_CONCAT_LIMIT,
        CONSTANT_STRING_RESULT_LIMIT,
    )
}

fn evaluate_constant_with_limits(
    program: &BytecodeProgram,
    function: usize,
    limit: usize,
    concat_limit: u64,
    result_limit: u64,
) -> Result<(Value, usize), Box<ConstantEvalError>> {
    let mut steps = ConstantSteps {
        limit,
        remaining_concat_bytes: Some(concat_limit),
        remaining_result_bytes: Some(result_limit),
        source_function_id: function,
        ..Default::default()
    };
    let (function_id, instruction_index, cause) =
        match execute_function_counted(program, function, Vec::new(), None, &mut steps) {
            Ok((Some(value), _)) => return Ok((value, steps.taken)),
            Ok((None, _)) => {
                let (id, pc) = steps.stopped.expect("constant evaluator returns a value");
                (id, pc, None)
            }
            Err(error) => (
                error.function_id().unwrap_or(function),
                error.instruction_index(),
                Some(error),
            ),
        };
    Err(Box::new(ConstantEvalError {
        steps: steps.taken,
        array_update_limit: steps.updated_slots > CONSTANT_ARRAY_UPDATE_LIMIT,
        record_field_limit: steps.record_fields > CONSTANT_RECORD_FIELD_LIMIT,
        string_concat_limit: steps.remaining_concat_bytes.is_none(),
        string_result_limit: steps.remaining_result_bytes.is_none(),
        function_id,
        source_function_id: steps.source_function_id,
        instruction_index,
        call_sites: steps.call_sites,
        cause,
    }))
}

/// コンパイル済みbytecode内の関数を、指定した引数で直接実行します。
///
/// 正常終了時は戻り値と実行中の出力を返し、失敗時はそれまでの出力を
/// `VmError` に保持します。
pub(crate) fn execute_function(
    program: &BytecodeProgram,
    function_id: usize,
    arguments: Vec<Value>,
    limit: Option<NonZeroU32>,
) -> Result<(Option<Value>, String), VmError> {
    execute_function_counted(program, function_id, arguments, limit, ())
}

fn execute_function_counted(
    program: &BytecodeProgram,
    function_id: usize,
    arguments: Vec<Value>,
    limit: Option<NonZeroU32>,
    steps: impl StepCounter,
) -> Result<(Option<Value>, String), VmError> {
    let mut output = Capture::default();

    match execute_frame(
        program,
        Frame::Function(function_id),
        arguments,
        &mut output,
        &mut StringHeap::new(program.string_heap_limit),
        &mut ArrayHeap::new(program.array_heap_limit),
        &mut ExecutionInput::new(
            &mut input::unconfigured(),
            &mut files::unconfigured(),
            None,
            &Arguments::unconfigured(),
            limit,
            steps,
        ),
    ) {
        Ok(value) => Ok((value.map(string_heap::freeze), output.0)),
        Err(mut error) => {
            error.output = output.0.into_boxed_str();
            Err(error)
        }
    }
}

// 元bytecodeの位置と、呼出しごとのoperand stack/slotを保持します。
struct Activation<'a> {
    frame: Frame,
    instructions: &'a [crate::bytecode::Instruction],
    slot_info: &'a [crate::bytecode::Slot],
    return_type: &'a ReturnType,
    buffers: FrameBuffers,
    pc: usize,
    counted: bool,
    caller: Option<crate::bytecode::InstructionOrigin>,
}

// 呼び出しから戻るときに値と初期化位置をすべて捨て、次の呼び出しで空の領域を使います。
#[derive(Default)]
struct FrameBuffers {
    stack: Vec<Value>,
    slots: Vec<Option<Value>>,
    initializers: Vec<Option<usize>>,
}
impl FrameBuffers {
    fn initialize(&mut self, len: usize) -> Result<(), VmError> {
        fn resize<T>(values: &mut Vec<Option<T>>, len: usize) -> Result<(), VmError> {
            debug_assert!(values.is_empty());
            values
                .try_reserve(len)
                .map_err(|_| VmError::new(VmErrorKind::AllocationFailed, 0))?;
            values.resize_with(len, || None);
            Ok(())
        }
        debug_assert!(self.stack.is_empty());
        resize(&mut self.slots, len)?;
        resize(&mut self.initializers, len)
    }
}
// スライスの読取りでは、添字の検査と値の受け渡しに補助関数を呼びます。
// 入れ子の呼び出しに対応する 3 組だけを、この実行中に再利用します。
#[derive(Default)]
struct SpareFrames {
    entries: [FrameBuffers; 3],
    len: usize,
}
impl SpareFrames {
    fn take(&mut self) -> FrameBuffers {
        if self.len == 0 {
            return FrameBuffers::default();
        }
        self.len -= 1;
        std::mem::take(&mut self.entries[self.len])
    }

    fn recycle(&mut self, mut buffers: FrameBuffers) {
        // 大きな関数が使った領域は関数から戻った時点で解放します。
        const MAX_CAPACITY: usize = 64;
        if self.len == self.entries.len()
            || buffers.slots.capacity() > MAX_CAPACITY
            || buffers.initializers.capacity() > MAX_CAPACITY
            || buffers.stack.capacity() > MAX_CAPACITY
        {
            return;
        }
        buffers.stack.clear();
        buffers.slots.clear();
        buffers.initializers.clear();
        self.entries[self.len] = buffers;
        self.len += 1;
    }
}
impl Frame {
    fn at(self, error: VmError) -> VmError {
        match self {
            Self::Entry => error,
            Self::Function(id) => error.in_function(id),
        }
    }
}
impl<'a> Activation<'a> {
    fn new(
        program: &'a BytecodeProgram,
        frame: Frame,
        arguments: impl ExactSizeIterator<Item = Value>,
        mut buffers: FrameBuffers,
    ) -> Result<Self, VmError> {
        let (instructions, slot_info, parameter_count, return_type) = match frame {
            Frame::Entry => (
                program.instructions.as_slice(),
                program.slots.as_slice(),
                0,
                &ReturnType::Void,
            ),
            Frame::Function(function_id) => {
                let function = program
                    .functions
                    .get(function_id)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidFunction { function_id }, 0))?;
                (
                    function.instructions.as_slice(),
                    function.slots.as_slice(),
                    function.parameter_count,
                    &function.return_type,
                )
            }
        };

        if arguments.len() != parameter_count {
            return Err(VmError::new(
                VmErrorKind::InvalidArgumentCount {
                    expected: parameter_count,
                    actual: arguments.len(),
                },
                0,
            ));
        }

        buffers.initialize(slot_info.len())?;
        for (index, argument) in arguments.enumerate() {
            let definition = slot_info
                .get(index)
                .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: index }, 0))?;
            at_instruction(argument.check_type(&definition.ty), 0)?;
            buffers.slots[index] = Some(argument);
            buffers.initializers[index] = Some(usize::MAX);
        }

        Ok(Self {
            frame,
            instructions,
            slot_info,
            return_type,
            buffers,
            pc: 0,
            counted: false,
            caller: None,
        })
    }
}
enum FrameEvent {
    StepLimit(usize),
    Call {
        function_id: usize,
        first_argument: usize,
        pc: usize,
    },
    Return(Option<Value>, InstructionOrigin),
}
fn execute_frame(
    program: &BytecodeProgram,
    frame: Frame,
    arguments: Vec<Value>,
    output: &mut dyn Sink,
    heap: &mut StringHeap,
    arrays: &mut ArrayHeap<Value>,
    input: &mut ExecutionInput<'_, impl StepCounter>,
) -> Result<Option<Value>, VmError> {
    let mut active = Vec::new();
    active
        .try_reserve(1)
        .map_err(|_| frame.at(VmError::new(VmErrorKind::AllocationFailed, 0)))?;
    let mut spares = SpareFrames::default();
    let mut first = Activation::new(
        program,
        frame,
        arguments.into_iter(),
        FrameBuffers::default(),
    )
    .map_err(|e| frame.at(e))?;
    // A host invocation starts inside its first source function. The normal
    // program entry instead reaches main through a bytecode Call instruction.
    if let Frame::Function(id) = frame
        && program.functions[id].lowering.is_none()
    {
        first.counted = input
            .enter(id, None)
            .map_err(|kind| frame.at(VmError::new(kind, 0)))?;
    }
    active.push(first);
    let result = (|| {
        loop {
            let (current, parents) = active.split_last_mut().unwrap();
            let caller = current.frame;
            let event = execute_until_event(program, current, parents, output, heap, arrays, input)
                .map_err(|e| caller.at(e))?;
            match event {
                FrameEvent::StepLimit(pc) => {
                    input.steps.stopped(program, &active, pc);
                    return Ok(None);
                }
                FrameEvent::Call {
                    function_id,
                    first_argument,
                    pc,
                } => {
                    let function = &program.functions[function_id];
                    let call_site = current.instructions[pc].origin;
                    let source_caller = if function.lowering.is_none() {
                        Some(call_site)
                    } else {
                        current.caller
                    };
                    let origin = match call_site {
                        crate::bytecode::InstructionOrigin::Source { node_id, span } => {
                            Some(call::Origin { node_id, span })
                        }
                        crate::bytecode::InstructionOrigin::Synthetic => None,
                    };
                    let fault = |kind| caller.at(VmError::new(kind, pc));
                    let counted = function.lowering.is_none()
                        && input.enter(function_id, origin).map_err(fault)?;
                    if let Some(name) = &function.external {
                        let result = origin
                            .ok_or(crate::runtime::ffi::Error::InvalidRegistration)
                            .and_then(|site| {
                                if let Some(trace) = &mut input.trace {
                                    trace.record(Event::Call {
                                        function: crate::ir::FunctionId(function_id),
                                        site: function_site(call_site, function),
                                    });
                                }
                                crate::runtime::ffi::call_vm(
                                    input.ffi.as_deref_mut(),
                                    input.trace.as_mut(),
                                    name,
                                    &function.return_type,
                                    &current.buffers.stack[first_argument..],
                                    site,
                                )
                            });
                        current.buffers.stack.truncate(first_argument);
                        if counted {
                            input.calls.as_mut().unwrap().leave();
                        }
                        if let Some(value) = result.map_err(|e| fault(VmErrorKind::Foreign(e)))? {
                            current
                                .buffers
                                .stack
                                .try_reserve(1)
                                .map_err(|_| fault(VmErrorKind::AllocationFailed))?;
                            current.buffers.stack.push(value);
                        }
                        if let Some(trace) = &mut input.trace {
                            trace.record(Event::Return {
                                function: crate::ir::FunctionId(function_id),
                                site: function_site(call_site, function),
                            });
                        }
                        continue;
                    }
                    let callee = (|| {
                        active
                            .try_reserve(1)
                            .map_err(|_| fault(VmErrorKind::AllocationFailed))?;
                        #[cfg(test)]
                        if let Some(left) = &mut input.fail_frame_after {
                            if *left == 0 {
                                return Err(fault(VmErrorKind::AllocationFailed));
                            }
                            *left -= 1;
                        }
                        // 引数は呼び出し元のスタック末尾に宣言順で並んでいます。
                        let parent = active.last_mut().unwrap();
                        let arguments = parent.buffers.stack.drain(first_argument..);
                        Activation::new(
                            program,
                            Frame::Function(function_id),
                            arguments,
                            spares.take(),
                        )
                        .map_err(|e| {
                            if matches!(e.kind, VmErrorKind::AllocationFailed) {
                                fault(VmErrorKind::AllocationFailed)
                            } else {
                                e.in_function(function_id)
                            }
                        })
                    })();
                    match callee {
                        Ok(mut callee) => {
                            callee.counted = counted;
                            callee.caller = source_caller;
                            active.push(callee);
                            if let Some(trace) = &mut input.trace
                                && function.lowering.is_none()
                            {
                                trace.record(Event::Call {
                                    function: crate::ir::FunctionId(function_id),
                                    site: function_site(call_site, function),
                                });
                            }
                        }
                        Err(e) => {
                            if counted {
                                input.calls.as_mut().unwrap().leave();
                            }
                            return Err(e);
                        }
                    }
                }
                FrameEvent::Return(value, origin) => {
                    let finished = active.pop().unwrap();
                    if finished.counted {
                        input.calls.as_mut().unwrap().leave();
                    }
                    if let Some(parent) = active.last_mut() {
                        spares.recycle(finished.buffers);
                        if let Some(value) = value {
                            parent.buffers.stack.try_reserve(1).map_err(|_| {
                                parent
                                    .frame
                                    .at(VmError::new(VmErrorKind::AllocationFailed, parent.pc - 1))
                            })?;
                            parent.buffers.stack.push(value);
                        }
                        if let Some(trace) = &mut input.trace
                            && let Frame::Function(id) = finished.frame
                            && program.functions[id].lowering.is_none()
                        {
                            trace.record(Event::Return {
                                function: crate::ir::FunctionId(id),
                                site: function_site(origin, &program.functions[id]),
                            });
                        }
                    } else {
                        return Ok(value);
                    }
                }
            }
        }
    })();
    if let Err(error) = &result {
        input
            .steps
            .stopped(program, &active, error.instruction_index());
    }
    while let Some(frame) = active.pop() {
        if frame.counted {
            input.calls.as_mut().unwrap().leave();
        }
    }
    result
}
fn function_site(origin: InstructionOrigin, function: &crate::bytecode::BytecodeFunction) -> Site {
    match origin {
        InstructionOrigin::Source { node_id, span } => Site {
            node: Some(node_id),
            span,
        },
        InstructionOrigin::Synthetic => Site {
            node: None,
            span: function.declaration,
        },
    }
}
fn io_error(
    e: crate::runtime::process::language_values::Error,
    invalid: VmErrorKind,
) -> VmErrorKind {
    match process_access::resource_error(e) {
        Some(crate::runtime::FailureCode::AllocationFailed) => VmErrorKind::AllocationFailed,
        Some(crate::runtime::FailureCode::AllocationSizeOverflow) => {
            VmErrorKind::AllocationSizeOverflow
        }
        Some(crate::runtime::FailureCode::AllocationLimitExceeded) => {
            VmErrorKind::AllocationLimitExceeded
        }
        _ => invalid,
    }
}
fn report_site(
    instruction: crate::bytecode::InstructionOrigin,
    caller: Option<crate::bytecode::InstructionOrigin>,
) -> Option<output::Origin> {
    use crate::bytecode::InstructionOrigin::Source;
    let Source { node_id, span } = instruction else {
        return None;
    };
    Some(match caller {
        Some(Source { node_id, span }) => output::Origin { node_id, span },
        _ => output::Origin { node_id, span },
    })
}

fn execute_until_event(
    program: &BytecodeProgram,
    activation: &mut Activation<'_>,
    parents: &[Activation<'_>],
    output: &mut dyn Sink,
    heap: &mut StringHeap,
    arrays: &mut ArrayHeap<Value>,
    input: &mut ExecutionInput<'_, impl StepCounter>,
) -> Result<FrameEvent, VmError> {
    let frame = activation.frame;
    let instructions = activation.instructions;
    let slot_info = activation.slot_info;
    let return_type = activation.return_type;
    let mut pc = activation.pc;
    // Reuse the index buffer until the next call or return. Only i64 indices are retained.
    let mut indices = Vec::new();
    loop {
        let instruction = instructions
            .get(pc)
            .ok_or_else(|| VmError::new(VmErrorKind::InstructionOutOfBounds, pc))?;
        if !input
            .steps
            .step(program, &instruction.kind, activation, parents)
        {
            return Ok(FrameEvent::StepLimit(pc));
        }

        let FrameBuffers {
            stack,
            slots,
            initializers,
        } = &mut activation.buffers;
        stack
            .try_reserve(1)
            .map_err(|_| VmError::new(VmErrorKind::AllocationFailed, pc))?;
        match &instruction.kind {
            InstructionKind::ArrayReserve { element_width } => {
                let n = u64::try_from(at_instruction(pop_i64(stack), pc)?)
                    .map_err(|_| VmError::new(VmErrorKind::ArrayLengthOutOfRange, pc))?;
                let (element, storage) = at_instruction(pop_dynamic_array(stack), pc)?;
                let storage = at_instruction(
                    arrays
                        .reserve(Some(&storage), n, *element_width)
                        .map_err(array_error),
                    pc,
                )?;
                stack.push(Value::DynamicArray { element, storage });
            }
            InstructionKind::ArrayAllocate {
                element,
                element_width,
            } => {
                let n = at_instruction(pop_i64(stack), pc)?;
                let n = u64::try_from(n)
                    .map_err(|_| VmError::new(VmErrorKind::ArrayLengthOutOfRange, pc))?;
                let storage =
                    at_instruction(arrays.allocate(n, *element_width).map_err(array_error), pc)?;
                stack.push(Value::DynamicArray {
                    element: element.clone(),
                    storage,
                });
            }
            InstructionKind::ArrayOpenSlot => {
                let (_, storage) = at_instruction(pop_dynamic_array(stack), pc)?;
                at_instruction(arrays.open_slot(&storage).map_err(array_error), pc)?;
            }
            InstructionKind::ArrayInitialize => {
                let value = at_instruction(pop_value(stack), pc)?;
                let (element, storage) = at_instruction(pop_dynamic_array(stack), pc)?;
                at_instruction(value.check_type(&element), pc)?;
                at_instruction(arrays.initialize(&storage, value).map_err(array_error), pc)?;
            }
            InstructionKind::ArrayRetain
            | InstructionKind::ArrayFree
            | InstructionKind::ArrayReleaseOwner => {
                let (_, storage) = at_instruction(pop_dynamic_array(stack), pc)?;
                match instruction.kind {
                    InstructionKind::ArrayRetain => {
                        at_instruction(arrays.retain(&storage).map_err(array_error), pc)?
                    }
                    InstructionKind::ArrayFree => {
                        at_instruction(arrays.free(&storage).map_err(array_error), pc)?
                    }
                    _ => {
                        let last = at_instruction(
                            arrays.release_owner(&storage).map_err(array_error),
                            pc,
                        )?;
                        stack.push(Value::Bool(last));
                    }
                }
            }
            InstructionKind::ArrayIndexCheck => {
                let index = at_instruction(pop_i64(stack), pc)?;
                let length = at_instruction(pop_i64(stack), pc)?;
                if index < 0 || index >= length {
                    return Err(VmError::new(
                        VmErrorKind::ArrayIndexOutOfBounds {
                            index,
                            length: usize::try_from(length).unwrap_or_default(),
                        },
                        pc,
                    ));
                }
            }
            InstructionKind::ArrayRangeCheck => {
                let end = at_instruction(pop_i64(stack), pc)?;
                let start = at_instruction(pop_i64(stack), pc)?;
                let length = at_instruction(pop_i64(stack), pc)?;
                if start < 0 || start > end || end > length {
                    return Err(VmError::new(VmErrorKind::ArrayRangeOutOfBounds, pc));
                }
            }
            InstructionKind::ArrayCapacity { element }
            | InstructionKind::DynamicArrayLength { element }
            | InstructionKind::DynamicIndex { element } => {
                let index = if matches!(instruction.kind, InstructionKind::DynamicIndex { .. }) {
                    Some(at_instruction(pop_i64(stack), pc)?)
                } else {
                    None
                };
                let array = at_instruction(pop_value(stack), pc)?;
                let capacity = matches!(instruction.kind, InstructionKind::ArrayCapacity { .. });
                stack.push(at_instruction(
                    read_array(array, element, index, capacity),
                    pc,
                )?);
            }
            InstructionKind::ArrayLength { element, length } => {
                let value = at_instruction(pop_value(stack), pc)?;
                at_instruction(value.fixed_array(element, *length), pc)?;
                stack.push(Value::Integer(*length as i128, IntegerType::I64));
            }
            InstructionKind::MonotonicNs => {
                let origin = activation.caller.unwrap_or(instruction.origin);
                let crate::bytecode::InstructionOrigin::Source { node_id, span } = origin else {
                    return Err(VmError::new(VmErrorKind::ClockOriginMissing, pc));
                };
                let site = crate::runtime::trace::Site {
                    node: Some(node_id),
                    span,
                };
                let ns = input.clock.read(site, input.trace.as_mut()).map_err(|e| {
                    let mut error = VmError::new(VmErrorKind::Clock(e), pc);
                    error.source_override = Some(Box::new(origin));
                    error
                })?;
                stack.push(Value::Integer(i128::from(ns), IntegerType::U64));
            }
            InstructionKind::ArgumentCount | InstructionKind::ArgumentGet => {
                let crate::bytecode::InstructionOrigin::Source { node_id, span } =
                    instruction.origin
                else {
                    return Err(VmError::new(VmErrorKind::ArgumentOriginMissing, pc));
                };
                let origin = output::Origin { node_id, span };
                let value = if matches!(instruction.kind, InstructionKind::ArgumentCount) {
                    input
                        .arguments
                        .count_at(origin)
                        .map(|n| Value::Integer(n as i128, IntegerType::I64))
                } else {
                    let index = at_instruction(pop_integer(stack, IntegerType::I64), pc)? as i64;
                    input
                        .arguments
                        .get_value(heap, index, origin)
                        .map(Value::String)
                };
                stack.push(at_instruction(
                    value.map_err(|f| VmErrorKind::Arguments(Box::new(f))),
                    pc,
                )?);
            }
            InstructionKind::DatabaseRun {
                request_type,
                outcome_type,
            } => {
                let site = activation.caller.unwrap_or(instruction.origin);
                let fault = |kind| {
                    let mut error = VmError::new(kind, pc);
                    error.source_override = Some(Box::new(site));
                    error
                };
                #[cfg(not(feature = "sqlite"))]
                {
                    let _ = (request_type, outcome_type);
                    return Err(fault(VmErrorKind::DatabaseUnconfigured));
                }
                #[cfg(feature = "sqlite")]
                {
                    use crate::runtime::{FailureCode, db::language_values, value::Error};
                    let connection = input
                        .database
                        .as_mut()
                        .ok_or_else(|| fault(VmErrorKind::DatabaseUnconfigured))?;
                    let crate::bytecode::InstructionOrigin::Source { node_id, span } = site else {
                        return Err(fault(VmErrorKind::InvalidDatabaseOperation));
                    };
                    let request = stack
                        .pop()
                        .ok_or_else(|| fault(VmErrorKind::StackUnderflow))?;
                    if request.ty() != Type::Named(*request_type)
                        || *outcome_type >= program.type_definitions.len()
                    {
                        return Err(fault(VmErrorKind::InvalidDatabaseOperation));
                    }
                    let defs = crate::bytecode::runtime_types(&program.type_definitions);
                    let value = language_values::execute(
                        connection,
                        &defs,
                        (heap, arrays),
                        input.trace.as_mut(),
                        output::Origin { node_id, span },
                        request,
                        &crate::ir::Type::Named(crate::ir::TypeId(*outcome_type)),
                    )
                    .map_err(|e| {
                        fault(match e {
                            Error::Runtime(FailureCode::AllocationFailed) => {
                                VmErrorKind::AllocationFailed
                            }
                            Error::Runtime(FailureCode::AllocationLimitExceeded) => {
                                VmErrorKind::AllocationLimitExceeded
                            }
                            Error::Runtime(FailureCode::AllocationSizeOverflow) => {
                                VmErrorKind::AllocationSizeOverflow
                            }
                            _ => VmErrorKind::InvalidDatabaseOperation,
                        })
                    })?;
                    stack.push(value);
                }
            }
            InstructionKind::FfiCall {
                operation,
                outcome_type,
            } => {
                use crate::runtime::ffi::dynamic;
                let n = operation.operands();
                let base = at_instruction(
                    stack
                        .len()
                        .checked_sub(n)
                        .ok_or(VmErrorKind::StackUnderflow),
                    pc,
                )?;
                let site = report_site(instruction.origin, activation.caller)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidFfiOperation, pc))?;
                let definitions = crate::bytecode::runtime_types(&program.type_definitions);
                let value = dynamic::execute(
                    *operation,
                    arrays,
                    input.ffi.as_deref_mut(),
                    input.trace.as_mut(),
                    &definitions,
                    crate::ir::TypeId(*outcome_type),
                    &stack[base..],
                    site,
                )
                .map_err(|err| match err {
                    dynamic::Error::Invalid => VmErrorKind::InvalidFfiOperation,
                    dynamic::Error::Array(e) => array_error(e),
                });
                stack.truncate(base);
                stack.push(at_instruction(value, pc)?);
            }
            InstructionKind::Task {
                operation,
                outcome_type,
            } => {
                let n = operation.arity();
                let base = at_instruction(
                    stack
                        .len()
                        .checked_sub(n)
                        .ok_or(VmErrorKind::StackUnderflow),
                    pc,
                )?;
                let caller = if operation.inside_poll() {
                    // An operation can run in a generated helper inside status or take.
                    // Count only source functions, including the active frame.
                    let source = |frame| matches!(frame, Frame::Function(id) if program.functions[id].lowering.is_none());
                    parents
                        .iter()
                        .rev()
                        .filter(|p| source(p.frame))
                        .nth(usize::from(!source(frame)))
                        .and_then(|p| p.caller)
                } else {
                    activation.caller
                };
                let site = report_site(instruction.origin, caller)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidTaskOperation, pc))?;
                let definitions = crate::bytecode::runtime_types(&program.type_definitions);
                let value = input
                    .tasks
                    .execute(
                        input.processes.as_ref(),
                        input.network.as_deref_mut(),
                        input.trace.as_mut(),
                        &definitions,
                        crate::ir::TypeId(*outcome_type),
                        *operation,
                        &stack[base..],
                        arrays,
                        site,
                    )
                    .map_err(|err| io_error(err, VmErrorKind::InvalidTaskOperation));
                stack.truncate(base);
                stack.push(at_instruction(value, pc)?);
            }
            InstructionKind::Tcp {
                operation,
                outcome_type,
            } => {
                use crate::runtime::net::{Operation, language};
                let n = match operation {
                    Operation::Connect
                    | Operation::ConnectTls
                    | Operation::Disconnect
                    | Operation::Claim
                    | Operation::Listen
                    | Operation::Accept
                    | Operation::CloseListener => 1,
                    _ => 2,
                };
                let base = at_instruction(
                    stack
                        .len()
                        .checked_sub(n)
                        .ok_or(VmErrorKind::StackUnderflow),
                    pc,
                )?;
                let site = report_site(instruction.origin, activation.caller)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidTcpOperation, pc))?;
                let definitions = crate::bytecode::runtime_types(&program.type_definitions);
                let value = language::execute(
                    input.network.as_deref_mut(),
                    input.trace.as_mut(),
                    &definitions,
                    crate::ir::TypeId(*outcome_type),
                    *operation,
                    &stack[base..],
                    arrays,
                    site,
                )
                .map_err(|err| match err {
                    language::Error::Invalid => VmErrorKind::InvalidTcpOperation,
                    language::Error::Array(e) => array_error(e),
                });
                stack.truncate(base);
                stack.push(at_instruction(value, pc)?);
            }
            InstructionKind::ProcessRun {
                request_type,
                outcome_type,
            } => {
                let request = at_instruction(stack.pop().ok_or(VmErrorKind::StackUnderflow), pc)?;
                let crate::bytecode::InstructionOrigin::Source { node_id, span } =
                    instruction.origin
                else {
                    return Err(VmError::new(VmErrorKind::InvalidProcessOperation, pc));
                };
                let definitions = crate::bytecode::runtime_types(&program.type_definitions);
                let value = process_access::execute(
                    &mut input.processes,
                    process_access::Call {
                        definitions: &definitions,
                        request_type: crate::ir::TypeId(*request_type),
                        outcome_type: crate::ir::TypeId(*outcome_type),
                        request: &request,
                        heap: arrays,
                        available: 0,
                        origin: process::Origin { node_id, span },
                    },
                )
                .map_err(|e| io_error(e, VmErrorKind::InvalidProcessOperation));
                stack.push(at_instruction(value, pc)?);
            }
            InstructionKind::FileReadBytes | InstructionKind::FileWriteBytesNew => {
                let limit = at_instruction(pop_integer(stack, IntegerType::I64), pc)? as i64;
                let payload = if matches!(instruction.kind, InstructionKind::FileWriteBytesNew) {
                    Some(at_instruction(pop_value(stack), pc)?)
                } else {
                    None
                };
                let name = at_instruction(string_heap::pop(stack), pc)?;
                let crate::bytecode::InstructionOrigin::Source { node_id, span } =
                    instruction.origin
                else {
                    return Err(VmError::new(VmErrorKind::FileOriginMissing, pc));
                };
                let origin = files::Origin { node_id, span };
                if let Some(value) = payload {
                    let bytes = files::byte_storage(&value).ok_or_else(|| {
                        VmError::new(
                            VmErrorKind::TypeMismatch {
                                expected: Type::DynamicArray {
                                    element: Box::new(Type::Integer(IntegerType::U8)),
                                },
                                actual: value.ty(),
                            },
                            pc,
                        )
                    })?;
                    at_instruction(
                        files::write_array(input.files, &name.borrow_text(), bytes, limit, origin)
                            .map_err(|e| VmErrorKind::Files(Box::new(e))),
                        pc,
                    )?;
                } else {
                    let value = at_instruction(
                        files::read_array(input.files, arrays, &name.borrow_text(), limit, origin)
                            .map_err(|e| VmErrorKind::Files(Box::new(e))),
                        pc,
                    )?;
                    stack.push(value);
                }
            }
            InstructionKind::FileReadText | InstructionKind::FileWriteNew => {
                let limit = at_instruction(pop_integer(stack, IntegerType::I64), pc)? as i64;
                let write = matches!(instruction.kind, InstructionKind::FileWriteNew);
                let text = if write {
                    Some(at_instruction(string_heap::pop(stack), pc)?)
                } else {
                    None
                };
                let name = at_instruction(string_heap::pop(stack), pc)?;
                let crate::bytecode::InstructionOrigin::Source { node_id, span } =
                    instruction.origin
                else {
                    return Err(VmError::new(VmErrorKind::FileOriginMissing, pc));
                };
                let origin = files::Origin { node_id, span };
                if let Some(text) = text {
                    at_instruction(
                        input
                            .files
                            .write_value(&name.borrow_text(), &text.borrow_text(), limit, origin)
                            .map_err(|f| VmErrorKind::Files(Box::new(f))),
                        pc,
                    )?;
                } else {
                    let value = at_instruction(
                        input
                            .files
                            .read_value(heap, &name.borrow_text(), limit, origin)
                            .map_err(|f| VmErrorKind::Files(Box::new(f))),
                        pc,
                    )?;
                    stack.push(Value::String(value));
                }
            }
            InstructionKind::ReadLine => {
                let limit = at_instruction(pop_integer(stack, IntegerType::I64), pc)? as i64;
                let crate::bytecode::InstructionOrigin::Source { node_id, span } =
                    instruction.origin
                else {
                    return Err(VmError::new(VmErrorKind::InputOriginMissing, pc));
                };
                let value = at_instruction(
                    input
                        .stdin
                        .read_value(heap, limit, input::Origin { node_id, span })
                        .map_err(|f| VmErrorKind::Input(Box::new(f))),
                    pc,
                )?;
                stack.push(Value::String(value));
            }
            InstructionKind::StringConcat => {
                let right = at_instruction(string_heap::pop(stack), pc)?;
                let left = at_instruction(string_heap::pop(stack), pc)?;
                let value =
                    at_instruction(heap.concat(&left, &right).map_err(string_heap::error), pc)?;
                stack.push(Value::String(value));
            }
            InstructionKind::StringManage { retain } => {
                let value = at_instruction(string_heap::pop(stack), pc)?;
                at_instruction(heap.manage(&value, *retain).map_err(string_heap::error), pc)?;
            }
            InstructionKind::StringByteAt => {
                let index = at_instruction(pop_integer(stack, IntegerType::I64), pc)?;
                let value = at_instruction(pop_string(stack), pc)?;
                let byte = value.byte_at(index);
                stack.push(Value::Integer(byte, IntegerType::I64));
            }
            InstructionKind::StringByteLength => {
                let value = at_instruction(pop_string(stack), pc)?;
                // 対応する32/64ビット環境のRust文字列はisize::MAXを超えません。
                stack.push(Value::Integer(value.len() as i128, IntegerType::I64));
            }
            InstructionKind::StringFromUtf8Bytes => {
                let end = at_instruction(pop_i64(stack), pc)?;
                let start = at_instruction(pop_i64(stack), pc)?;
                let arr = at_instruction(pop_value(stack), pc)?;
                let result = heap.decode_utf8(&arr, start, end).ok_or_else(|| {
                    VmError::new(
                        VmErrorKind::TypeMismatch {
                            expected: Type::DynamicArray {
                                element: Box::new(Type::Integer(IntegerType::U8)),
                            },
                            actual: arr.ty(),
                        },
                        pc,
                    )
                })?;
                let text = at_instruction(result.map_err(string_heap::error), pc)?;
                stack.push(Value::String(text));
            }
            InstructionKind::ConvertNumeric { from, to, mode } => {
                let value = at_instruction(pop_value(stack), pc)?;
                stack.push(at_instruction(
                    numeric::convert_with_mode(value, *from, *to, *mode),
                    pc,
                )?);
            }
            InstructionKind::ConvertInteger { from, to } => {
                let value = at_instruction(pop_integer(stack, *from), pc)?;
                if !to.contains(value) {
                    return Err(VmError::new(
                        VmErrorKind::IntegerConversionOutOfRange {
                            from: *from,
                            to: *to,
                        },
                        pc,
                    ));
                }
                stack.push(Value::Integer(value, *to));
            }
            InstructionKind::PushBool(value) => {
                stack.push(Value::Bool(*value));
            }
            InstructionKind::PushString(value) => {
                let site = match instruction.origin {
                    InstructionOrigin::Source { node_id, .. } => node_id.0,
                    InstructionOrigin::Synthetic => pc,
                };
                stack.push(Value::String(heap.literal(site, value)));
            }

            InstructionKind::PushInteger(value, ty) => {
                if !ty.contains(*value) {
                    return Err(VmError::new(
                        VmErrorKind::InvalidIntegerValue { ty: *ty },
                        pc,
                    ));
                }
                stack.push(Value::Integer(*value, *ty));
            }

            InstructionKind::PushF32(value) => {
                stack.push(Value::F32(*value));
            }

            InstructionKind::PushF64(value) => {
                stack.push(Value::F64(*value));
            }

            InstructionKind::BorrowFixed {
                slot,
                path,
                element,
                length,
            } => {
                let value = slots
                    .get(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?
                    .as_ref()
                    .ok_or_else(|| {
                        VmError::new(VmErrorKind::UninitializedSlot { slot: *slot }, pc)
                    })?;
                let value = at_instruction(value.project_fields(path), pc)?;
                let values = at_instruction(value.fixed_array(element, *length), pc)?;
                stack.push(Value::BorrowedFixed {
                    element: element.clone(),
                    values: values.clone(),
                });
            }
            InstructionKind::Load(slot) => {
                let value = slots
                    .get(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?
                    .clone()
                    .ok_or_else(|| {
                        VmError::new(VmErrorKind::UninitializedSlot { slot: *slot }, pc)
                    })?;

                stack.push(value);
            }

            InstructionKind::Store(slot) => {
                let value = at_instruction(pop_value(stack), pc)?;

                let slot_definition = slot_info
                    .get(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;
                at_instruction(value.check_type(&slot_definition.ty), pc)?;

                let destination = slots
                    .get_mut(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;

                let initializer = initializers
                    .get_mut(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;

                if initializer.is_some_and(|initializer| initializer != pc) {
                    return Err(VmError::new(
                        VmErrorKind::SlotAlreadyInitialized { slot: *slot },
                        pc,
                    ));
                }

                *initializer = Some(pc);
                *destination = Some(value);
            }

            InstructionKind::Assign(slot) => {
                let value = at_instruction(pop_value(stack), pc)?;

                let slot_definition = slot_info
                    .get(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;

                if !slot_definition.mutable {
                    return Err(VmError::new(
                        VmErrorKind::AssignmentToImmutableSlot { slot: *slot },
                        pc,
                    ));
                }

                at_instruction(value.check_type(&slot_definition.ty), pc)?;

                let destination = slots
                    .get_mut(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;

                if destination.is_none() {
                    return Err(VmError::new(
                        VmErrorKind::AssignmentToUninitializedSlot { slot: *slot },
                        pc,
                    ));
                }

                *destination = Some(value);
            }

            InstructionKind::ArrayAssign { slot, path } => {
                let replacement = at_instruction(pop_value(stack), pc)?;
                indices.clear();
                indices
                    .try_reserve_exact(path.len())
                    .map_err(|_| VmError::new(VmErrorKind::AllocationFailed, pc))?;
                for _ in 0..path.len() {
                    indices.push(at_instruction(pop_i64(stack), pc)?);
                }
                indices.reverse();

                let slot_definition = slot_info
                    .get(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;
                if !slot_definition.mutable {
                    return Err(VmError::new(
                        VmErrorKind::AssignmentToImmutableSlot { slot: *slot },
                        pc,
                    ));
                }

                let destination = slots
                    .get_mut(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;
                let Some(current) = destination else {
                    return Err(VmError::new(
                        VmErrorKind::AssignmentToUninitializedSlot { slot: *slot },
                        pc,
                    ));
                };

                at_instruction(assign_array_path(current, path, &indices, replacement), pc)?;
            }

            InstructionKind::ArrayCheck { slot, path } => {
                let slot_definition = slot_info
                    .get(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?;
                if !slot_definition.mutable {
                    return Err(VmError::new(
                        VmErrorKind::AssignmentToImmutableSlot { slot: *slot },
                        pc,
                    ));
                }
                let current = slots
                    .get(*slot)
                    .ok_or_else(|| VmError::new(VmErrorKind::InvalidSlot { slot: *slot }, pc))?
                    .as_ref()
                    .ok_or_else(|| {
                        VmError::new(
                            VmErrorKind::AssignmentToUninitializedSlot { slot: *slot },
                            pc,
                        )
                    })?;
                if stack.len() < path.len() {
                    return Err(VmError::new(VmErrorKind::StackUnderflow, pc));
                }
                let indices = &stack[stack.len() - path.len()..];
                at_instruction(check_array_path(current, path, indices), pc)?;
            }

            InstructionKind::Construct {
                type_id,
                fields,
                has_base,
            } => {
                let definition = program.type_definitions.get(*type_id).ok_or_else(|| {
                    VmError::new(VmErrorKind::InvalidType { type_id: *type_id }, pc)
                })?;
                let mut values = vec![None; definition.fields.len()];

                for field in fields.iter().rev() {
                    let value = at_instruction(pop_value(stack), pc)?;
                    let field_definition =
                        definition.fields.get(field.field_id).ok_or_else(|| {
                            VmError::new(
                                VmErrorKind::InvalidField {
                                    type_id: *type_id,
                                    field_id: field.field_id,
                                },
                                pc,
                            )
                        })?;
                    at_instruction(value.check_type(&field_definition.ty), pc)?;
                    values[field.field_id] = Some(value);
                }

                if *has_base {
                    let base = at_instruction(pop_value(stack), pc)?;
                    let actual = base.ty();
                    if actual != Type::Named(*type_id) {
                        return Err(VmError::new(
                            VmErrorKind::TypeMismatch {
                                expected: Type::Named(*type_id),
                                actual,
                            },
                            pc,
                        ));
                    }
                    let Value::Aggregate {
                        fields: inherited, ..
                    } = base
                    else {
                        unreachable!("named values are aggregates")
                    };
                    // Load/引数受け渡しで複製した値を使い、元のスロットには触れません。
                    for (slot, value) in values.iter_mut().zip(inherited) {
                        if slot.is_none() {
                            *slot = Some(value);
                        }
                    }
                }
                let values = values
                    .into_iter()
                    .enumerate()
                    .map(|(field_id, value)| {
                        value.ok_or_else(|| {
                            VmError::new(
                                VmErrorKind::InvalidField {
                                    type_id: *type_id,
                                    field_id,
                                },
                                pc,
                            )
                        })
                    })
                    .collect::<Result<_, _>>()?;
                stack.push(Value::Aggregate {
                    type_id: *type_id,
                    fields: values,
                });
            }

            InstructionKind::FieldGet { type_id, field_id } => {
                let value = at_instruction(pop_value(stack), pc)?;
                let actual_type = value.ty();
                let Value::Aggregate {
                    type_id: aggregate_type,
                    mut fields,
                } = value
                else {
                    return Err(VmError::new(
                        VmErrorKind::TypeMismatch {
                            expected: Type::Named(*type_id),
                            actual: actual_type,
                        },
                        pc,
                    ));
                };
                if aggregate_type != *type_id {
                    return Err(VmError::new(
                        VmErrorKind::TypeMismatch {
                            expected: Type::Named(*type_id),
                            actual: Type::Named(aggregate_type),
                        },
                        pc,
                    ));
                }
                if *field_id >= fields.len() {
                    return Err(VmError::new(
                        VmErrorKind::InvalidField {
                            type_id: *type_id,
                            field_id: *field_id,
                        },
                        pc,
                    ));
                }
                // この命令で使い切るレコードから、選んだ値をそのままスタックに移します。
                stack.push(fields.swap_remove(*field_id));
            }

            InstructionKind::ConstructArray { element, length } => {
                let mut values = Vec::with_capacity(*length);
                for _ in 0..*length {
                    let value = at_instruction(pop_value(stack), pc)?;
                    at_instruction(value.check_type(element), pc)?;
                    values.push(value);
                }
                values.reverse();
                stack.push(Value::Array {
                    element: element.clone(),
                    values: values.into(),
                });
            }

            InstructionKind::Index { element, length } => {
                let index = at_instruction(pop_i64(stack), pc)?;
                let value = at_instruction(pop_value(stack), pc)?;
                let values = at_instruction(value.fixed_array(element, *length), pc)?;
                let index = at_instruction(array_index(index, *length), pc)?;
                stack.push(values[index].clone());
            }

            InstructionKind::Call {
                function_id,
                argument_count,
            } => {
                let function = program.functions.get(*function_id).ok_or_else(|| {
                    VmError::new(
                        VmErrorKind::InvalidFunction {
                            function_id: *function_id,
                        },
                        pc,
                    )
                })?;
                if *argument_count != function.parameter_count {
                    return Err(VmError::new(
                        VmErrorKind::InvalidArgumentCount {
                            expected: function.parameter_count,
                            actual: *argument_count,
                        },
                        pc,
                    ));
                }

                let first_argument = stack
                    .len()
                    .checked_sub(*argument_count)
                    .ok_or_else(|| VmError::new(VmErrorKind::StackUnderflow, pc))?;
                activation.pc = pc + 1;
                return Ok(FrameEvent::Call {
                    function_id: *function_id,
                    first_argument,
                    pc,
                });
            }

            InstructionKind::Return { has_value } => {
                if matches!(frame, Frame::Entry) {
                    return Err(VmError::new(VmErrorKind::InvalidReturn, pc));
                }

                let value = match (return_type, *has_value) {
                    (ReturnType::Void, false) => None,
                    (ReturnType::Value(expected), true) => {
                        let value = at_instruction(pop_value(stack), pc)?;
                        at_instruction(value.check_type(expected), pc)?;
                        Some(value)
                    }
                    _ => return Err(VmError::new(VmErrorKind::InvalidReturn, pc)),
                };

                if !stack.is_empty() {
                    return Err(VmError::new(
                        VmErrorKind::UnusedStackValues { count: stack.len() },
                        pc,
                    ));
                }
                return Ok(FrameEvent::Return(value, instruction.origin));
            }

            InstructionKind::Add(ty) => {
                at_instruction(binary(ty.clone(), stack, BinaryOperation::Add), pc)?;
            }

            InstructionKind::Subtract(ty) => {
                at_instruction(binary(ty.clone(), stack, BinaryOperation::Subtract), pc)?;
            }

            InstructionKind::Multiply(ty) => {
                at_instruction(binary(ty.clone(), stack, BinaryOperation::Multiply), pc)?;
            }

            InstructionKind::Divide(ty) => {
                at_instruction(binary(ty.clone(), stack, BinaryOperation::Divide), pc)?;
            }

            InstructionKind::Equal(ty) => {
                at_instruction(compare(ty.clone(), stack, Comparison::Equal), pc)?;
            }

            InstructionKind::NotEqual(ty) => {
                at_instruction(compare(ty.clone(), stack, Comparison::NotEqual), pc)?;
            }

            InstructionKind::Less(ty) => {
                at_instruction(compare(ty.clone(), stack, Comparison::Less), pc)?;
            }

            InstructionKind::LessEqual(ty) => {
                at_instruction(compare(ty.clone(), stack, Comparison::LessEqual), pc)?;
            }

            InstructionKind::Greater(ty) => {
                at_instruction(compare(ty.clone(), stack, Comparison::Greater), pc)?;
            }

            InstructionKind::GreaterEqual(ty) => {
                at_instruction(compare(ty.clone(), stack, Comparison::GreaterEqual), pc)?;
            }

            InstructionKind::Negate(ty) => {
                at_instruction(negate(ty.clone(), stack), pc)?;
            }

            InstructionKind::BitNot(ty) => {
                let value = at_instruction(pop_integer(stack, *ty), pc)?;
                let mask = if ty.is_signed() { -1 } else { ty.maximum() };
                stack.push(Value::Integer(value ^ mask, *ty));
            }
            InstructionKind::Remainder(ty) => {
                at_instruction(
                    integer_binary(*ty, stack, IntegerBinaryOperation::Remainder),
                    pc,
                )?;
            }
            InstructionKind::BitAnd(ty) => {
                at_instruction(
                    integer_binary(*ty, stack, IntegerBinaryOperation::BitAnd),
                    pc,
                )?;
            }
            InstructionKind::BitOr(ty) => {
                at_instruction(
                    integer_binary(*ty, stack, IntegerBinaryOperation::BitOr),
                    pc,
                )?;
            }
            InstructionKind::Wrapping(op, ty) => {
                at_instruction(
                    integer_binary(*ty, stack, IntegerBinaryOperation::Wrapping(*op)),
                    pc,
                )?;
            }
            InstructionKind::BitXor(ty) => {
                at_instruction(
                    integer_binary(*ty, stack, IntegerBinaryOperation::BitXor),
                    pc,
                )?;
            }
            InstructionKind::ShiftLeft(ty) => {
                at_instruction(
                    integer_binary(*ty, stack, IntegerBinaryOperation::ShiftLeft),
                    pc,
                )?;
            }
            InstructionKind::ShiftRight(ty) => {
                at_instruction(
                    integer_binary(*ty, stack, IntegerBinaryOperation::ShiftRight),
                    pc,
                )?;
            }
            InstructionKind::Not => {
                let value = at_instruction(pop_bool(stack), pc)?;
                stack.push(Value::Bool(!value));
            }

            InstructionKind::Write { ty, quoted } => {
                let value = at_instruction(pop_value(stack), pc)?;
                let text = at_instruction(format_value(value, ty.clone()), pc)?;
                let mut rendered = String::new();
                if *quoted {
                    crate::runtime::value::write_quoted(&mut rendered, &text);
                } else {
                    rendered.push_str(&text);
                }
                at_instruction(
                    output
                        .write(
                            &rendered,
                            match instruction.origin {
                                crate::bytecode::InstructionOrigin::Source { node_id, span } => {
                                    Some(output::Origin { node_id, span })
                                }
                                crate::bytecode::InstructionOrigin::Synthetic => None,
                            },
                        )
                        .map_err(|f| VmErrorKind::Output(Box::new(f))),
                    pc,
                )?;
            }
            InstructionKind::Flush => {
                at_instruction(
                    output
                        .flush(match instruction.origin {
                            crate::bytecode::InstructionOrigin::Source { node_id, span } => {
                                Some(output::Origin { node_id, span })
                            }
                            crate::bytecode::InstructionOrigin::Synthetic => None,
                        })
                        .map_err(|f| VmErrorKind::Output(Box::new(f))),
                    pc,
                )?;
            }
            InstructionKind::Print(ty) => {
                let value = at_instruction(pop_value(stack), pc)?;
                let mut text = at_instruction(format_value(value, ty.clone()), pc)?;
                text.push('\n');
                at_instruction(
                    output
                        .write(
                            &text,
                            match instruction.origin {
                                crate::bytecode::InstructionOrigin::Source { node_id, span } => {
                                    Some(output::Origin { node_id, span })
                                }
                                crate::bytecode::InstructionOrigin::Synthetic => None,
                            },
                        )
                        .map_err(|f| VmErrorKind::Output(Box::new(f))),
                    pc,
                )?;
            }
            InstructionKind::JumpIfFalse(target) => {
                let condition = at_instruction(pop_bool(stack), pc)?;

                if let Some(trace) = &mut input.trace
                    && let Some(node) = instruction.if_condition
                    && let InstructionOrigin::Source { span, .. } = instruction.origin
                    && !matches!(frame, Frame::Function(id) if !crate::ir::traces_source_conditions(program.functions[id].lowering))
                {
                    trace.record(Event::Branch {
                        taken: condition,
                        site: Site {
                            node: Some(node),
                            span,
                        },
                    });
                }
                if !condition {
                    pc = *target;
                    continue;
                }
            }

            InstructionKind::Jump(target) => {
                pc = *target;
                continue;
            }

            InstructionKind::Halt => {
                if matches!(frame, Frame::Function(_)) {
                    return Err(VmError::new(VmErrorKind::InvalidReturn, pc));
                }
                break;
            }
        }

        pc += 1;
    }

    if !activation.buffers.stack.is_empty() {
        return Err(VmError::new(
            VmErrorKind::UnusedStackValues {
                count: activation.buffers.stack.len(),
            },
            pc,
        ));
    }

    Ok(FrameEvent::Return(None, InstructionOrigin::Synthetic))
}

#[derive(Clone, Copy)]
enum IntegerBinaryOperation {
    Remainder,
    BitAnd,
    BitOr,
    BitXor,
    Wrapping(crate::types::WrappingOp),
    ShiftLeft,
    ShiftRight,
}

fn integer_binary(
    ty: IntegerType,
    stack: &mut Vec<Value>,
    op: IntegerBinaryOperation,
) -> VmResult<()> {
    let right = pop_integer(stack, ty)?;
    let left = pop_integer(stack, ty)?;
    if matches!(
        op,
        IntegerBinaryOperation::ShiftLeft | IntegerBinaryOperation::ShiftRight
    ) && (right < 0 || right >= i128::from(ty.bit_width()))
    {
        return Err(VmErrorKind::InvalidShiftCount { ty, count: right });
    }
    // 広い型で計算し、最小値 % -1と左シフトをホスト側の桁あふれから守ります。
    let value = match op {
        IntegerBinaryOperation::Remainder => {
            if right == 0 {
                return Err(VmErrorKind::RemainderByZero);
            }
            left % right
        }
        IntegerBinaryOperation::BitAnd => left & right,
        IntegerBinaryOperation::BitOr => left | right,
        IntegerBinaryOperation::BitXor => left ^ right,
        IntegerBinaryOperation::Wrapping(op) => op.evaluate(ty, left, right),
        IntegerBinaryOperation::ShiftLeft => left << right,
        IntegerBinaryOperation::ShiftRight => left >> right,
    };
    if value < ty.minimum() || value > ty.maximum() {
        return Err(VmErrorKind::IntegerOverflow {
            operation: IntegerOperation::ShiftLeft,
            ty: Type::Integer(ty),
        });
    }
    stack.push(Value::Integer(value, ty));
    Ok(())
}

#[derive(Clone, Copy)]
enum BinaryOperation {
    Add,
    Subtract,
    Multiply,
    Divide,
}

fn binary(ty: Type, stack: &mut Vec<Value>, operation: BinaryOperation) -> VmResult<()> {
    match ty {
        Type::Bool => {
            return Err(VmErrorKind::TypeMismatch {
                expected: Type::Integer(IntegerType::I64),
                actual: Type::Bool,
            });
        }

        Type::Integer(integer) => {
            let right = pop_integer(stack, integer)? as i128;
            let left = pop_integer(stack, integer)? as i128;
            let value = match operation {
                BinaryOperation::Add => left + right,
                BinaryOperation::Subtract => left - right,
                BinaryOperation::Multiply => {
                    left.checked_mul(right)
                        .ok_or_else(|| VmErrorKind::IntegerOverflow {
                            operation: IntegerOperation::Multiply,
                            ty: ty.clone(),
                        })?
                }
                BinaryOperation::Divide => {
                    if right == 0 {
                        return Err(VmErrorKind::DivisionByZero);
                    }
                    left / right
                }
            };
            if value < integer.minimum() || value > integer.maximum() {
                let operation = match operation {
                    BinaryOperation::Add => IntegerOperation::Add,
                    BinaryOperation::Subtract => IntegerOperation::Subtract,
                    BinaryOperation::Multiply => IntegerOperation::Multiply,
                    BinaryOperation::Divide => return Err(VmErrorKind::DivisionOverflow),
                };
                return Err(VmErrorKind::IntegerOverflow { operation, ty });
            }
            stack.push(Value::Integer(value, integer));
        }

        Type::F32 => {
            let right = pop_f32(stack)?;

            let left = pop_f32(stack)?;

            let value = match operation {
                BinaryOperation::Add => left + right,

                BinaryOperation::Subtract => left - right,

                BinaryOperation::Multiply => left * right,

                BinaryOperation::Divide => left / right,
            };

            stack.push(Value::F32(value));
        }

        Type::F64 => {
            let right = pop_f64(stack)?;

            let left = pop_f64(stack)?;

            let value = match operation {
                BinaryOperation::Add => left + right,

                BinaryOperation::Subtract => left - right,

                BinaryOperation::Multiply => left * right,

                BinaryOperation::Divide => left / right,
            };

            stack.push(Value::F64(value));
        }

        Type::String | Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. } => {
            return Err(VmErrorKind::TypeMismatch {
                expected: Type::Integer(IntegerType::I64),
                actual: ty,
            });
        }
    }

    Ok(())
}

#[derive(Clone, Copy)]
enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

fn compare(ty: Type, stack: &mut Vec<Value>, comparison: Comparison) -> VmResult<()> {
    let result = match ty {
        Type::String => {
            let right = pop_string(stack)?;
            let left = pop_string(stack)?;
            match comparison {
                Comparison::Equal => left == right,
                Comparison::NotEqual => left != right,
                _ => return Err(VmErrorKind::InvalidComparisonType { ty }),
            }
        }
        Type::Bool => {
            let right = pop_bool(stack)?;
            let left = pop_bool(stack)?;

            match comparison {
                Comparison::Equal => left == right,
                Comparison::NotEqual => left != right,
                Comparison::Less
                | Comparison::LessEqual
                | Comparison::Greater
                | Comparison::GreaterEqual => {
                    return Err(VmErrorKind::InvalidComparisonType { ty });
                }
            }
        }
        Type::Integer(integer) => {
            let right = pop_integer(stack, integer)?;
            let left = pop_integer(stack, integer)?;
            compare_values(left, right, comparison)
        }
        Type::F32 => {
            let right = pop_f32(stack)?;
            let left = pop_f32(stack)?;
            compare_values(left, right, comparison)
        }
        Type::F64 => {
            let right = pop_f64(stack)?;
            let left = pop_f64(stack)?;
            compare_values(left, right, comparison)
        }
        Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. } => {
            return Err(VmErrorKind::InvalidComparisonType { ty });
        }
    };

    stack.push(Value::Bool(result));
    Ok(())
}

fn compare_values<T: PartialEq + PartialOrd>(left: T, right: T, comparison: Comparison) -> bool {
    match comparison {
        Comparison::Equal => left == right,
        Comparison::NotEqual => left != right,
        Comparison::Less => left < right,
        Comparison::LessEqual => left <= right,
        Comparison::Greater => left > right,
        Comparison::GreaterEqual => left >= right,
    }
}

fn negate(ty: Type, stack: &mut Vec<Value>) -> VmResult<()> {
    match ty {
        Type::Bool => {
            return Err(VmErrorKind::TypeMismatch {
                expected: Type::Integer(IntegerType::I64),
                actual: Type::Bool,
            });
        }

        Type::Integer(integer) => {
            if !integer.is_signed() {
                return Err(VmErrorKind::InvalidNegationType { ty: integer });
            }
            let value = pop_integer(stack, integer)?;
            let value = value
                .checked_neg()
                .filter(|value| integer.contains(*value))
                .ok_or(VmErrorKind::IntegerOverflow {
                    operation: IntegerOperation::Negate,
                    ty,
                })?;
            stack.push(Value::Integer(value, integer));
        }

        Type::F32 => {
            let value = pop_f32(stack)?;

            stack.push(Value::F32(-value));
        }

        Type::F64 => {
            let value = pop_f64(stack)?;

            stack.push(Value::F64(-value));
        }

        Type::String | Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. } => {
            return Err(VmErrorKind::TypeMismatch {
                expected: Type::Integer(IntegerType::I64),
                actual: ty,
            });
        }
    }

    Ok(())
}

fn pop_value(stack: &mut Vec<Value>) -> VmResult<Value> {
    stack.pop().ok_or(VmErrorKind::StackUnderflow)
}

fn pop_i64(stack: &mut Vec<Value>) -> VmResult<i64> {
    pop_integer(stack, IntegerType::I64).map(|value| value as i64)
}

fn pop_integer(stack: &mut Vec<Value>, ty: IntegerType) -> VmResult<i128> {
    match pop_value(stack)? {
        Value::Integer(value, actual) if actual == ty => Ok(value),

        other => Err(VmErrorKind::TypeMismatch {
            expected: Type::Integer(ty),
            actual: other.ty(),
        }),
    }
}

fn array_error(error: ArrayError) -> VmErrorKind {
    match error {
        ArrayError::AllocationSizeOverflow => VmErrorKind::AllocationSizeOverflow,
        ArrayError::AllocationLimitExceeded => VmErrorKind::AllocationLimitExceeded,
        ArrayError::AllocationFailed => VmErrorKind::AllocationFailed,
        ArrayError::InvalidOwnership | ArrayError::IndexOutOfBounds => {
            VmErrorKind::InvalidArrayOwnership
        }
    }
}
fn pop_dynamic_array(stack: &mut Vec<Value>) -> VmResult<(Type, ArrayValue<Value>)> {
    match pop_value(stack)? {
        Value::DynamicArray { element, storage } => Ok((element, storage)),
        _ => Err(VmErrorKind::InvalidArrayOwnership),
    }
}
fn read_array(value: Value, element: &Type, index: Option<i64>, capacity: bool) -> VmResult<Value> {
    match value {
        Value::BorrowedFixed {
            element: actual,
            values,
        } if &actual == element => {
            if capacity {
                return Err(VmErrorKind::InvalidArrayOwnership);
            }
            match index {
                Some(i) => Ok(values[array_index(i, values.len())?].clone()),
                None => Ok(Value::Integer(values.len() as i128, IntegerType::I64)),
            }
        }
        Value::DynamicArray {
            element: actual,
            storage,
        } if &actual == element => match index {
            Some(i) => storage
                .get(array_index(i, storage.len())?)
                .map_err(array_error),
            None => {
                let n = if capacity {
                    storage.capacity()
                } else {
                    storage.len()
                };
                Ok(Value::Integer(n as i128, IntegerType::I64))
            }
        },
        other @ (Value::DynamicArray { .. } | Value::BorrowedFixed { .. }) => {
            Err(VmErrorKind::TypeMismatch {
                expected: Type::DynamicArray {
                    element: Box::new(element.clone()),
                },
                actual: other.ty(),
            })
        }
        _ => Err(VmErrorKind::InvalidArrayOwnership),
    }
}

fn array_index(index: i64, length: usize) -> VmResult<usize> {
    usize::try_from(index)
        .ok()
        .filter(|i| *i < length)
        .ok_or(VmErrorKind::ArrayIndexOutOfBounds { index, length })
}
fn checked_array_slot(current: &Value, access: &ArrayAccess, index: i64) -> VmResult<usize> {
    if let Some(length) = access.length {
        current.fixed_array(&access.element, length)?;
        return array_index(index, length);
    }
    match current {
        Value::DynamicArray { element, storage } if element == &access.element => {
            array_index(index, storage.len())
        }
        Value::BorrowedFixed { element, .. } if element == &access.element => {
            Err(VmErrorKind::InvalidArrayOwnership)
        }
        _ => Err(VmErrorKind::TypeMismatch {
            expected: Type::DynamicArray {
                element: Box::new(access.element.clone()),
            },
            actual: current.ty(),
        }),
    }
}
fn assign_array_path(
    current: &mut Value,
    path: &[ArrayAccess],
    indices: &[i64],
    replacement: Value,
) -> VmResult<()> {
    let Some((access, rest)) = path.split_first() else {
        return Err(VmErrorKind::InvalidArrayOwnership);
    };
    let Some((&index, remaining)) = indices.split_first() else {
        return Err(VmErrorKind::StackUnderflow);
    };
    let i = checked_array_slot(current, access, index)?;
    if rest.is_empty() {
        replacement.check_type(&access.element)?;
    }
    match current {
        Value::Array { values, .. } => {
            let item = &mut std::rc::Rc::make_mut(values)[i];
            if rest.is_empty() {
                *item = replacement;
                Ok(())
            } else {
                assign_array_path(item, rest, remaining, replacement)
            }
        }
        Value::DynamicArray { storage, .. } => {
            let item = if rest.is_empty() {
                replacement
            } else {
                let mut child = storage.get(i).map_err(array_error)?;
                assign_array_path(&mut child, rest, remaining, replacement)?;
                child
            };
            storage.set(i, item).map_err(array_error)
        }
        _ => Err(VmErrorKind::InvalidArrayOwnership),
    }
}
fn check_array_path(current: &Value, path: &[ArrayAccess], indices: &[Value]) -> VmResult<()> {
    let mut current = current.clone();
    for (n, (access, index)) in path.iter().zip(indices).enumerate() {
        let Value::Integer(index, IntegerType::I64) = index else {
            return Err(VmErrorKind::TypeMismatch {
                expected: Type::Integer(IntegerType::I64),
                actual: index.ty(),
            });
        };
        let i = checked_array_slot(&current, access, *index as i64)?;
        if n + 1 < path.len() {
            current = match current {
                Value::Array { values, .. } => values[i].clone(),
                Value::DynamicArray { storage, .. } => storage.get(i).map_err(array_error)?,
                _ => return Err(VmErrorKind::InvalidArrayOwnership),
            };
        }
    }
    Ok(())
}

fn pop_bool(stack: &mut Vec<Value>) -> VmResult<bool> {
    match pop_value(stack)? {
        Value::Bool(value) => Ok(value),

        other => Err(VmErrorKind::TypeMismatch {
            expected: Type::Bool,
            actual: other.ty(),
        }),
    }
}

fn pop_string(stack: &mut Vec<Value>) -> VmResult<StringValue> {
    match pop_value(stack)? {
        Value::String(value) => Ok(value),
        other => Err(VmErrorKind::TypeMismatch {
            expected: Type::String,
            actual: other.ty(),
        }),
    }
}

fn pop_f32(stack: &mut Vec<Value>) -> VmResult<f32> {
    match pop_value(stack)? {
        Value::F32(value) => Ok(value),

        other => Err(VmErrorKind::TypeMismatch {
            expected: Type::F32,
            actual: other.ty(),
        }),
    }
}

fn pop_f64(stack: &mut Vec<Value>) -> VmResult<f64> {
    match pop_value(stack)? {
        Value::F64(value) => Ok(value),

        other => Err(VmErrorKind::TypeMismatch {
            expected: Type::F64,
            actual: other.ty(),
        }),
    }
}

fn format_value(value: Value, expected: Type) -> VmResult<String> {
    match (value, expected) {
        (Value::Bool(value), Type::Bool) => Ok(value.to_string()),
        (Value::String(value), Type::String) => Ok(value.text()),

        (Value::Integer(value, actual), Type::Integer(expected)) if actual == expected => {
            Ok(value.to_string())
        }

        (Value::F32(value), Type::F32) => Ok(float_output::f32(value)),

        (Value::F64(value), Type::F64) => Ok(float_output::f64(value)),

        (value, expected) => Err(VmErrorKind::TypeMismatch {
            expected,
            actual: value.ty(),
        }),
    }
}

/// 起動対象を登録した接続と転送領域上限を明示して実行します。暗黙のOS接続は行いません。
pub fn run_with_processes<B: process::Backend>(
    program: &BytecodeProgram,
    processes: &mut process::Processes<B>,
    transfer_bytes: usize,
) -> std::result::Result<String, VmError> {
    run_process_resources(
        program,
        &mut Capture::default(),
        &mut input::unconfigured(),
        &Arguments::unconfigured(),
        &mut files::unconfigured(),
        Some(process_access::Connection {
            access: processes,
            available: transfer_bytes,
        }),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::{Value, execute_function};
    use crate::types::IntegerType;
    use crate::{
        bytecode::{self, BytecodeProgram, Instruction, InstructionKind, Slot, Type},
        compile_to_bytecode, compile_to_ir,
    };

    use super::{IntegerOperation, VmErrorKind, run};

    #[test]
    fn executes_floating_point_program() {
        let program =
            compile_to_ir("a: f32 = 0.1 + 0.2; b: f64 = 0.1 + 0.2; print(a); print(b);").unwrap();

        let bytecode = bytecode::lower(&program).unwrap();

        let output = run(&bytecode).unwrap();

        assert_eq!(output, "0.300000012\n0.30000000000000004\n");
    }

    #[test]
    fn reports_integer_division_by_zero_at_instruction() {
        let program = compile_to_bytecode("print(1 / 0);").unwrap();

        let error = run(&program).unwrap_err();

        assert_eq!(error.kind(), VmErrorKind::DivisionByZero);
        assert_eq!(error.instruction_index(), 2);
    }

    #[test]
    fn distinguishes_integer_division_overflow() {
        let program = BytecodeProgram {
            array_heap_limit: crate::ir::DEFAULT_ARRAY_HEAP_LIMIT,
            string_heap_limit: crate::ir::DEFAULT_STRING_HEAP_LIMIT,
            type_definitions: Vec::new(),
            functions: Vec::new(),
            slots: Vec::new(),
            instructions: vec![
                Instruction::synthetic(InstructionKind::PushInteger(
                    i64::MIN as i128,
                    IntegerType::I64,
                )),
                Instruction::synthetic(InstructionKind::PushInteger(-1, IntegerType::I64)),
                Instruction::synthetic(InstructionKind::Divide(Type::Integer(IntegerType::I64))),
                Instruction::synthetic(InstructionKind::Halt),
            ],
        };

        let error = run(&program).unwrap_err();

        assert_eq!(error.kind(), VmErrorKind::DivisionOverflow);
        assert_eq!(error.instruction_index(), 2);
    }

    #[test]
    fn reports_integer_addition_overflow_at_instruction() {
        let program = compile_to_bytecode("print(9223372036854775807 + 1);").unwrap();

        let error = run(&program).unwrap_err();

        assert_eq!(
            error.kind(),
            VmErrorKind::IntegerOverflow {
                operation: IntegerOperation::Add,
                ty: Type::Integer(IntegerType::I64),
            }
        );
        assert_eq!(error.instruction_index(), 2);
    }

    #[test]
    fn reports_integer_subtraction_overflow_at_instruction() {
        let program = BytecodeProgram {
            array_heap_limit: crate::ir::DEFAULT_ARRAY_HEAP_LIMIT,
            string_heap_limit: crate::ir::DEFAULT_STRING_HEAP_LIMIT,
            type_definitions: Vec::new(),
            functions: Vec::new(),
            slots: Vec::new(),
            instructions: vec![
                Instruction::synthetic(InstructionKind::PushInteger(
                    i64::MIN as i128,
                    IntegerType::I64,
                )),
                Instruction::synthetic(InstructionKind::PushInteger(1, IntegerType::I64)),
                Instruction::synthetic(InstructionKind::Subtract(Type::Integer(IntegerType::I64))),
                Instruction::synthetic(InstructionKind::Halt),
            ],
        };

        let error = run(&program).unwrap_err();

        assert_eq!(
            error.kind(),
            VmErrorKind::IntegerOverflow {
                operation: IntegerOperation::Subtract,
                ty: Type::Integer(IntegerType::I64),
            }
        );
        assert_eq!(error.instruction_index(), 2);
    }

    #[test]
    fn reports_integer_multiplication_overflow_at_instruction() {
        let program = compile_to_bytecode("print(9223372036854775807 * 2);").unwrap();

        let error = run(&program).unwrap_err();

        assert_eq!(
            error.kind(),
            VmErrorKind::IntegerOverflow {
                operation: IntegerOperation::Multiply,
                ty: Type::Integer(IntegerType::I64),
            }
        );
        assert_eq!(error.instruction_index(), 2);
    }

    #[test]
    fn reports_integer_negation_overflow_at_instruction() {
        let program = BytecodeProgram {
            array_heap_limit: crate::ir::DEFAULT_ARRAY_HEAP_LIMIT,
            string_heap_limit: crate::ir::DEFAULT_STRING_HEAP_LIMIT,
            type_definitions: Vec::new(),
            functions: Vec::new(),
            slots: Vec::new(),
            instructions: vec![
                Instruction::synthetic(InstructionKind::PushInteger(
                    i64::MIN as i128,
                    IntegerType::I64,
                )),
                Instruction::synthetic(InstructionKind::Negate(Type::Integer(IntegerType::I64))),
                Instruction::synthetic(InstructionKind::Halt),
            ],
        };

        let error = run(&program).unwrap_err();

        assert_eq!(
            error.kind(),
            VmErrorKind::IntegerOverflow {
                operation: IntegerOperation::Negate,
                ty: Type::Integer(IntegerType::I64),
            }
        );
        assert_eq!(error.instruction_index(), 1);
    }

    #[test]
    fn reports_overflow_when_negating_the_minimum_i64_literal() {
        let program = compile_to_bytecode("print(--9223372036854775808);").unwrap();

        let error = run(&program).unwrap_err();

        assert_eq!(
            error.kind(),
            VmErrorKind::IntegerOverflow {
                operation: IntegerOperation::Negate,
                ty: Type::Integer(IntegerType::I64),
            }
        );
        assert_eq!(error.instruction_index(), 1);
    }

    #[test]
    fn malformed_array_arguments_report_the_callee_and_both_types() {
        let original = compile_to_bytecode(
            "fn fixed(row: [i64; 2]) -> void { print(row[0]); }
             fn owned(row: [i64]) -> void { print(row[1]); }
             fn view(borrow row: [i64]) -> void { print(row[0]); }
             xs: = [7, 8]; print(1);
             fixed(xs); owned(array_copy(xs)); view(borrow xs);",
        )
        .unwrap();
        assert_eq!(run(&original).unwrap(), "1\n7\n8\n7\n");

        let fixed = |length| Type::Array {
            element: Box::new(Type::Integer(IntegerType::I64)),
            length,
        };
        let dynamic = |element| Type::DynamicArray {
            element: Box::new(element),
        };
        let ints = dynamic(Type::Integer(IntegerType::I64));
        for (name, expected, actual, prior) in [
            ("fixed", fixed(1), fixed(2), "1\n"),
            ("owned", dynamic(Type::Bool), ints.clone(), "1\n7\n"),
            // A borrowed fixed array reaches a slice parameter as [i64].
            ("view", fixed(2), ints, "1\n7\n8\n"),
        ] {
            let mut program = original.clone();
            let id = program
                .functions
                .iter()
                .position(|f| f.name == name)
                .unwrap();
            program.functions[id].slots[0].ty = expected.clone();
            let error = run(&program).unwrap_err();
            assert_eq!(error.kind(), VmErrorKind::TypeMismatch { expected, actual });
            assert_eq!(error.function_id(), Some(id));
            assert_eq!(error.instruction_index(), 0);
            assert_eq!(error.output(), prior);
        }
    }

    #[test]
    fn malformed_array_stores_and_returns_report_the_failing_instruction() {
        let original = compile_to_bytecode(
            "fn update() -> [i64; 2] {
                 print(2);
                 mut row: = [7, 8];
                 mut flags: = [true, false];
                 print(3);
                 row = [8, 9];
                 print(4);
                 return row;
             }
             print(1); result: = update(); print(result[1]);",
        )
        .unwrap();
        assert_eq!(run(&original).unwrap(), "1\n2\n3\n4\n9\n");
        let (id, function) = original
            .functions
            .iter()
            .enumerate()
            .find(|(_, f)| f.name == "update")
            .unwrap();
        let slot = |name: &str| function.slots.iter().position(|s| s.name == name).unwrap();
        let row = slot("row");
        let flags = slot("flags");
        let pair = |element| Type::Array {
            element: Box::new(element),
            length: 2,
        };
        let mut checked = 0;
        for (pc, instruction) in function.instructions.iter().enumerate() {
            let (replacement, prior) = match instruction.kind {
                InstructionKind::Store(i) if i == row => {
                    (Some(InstructionKind::Store(flags)), "1\n2\n")
                }
                InstructionKind::Assign(i) if i == row => {
                    (Some(InstructionKind::Assign(flags)), "1\n2\n3\n")
                }
                InstructionKind::Return { has_value: true } => (None, "1\n2\n3\n4\n"),
                _ => continue,
            };
            let mut program = original.clone();
            let target = &mut program.functions[id];
            let expected = pair(Type::Bool);
            if let Some(kind) = replacement {
                target.instructions[pc].kind = kind;
            } else {
                target.return_type = bytecode::ReturnType::Value(expected.clone());
            }
            let error = run(&program).unwrap_err();
            assert_eq!(
                error.kind(),
                VmErrorKind::TypeMismatch {
                    expected,
                    actual: pair(Type::Integer(IntegerType::I64))
                }
            );
            assert_eq!(error.function_id(), Some(id));
            assert_eq!(error.instruction_index(), pc);
            assert_eq!(error.output(), prior);
            checked += 1;
        }
        assert_eq!(checked, 3);
    }

    #[test]
    fn malformed_fixed_array_reads_report_the_instruction_and_both_types() {
        let source = "fn first(borrow a: [i64]) -> i64 { return a[0]; }
                      a: [i64; 2] = [7, 8]; print(1); print(array_len(a)); print(first(borrow a)); print(a[1]);";
        let original = compile_to_bytecode(source).unwrap();
        assert_eq!(run(&original).unwrap(), "1\n2\n7\n8\n");
        let mut checked = 0;
        for (pc, instruction) in original.instructions.iter().enumerate() {
            let prefix = match instruction.kind {
                InstructionKind::ArrayLength { .. } => "1\n",
                InstructionKind::BorrowFixed { .. } => "1\n2\n",
                InstructionKind::Index { .. } => "1\n2\n7\n",
                _ => continue,
            };
            let mut program = original.clone();
            match &mut program.instructions[pc].kind {
                InstructionKind::ArrayLength { length, .. }
                | InstructionKind::BorrowFixed { length, .. }
                | InstructionKind::Index { length, .. } => *length = 1,
                _ => unreachable!(),
            }
            let array = |length| Type::Array {
                element: Box::new(Type::Integer(IntegerType::I64)),
                length,
            };
            let error = run(&program).unwrap_err();
            assert_eq!(
                error.kind(),
                VmErrorKind::TypeMismatch {
                    expected: array(1),
                    actual: array(2)
                }
            );
            assert_eq!(error.instruction_index(), pc);
            assert_eq!(error.output(), prefix);
            checked += 1;
        }
        assert_eq!(checked, 3);
    }

    #[test]
    fn successive_writes_use_only_the_indices_of_the_current_assignment() {
        let source = "mut grid: [[i64; 2]; 2] = [[1, 2], [3, 4]];
                      saved: = grid;
                      mut line: [i64] = array_copy([5, 6]);
                      grid[1][0] = 7;
                      line[0] = 8;
                      grid[0][1] = line[0];
                      print(grid[1][0]);
                      print(grid[0][1]);
                      print(saved[0][1]);
                      print(saved[1][0]);
                      line[2] = 9;";
        let program = compile_to_bytecode(source).unwrap();
        let error = run(&program).unwrap_err();
        assert_eq!(error.output(), "7\n8\n2\n3\n");
        assert_eq!(
            error.kind(),
            VmErrorKind::ArrayIndexOutOfBounds {
                index: 2,
                length: 2,
            }
        );
        let code = error
            .function_id()
            .map(|id| &program.functions[id].instructions)
            .unwrap_or(&program.instructions);
        let stopped = &code[error.instruction_index()];
        // Dynamic element access is checked before replacing the old element.
        assert!(matches!(stopped.kind, InstructionKind::DynamicIndex { .. }));
        let crate::bytecode::InstructionOrigin::Source { span, .. } = stopped.origin else {
            panic!("missing source position")
        };
        assert_eq!(&source[span.start()..span.end()], "[2]");
        assert_eq!(span.start(), source.rfind("[2]").unwrap());
    }

    #[test]
    fn array_writes_check_type_and_ownership_before_bounds() {
        let view = Value::BorrowedFixed {
            element: Type::Bool,
            values: std::rc::Rc::from([Value::Bool(true)]),
        };
        let mut access = bytecode::ArrayAccess {
            element: Type::Bool,
            length: None,
        };
        assert_eq!(
            super::checked_array_slot(&view, &access, -1),
            Err(VmErrorKind::InvalidArrayOwnership)
        );
        access.element = Type::F64;
        assert_eq!(
            super::checked_array_slot(&view, &access, -1),
            Err(VmErrorKind::TypeMismatch {
                expected: Type::DynamicArray {
                    element: Box::new(Type::F64)
                },
                actual: Type::DynamicArray {
                    element: Box::new(Type::Bool)
                },
            })
        );
    }

    #[test]
    fn rejects_bytecode_assignment_to_immutable_slot() {
        let program = BytecodeProgram {
            array_heap_limit: crate::ir::DEFAULT_ARRAY_HEAP_LIMIT,
            string_heap_limit: crate::ir::DEFAULT_STRING_HEAP_LIMIT,
            type_definitions: Vec::new(),
            functions: Vec::new(),
            slots: vec![Slot {
                name: "value".into(),
                ty: Type::Integer(IntegerType::I64),
                mutable: false,
            }],
            instructions: vec![
                Instruction::synthetic(InstructionKind::PushInteger(1, IntegerType::I64)),
                Instruction::synthetic(InstructionKind::Store(0)),
                Instruction::synthetic(InstructionKind::PushInteger(2, IntegerType::I64)),
                Instruction::synthetic(InstructionKind::Assign(0)),
                Instruction::synthetic(InstructionKind::Halt),
            ],
        };

        let error = run(&program).unwrap_err();

        assert_eq!(
            error.kind(),
            VmErrorKind::AssignmentToImmutableSlot { slot: 0 }
        );
        assert_eq!(error.instruction_index(), 3);
    }

    #[test]
    fn rejects_distinct_initializers_for_the_same_slot() {
        let program = BytecodeProgram {
            array_heap_limit: crate::ir::DEFAULT_ARRAY_HEAP_LIMIT,
            string_heap_limit: crate::ir::DEFAULT_STRING_HEAP_LIMIT,
            type_definitions: Vec::new(),
            functions: Vec::new(),
            slots: vec![Slot {
                name: "value".into(),
                ty: Type::Integer(IntegerType::I64),
                mutable: false,
            }],
            instructions: vec![
                Instruction::synthetic(InstructionKind::PushInteger(1, IntegerType::I64)),
                Instruction::synthetic(InstructionKind::Store(0)),
                Instruction::synthetic(InstructionKind::PushInteger(2, IntegerType::I64)),
                Instruction::synthetic(InstructionKind::Store(0)),
                Instruction::synthetic(InstructionKind::Halt),
            ],
        };

        let error = run(&program).unwrap_err();

        assert_eq!(
            error.kind(),
            VmErrorKind::SlotAlreadyInitialized { slot: 0 }
        );
        assert_eq!(error.instruction_index(), 3);
    }

    #[test]
    fn reports_missing_instruction_without_panicking() {
        let program = BytecodeProgram {
            array_heap_limit: crate::ir::DEFAULT_ARRAY_HEAP_LIMIT,
            string_heap_limit: crate::ir::DEFAULT_STRING_HEAP_LIMIT,
            type_definitions: Vec::new(),
            functions: Vec::new(),
            slots: Vec::new(),
            instructions: Vec::new(),
        };

        let error = run(&program).unwrap_err();

        assert_eq!(error.kind(), VmErrorKind::InstructionOutOfBounds);
        assert_eq!(error.instruction_index(), 0);
    }

    #[test]
    fn executes_else_and_skips_if_without_else() {
        let program = compile_to_bytecode(
            "if false { print(1); } else { print(2); }
             if false { print(3); }
             print(4);",
        )
        .unwrap();

        assert_eq!(run(&program).unwrap(), "2\n4\n");
    }

    #[test]
    fn executes_while_and_rechecks_its_condition() {
        let program = compile_to_bytecode(
            "mut count: i64 = 0;
             while count < 3 {
                 print(count);
                 count = count + 1;
             }
             print(count);",
        )
        .unwrap();

        assert_eq!(run(&program).unwrap(), "0\n1\n2\n3\n");
    }

    #[test]
    fn executes_break_and_continue() {
        let program = compile_to_bytecode(
            "mut value: i64 = 0;
             mut sum: i64 = 0;
             while value < 10 {
                 value = value + 1;
                 if value < 3 { continue; }
                 if value > 5 { break; }
                 sum = sum + value;
             }
             print(sum);
             print(value);",
        )
        .unwrap();

        assert_eq!(run(&program).unwrap(), "12\n6\n");
    }

    #[test]
    fn break_targets_only_the_innermost_loop() {
        let program = compile_to_bytecode(
            "mut outer: i64 = 0;
             mut hits: i64 = 0;
             while outer < 2 {
                 mut inner: i64 = 0;
                 while inner < 3 {
                     inner = inner + 1;
                     if inner == 2 { break; }
                     hits = hits + 1;
                 }
                 outer = outer + 1;
             }
             print(hits);",
        )
        .unwrap();

        assert_eq!(run(&program).unwrap(), "2\n");
    }

    #[test]
    fn constant_counts_instructions_across_calls_and_returns() {
        let program = compile_to_bytecode(
            "fn start() -> i64 { return outer(); }
             fn outer() -> i64 { return leaf(); }
             fn leaf() -> i64 { return 42; }",
        )
        .unwrap();
        // Call を 2 回、整数の読み込みを 1 回、Return を 3 回実行します。
        let (value, steps) = super::evaluate_constant_with_limit(&program, 6).unwrap();
        assert_eq!(steps, 6);
        assert!(matches!(value, Value::Integer(42, IntegerType::I64)));
        let sites = [
            program.functions[0].instructions[0].origin,
            program.functions[1].instructions[0].origin,
        ];
        for (limit, function, pc) in [(0, 0, 0), (2, 2, 0), (3, 2, 1), (4, 1, 1), (5, 0, 1)] {
            let error = super::evaluate_constant_with_limit(&program, limit).unwrap_err();
            assert_eq!(error.steps, limit);
            assert_eq!(error.function_id, function);
            assert_eq!(error.source_function_id, function);
            assert_eq!(error.instruction_index, pc);
            assert_eq!(error.call_sites, &sites[..function]);
            assert!(error.cause.is_none());
        }
    }

    #[test]
    fn constant_keeps_fault_and_call_sites_on_the_last_allowed_instruction() {
        let program = compile_to_bytecode(
            "fn start() -> i64 { return outer(); }
             fn outer() -> i64 { return leaf(); }
             fn leaf() -> i64 { return 1 / 0; }",
        )
        .unwrap();
        let error = super::evaluate_constant_with_limit(&program, 5).unwrap_err();
        assert_eq!(error.steps, 5);
        assert_eq!(error.function_id, 2);
        assert_eq!(error.instruction_index, 2);
        assert_eq!(
            error.call_sites,
            [
                program.functions[0].instructions[0].origin,
                program.functions[1].instructions[0].origin,
            ]
        );
        let fault = error.cause.unwrap();
        assert_eq!(fault.kind(), VmErrorKind::DivisionByZero);
        assert_eq!(fault, super::evaluate_constant(&program).unwrap_err());
    }

    #[test]
    fn constant_uses_the_selected_initializer_and_reports_source_calls() {
        let program = compile_to_bytecode(
            "fn first() -> i64 { return 7; }
             fn second() -> i64 { return choose(true); }
             fn choose(flag: bool) -> i64 { return if flag { 1 / 0 } else { 1 }; }",
        )
        .unwrap();
        let (value, steps) = super::evaluate_constant_at(&program, 0, 2).unwrap();
        assert!(matches!(value, Value::Integer(7, IntegerType::I64)));
        assert_eq!(steps, 2);
        let error = super::evaluate_constant_at(&program, 1, 100).unwrap_err();
        assert_eq!(error.source_function_id, 2);
        let function = &program.functions[error.function_id];
        assert!(function.lowering.is_some());
        assert!(matches!(
            function.instructions[error.instruction_index].kind,
            InstructionKind::Divide(_)
        ));
        assert_eq!(
            error.call_sites,
            [program.functions[1].instructions[1].origin]
        );
        assert_eq!(error.cause.unwrap().kind(), VmErrorKind::DivisionByZero);
    }

    #[test]
    fn constant_concat_counts_utf8_across_calls_even_after_release() {
        let mut program = compile_to_bytecode(
            r#"fn unused() -> i64 { return 0; }
               fn start() -> i64 { return size() + size(); }
               fn size() -> i64 {
                   return if true { byte_len(concat("桜", "!")) } else { 0 };
               }
               print(start());"#,
        )
        .unwrap();
        // 呼び出しごとに 4 バイトを作って解放するので、同時に使うのは 4 バイトです。
        program.string_heap_limit = 4;
        let (value, steps) =
            super::evaluate_constant_with_limits(&program, 1, 1_000, 8, 0).unwrap();
        assert!(matches!(value, Value::Integer(8, IntegerType::I64)));
        assert_eq!(
            super::evaluate_constant_at(&program, 1, steps).unwrap().1,
            steps
        );
        let error = super::evaluate_constant_with_limits(&program, 1, steps, 7, 0).unwrap_err();
        assert!(error.string_concat_limit);
        assert!(!error.string_result_limit && !error.array_update_limit && error.cause.is_none());
        assert_eq!(error.source_function_id, 2);
        assert_eq!(error.call_sites.len(), 1);
        let helper = &program.functions[error.function_id];
        assert!(helper.lowering.is_some());
        assert!(matches!(
            helper.instructions[error.instruction_index].kind,
            InstructionKind::StringConcat
        ));

        let stopped =
            super::evaluate_constant_with_limits(&program, 1, error.steps, 7, 0).unwrap_err();
        assert_eq!(stopped.instruction_index, error.instruction_index);
        assert_eq!(stopped.function_id, error.function_id);
        assert!(!stopped.string_concat_limit && stopped.cause.is_none());
        assert_eq!(run(&program).unwrap(), "8\n");

        program.string_heap_limit = 3;
        let heap = super::evaluate_constant_with_limits(&program, 1, steps, 8, 0).unwrap_err();
        assert!(!heap.string_concat_limit && !heap.string_result_limit);
        assert_eq!(
            heap.cause.unwrap().kind(),
            VmErrorKind::AllocationLimitExceeded
        );
    }

    #[test]
    fn constant_concat_in_an_initializer_keeps_the_earlier_limits() {
        let program = compile_to_bytecode(
            r#"fn start() -> i64 {
                   return inc(byte_len(concat("a", "b"))) +
                       if true { byte_len(concat("c", "d")) } else { 0 };
               }
               fn inc(n: i64) -> i64 { return n + 1; }"#,
        )
        .unwrap();
        let (value, steps) =
            super::evaluate_constant_with_limits(&program, 0, 1_000, 0, 0).unwrap();
        assert!(matches!(value, Value::Integer(5, IntegerType::I64)));
        assert_eq!(
            super::evaluate_constant_with_limit(&program, steps)
                .unwrap()
                .1,
            steps
        );
    }

    #[test]
    fn constant_result_counts_each_copy_of_a_shared_row_before_freezing() {
        let program = compile_to_bytecode(
            r#"type Report { rows: [[string; 2]; 2], note: string }
               fn start() -> Report {
                   words: [string; 2] = pair("桜");
                   return Report { rows: [words, words], note: "ok" };
               }
               fn pair(word: string) -> [string; 2] { return [word, word]; }"#,
        )
        .unwrap();
        // 最後の結果に「桜」が 4 個と「ok」が 1 個あり、3 × 4 + 2 バイトです。
        let (value, steps) =
            super::evaluate_constant_with_limits(&program, 0, 1_000, 0, 14).unwrap();
        assert!(matches!(value, Value::Aggregate { .. }));
        let error = super::evaluate_constant_with_limits(&program, 0, steps, 0, 13).unwrap_err();
        assert!(error.string_result_limit);
        assert!(!error.string_concat_limit && !error.array_update_limit && error.cause.is_none());
        assert_eq!(error.steps, steps - 1);
        assert_eq!(error.function_id, 0);
        assert!(error.call_sites.is_empty());
        assert!(matches!(
            program.functions[0].instructions[error.instruction_index].kind,
            InstructionKind::Return { has_value: true }
        ));
    }

    #[test]
    fn only_limited_evaluation_stops_a_long_loop() {
        let program = compile_to_bytecode(
            "fn start() -> i64 { return count(); }
             fn count() -> i64 {
                 mut i: i64 = 0;
                 while i < 20000 { i = i + 1; }
                 return i;
             }
             print(start());",
        )
        .unwrap();
        let error = super::evaluate_constant_with_limit(&program, 100_000).unwrap_err();
        assert_eq!(error.steps, 100_000);
        assert_eq!(error.function_id, 1);
        assert_eq!(
            error.call_sites,
            [program.functions[0].instructions[0].origin]
        );
        assert!(error.cause.is_none());
        assert!(matches!(
            super::evaluate_constant(&program).unwrap(),
            Value::Integer(20_000, IntegerType::I64)
        ));
        assert_eq!(run(&program).unwrap(), "20000\n");
    }

    #[test]
    fn executes_function_directly() {
        let program = crate::compile_to_bytecode(
            r#"
            fn add(lhs: f64, rhs: f64) -> f64 {
                return lhs + rhs;
            }
            "#,
        )
        .unwrap();

        let function_id = program
            .functions
            .iter()
            .position(|function| function.name == "add")
            .unwrap();

        let (value, output) = execute_function(
            &program,
            function_id,
            vec![Value::F64(1.25), Value::F64(2.5)],
            None,
        )
        .unwrap();

        match value {
            Some(Value::F64(value)) => assert_eq!(value, 3.75),
            other => panic!("expected f64 return value, found {other:?}"),
        }

        assert_eq!(output, "");
    }

    #[test]
    fn frame_allocation_failure_keeps_call_site_and_balances_depth() {
        for (source, site, after, limit, prior) in [
            (
                r#"fn leaf()->void {print("body");} print("before"); leaf(); print("after");"#,
                "leaf();",
                0,
                1,
                "before\n",
            ),
            (
                r#"print("before"); values:[string]=array_copy(["a"]); print(values);"#,
                "array_copy([\"a\"])",
                0,
                1,
                "before\n",
            ),
            (
                r#"fn leaf()->void {print("body");} fn outer()->void {print("inside");leaf();} print("before");outer();print("after");"#,
                "leaf();",
                1,
                2,
                "before\ninside\n",
            ),
        ] {
            let p = crate::compile_to_bytecode(source).unwrap();
            let mut output = crate::runtime::output::Capture::default();
            let mut stdin = crate::runtime::input::unconfigured();
            let arguments = crate::runtime::arguments::Arguments::unconfigured();
            let mut input = super::ExecutionInput {
                steps: (),
                trace: None,
                #[cfg(feature = "sqlite")]
                database: None,
                calls: Some(crate::runtime::call::Stack::new(
                    std::num::NonZeroU32::new(limit).unwrap(),
                )),
                fail_frame_after: Some(after),
                stdin: &mut stdin,
                files: &mut crate::runtime::files::unconfigured(),
                ffi: None,
                clock: Default::default(),
                tasks: Default::default(),
                network: None,
                processes: None,
                arguments: &arguments,
            };
            let mut strings = super::StringHeap::new(p.string_heap_limit);
            let mut arrays = super::ArrayHeap::new(p.array_heap_limit);
            let e = super::execute_frame(
                &p,
                super::Frame::Entry,
                vec![],
                &mut output,
                &mut strings,
                &mut arrays,
                &mut input,
            )
            .unwrap_err();
            assert_eq!(e.kind(), VmErrorKind::AllocationFailed);
            assert_eq!(output.0, prior);
            let instructions = e
                .function_id()
                .map(|id| &p.functions[id].instructions)
                .unwrap_or(&p.instructions);
            let crate::bytecode::InstructionOrigin::Source { span, .. } =
                instructions[e.instruction_index()].origin
            else {
                panic!()
            };
            assert_eq!(&source[span.start()..span.end()], site);
            input.fail_frame_after = None;
            super::execute_frame(
                &p,
                super::Frame::Entry,
                vec![],
                &mut output,
                &mut strings,
                &mut arrays,
                &mut input,
            )
            .unwrap();
            assert!(output.0.starts_with(&format!("{prior}{prior}")));
            arrays.assert_empty();
        }
    }

    #[test]
    fn forced_array_allocation_failure_has_source_origin_and_prior_output() {
        let source = r#"print("before");a:[i64]=array_copy([1]);"#;
        let p = crate::compile_to_bytecode(source).unwrap();
        let mut heap = super::StringHeap::new(p.string_heap_limit);
        let mut arrays = super::ArrayHeap::new(p.array_heap_limit);
        arrays.fail_next_allocation();
        let mut output = crate::runtime::output::Capture::default();
        let e = super::execute_frame(
            &p,
            super::Frame::Entry,
            vec![],
            &mut output,
            &mut heap,
            &mut arrays,
            &mut crate::vm::ExecutionInput {
                steps: (),
                trace: None,
                #[cfg(feature = "sqlite")]
                database: None,
                calls: None,
                #[cfg(test)]
                fail_frame_after: None,
                stdin: &mut crate::runtime::input::unconfigured(),
                files: &mut crate::runtime::files::unconfigured(),
                ffi: None,
                clock: Default::default(),
                tasks: Default::default(),
                network: None,
                processes: None,
                arguments: &crate::runtime::arguments::Arguments::unconfigured(),
            },
        )
        .unwrap_err();
        assert_eq!(e.kind(), VmErrorKind::AllocationFailed);
        assert_eq!(output.0, "before\n");
        let instruction =
            &p.functions[e.function_id().unwrap()].instructions[e.instruction_index()];
        let crate::bytecode::InstructionOrigin::Source { span, .. } = instruction.origin else {
            panic!()
        };
        assert_eq!(&source[span.start()..span.end()], "array_copy([1])");
        arrays.assert_empty();
    }
}
