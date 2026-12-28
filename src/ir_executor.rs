//! 完成済みのCerune IRを直接実行します。命令列や別のIRへ変換しません。
use crate::runtime::arguments::{self, Arguments};
use crate::runtime::array_heap::{ArrayError, ArrayHeap};
use crate::runtime::call;
use crate::runtime::files;
use crate::runtime::input::{self, Source};
use crate::runtime::output::{self, Capture, Sink};
use crate::runtime::process::{self, access as process_access};
use crate::runtime::trace::{Event, Site, Trace};
use crate::runtime::value::{self, write_quoted};
use crate::{
    ir::{self, Expr, ExprKind as E, Statement, StatementKind as S},
    runtime::{
        FailureCode, RuntimeFailure,
        numeric::{self, Number},
        string_heap::{HeapError, StringHeap},
    },
    source::Span,
    types::IntegerType,
};
use std::collections::HashMap;
use std::num::NonZeroU32;
use value::Value;

/// IR上の要素と、その由来となるソース位置です。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub node_id: ir::NodeId,
    pub span: Span,
}
/// 言語の異常停止と、不正なIRによる内部問題を区別します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    CallDepth(Box<call::Failure>),
    Arguments(Box<arguments::Failure>),
    Files(Box<files::Failure>),
    Input(Box<input::Failure>),
    DatabaseUnconfigured,
    Output(Box<output::Failure>),
    Runtime(FailureCode),
    InvalidIr(&'static str),
}
#[derive(Clone, PartialEq, Eq)]
pub struct ExecutionError {
    kind: ErrorKind,
    origin: Option<Origin>,
    output: String,
}

// Callers can read prior output explicitly via output(). Keep it out of logs.
impl std::fmt::Debug for ExecutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecutionError")
            .field("kind", &self.kind)
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl ExecutionError {
    fn trace_stop(&self) -> Option<Event> {
        use crate::runtime::trace::HostFailure;
        let origin = self.origin?;
        let (node_id, span) = (origin.node_id, origin.span);
        let failure = match &self.kind {
            ErrorKind::Files(f) => HostFailure::File(f.details.operation, f.code),
            ErrorKind::Input(f) => HostFailure::Input(f.code),
            ErrorKind::Output(f) => HostFailure::Output(f.operation),
            ErrorKind::Arguments(f) => HostFailure::Argument(f.code, f.index.is_some()),
            ErrorKind::CallDepth(_) => HostFailure::Depth,
            ErrorKind::DatabaseUnconfigured => HostFailure::Database,
            ErrorKind::Runtime(_) => return self.runtime_failure().map(Event::Stop),
            _ => return None,
        };
        Some(failure.at(node_id, span))
    }

    pub fn call_failure(&self) -> Option<&call::Failure> {
        match &self.kind {
            ErrorKind::CallDepth(f) => Some(f),
            _ => None,
        }
    }
    pub fn kind(&self) -> &ErrorKind {
        &self.kind
    }
    pub const fn origin(&self) -> Option<Origin> {
        self.origin
    }
    /// 停止前の標準出力を返します。デバッグ表示では本文を省きます。
    pub fn output(&self) -> &str {
        &self.output
    }
    pub fn runtime_failure(&self) -> Option<RuntimeFailure> {
        match (&self.kind, self.origin) {
            (ErrorKind::Runtime(code), Some(origin)) => Some(RuntimeFailure {
                code: *code,
                node_id: origin.node_id,
                span: origin.span,
            }),
            _ => None,
        }
    }
    pub fn diagnostic(&self) -> crate::diagnostic::Diagnostic {
        let message = match &self.kind {
            ErrorKind::CallDepth(failure) => failure.to_string(),
            ErrorKind::Arguments(failure) => failure.to_string(),
            ErrorKind::Files(failure) => failure.to_string(),
            ErrorKind::DatabaseUnconfigured => {
                "db.run requires an explicit database connection".into()
            }
            ErrorKind::Input(failure) => failure.to_string(),
            ErrorKind::Output(failure) => failure.to_string(),
            ErrorKind::Runtime(code) => format!("runtime error: {}", code.name()),
            ErrorKind::InvalidIr(reason) => format!("invalid Cerune IR: {reason}"),
        };
        match self.origin {
            Some(origin) => crate::diagnostic::Diagnostic::new(message, origin.span),
            None => crate::diagnostic::Diagnostic::without_span(message),
        }
    }
}
impl std::fmt::Display for ExecutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.diagnostic().message())
    }
}
impl std::error::Error for ExecutionError {}
#[derive(Debug)]
struct Fault {
    kind: ErrorKind,
    origin: Option<Origin>,
}
type Result<T> = std::result::Result<T, Fault>;
impl From<value::Error> for Fault {
    fn from(error: value::Error) -> Self {
        match error {
            value::Error::Invalid(reason) => Self::invalid(reason),
            value::Error::Runtime(code) => Self::failure(code),
        }
    }
}
impl Fault {
    fn invalid(reason: &'static str) -> Self {
        Self {
            kind: ErrorKind::InvalidIr(reason),
            origin: None,
        }
    }
    fn failure(code: FailureCode) -> Self {
        Self {
            kind: ErrorKind::Runtime(code),
            origin: None,
        }
    }
    fn at(mut self, node_id: ir::NodeId, span: Span) -> Self {
        // 既に失敗した子の式・関数の出自は上書きしません。
        if self.origin.is_none() {
            self.origin = Some(Origin { node_id, span });
        }
        self
    }
}
fn array_error(e: ArrayError) -> Fault {
    value::array_error(e).into()
}
fn heap_error(e: HeapError) -> Fault {
    value::heap_error(e).into()
}
struct Binding {
    value: Value,
    mutable: bool,
    initializer: Option<ir::NodeId>,
}
type Frame = HashMap<ir::BindingId, Binding>;
#[cfg(feature = "sqlite")]
mod database;
mod machine;
#[cfg(feature = "sqlite")]
pub use database::run_with_database;
struct Executor<'a, 'o> {
    #[cfg(feature = "sqlite")]
    database: Option<crate::runtime::db::language_values::Connection<'o>>,
    calls: Option<call::Stack>,
    program: &'a ir::Program,
    output: &'o mut dyn Sink,
    input: &'o mut dyn Source,
    files: &'o mut dyn files::Access,
    ffi: Option<&'o mut crate::runtime::ffi::Registry>,
    network: Option<&'o mut crate::runtime::net::Network>,
    processes: Option<process_access::Connection<'o, Value>>,
    program_arguments: &'o Arguments,
    heap: StringHeap,
    arrays: ArrayHeap<Value>,
    clock: crate::runtime::clock::Clock,
    tasks: crate::runtime::task::language::Tasks<Value>,
}

/// 共通フロントエンドが構築したIRを、新しい実行状態で直接実行します。
/// IRは変更しません。失敗時にも、それまでの出力と元の式の位置を保持します。
pub fn run(program: &ir::Program) -> std::result::Result<String, ExecutionError> {
    run_sink(program, &mut Capture::default())
}

/// runと同じ条件で一度だけ実行し、成功・停止のどちらでも読み取り専用の記録を返します。
///
/// ```
/// use cerune_lang::{compile_to_ir, ir_executor, runtime::trace::Event};
/// let program = compile_to_ir("fn twice(n:i64)->i64 { return n + n; } print(twice(3));").unwrap();
/// let (result, trace) = ir_executor::run_with_trace(&program, 2);
/// assert_eq!(result.unwrap(), "6\n");
/// assert!(matches!(trace.events(), [Event::Call { .. }, Event::Return { .. }]));
/// assert_eq!(trace.incomplete(), None);
/// ```
pub fn run_with_trace(
    program: &ir::Program,
    max_events: usize,
) -> (std::result::Result<String, ExecutionError>, Trace) {
    let mut trace = Trace::new(max_events);
    let result = executor_for_resources(
        program,
        &mut Capture::default(),
        &mut input::unconfigured(),
        &Arguments::unconfigured(),
        &mut files::unconfigured(),
        None,
        None,
    )
    .run(Some(&mut trace));
    (result, trace)
}

/// ソース関数の同時呼出し数を明示した上限で検査します。既定値は選びません。
/// 物理stack・memory消費を制限するAPIではありません。
pub fn run_with_call_limit(
    program: &ir::Program,
    limit: NonZeroU32,
) -> std::result::Result<String, ExecutionError> {
    run_connections_with_limit(
        program,
        &mut Capture::default(),
        &mut input::unconfigured(),
        &Arguments::unconfigured(),
        Some(limit),
    )
}

/// 実行中に接続先へ出力します。失敗時のoutput()は空で、受理済みの出力は接続先に残ります。
/// ソースのflush命令を実行します。終了時の自動flushは行わず、呼出し側がOutput::flushを使います。
pub fn run_with_output<W: std::io::Write>(
    program: &ir::Program,
    output: &mut output::Output<W>,
) -> std::result::Result<(), ExecutionError> {
    run_sink(program, output).map(|_| ())
}
fn run_sink(
    program: &ir::Program,
    output: &mut dyn Sink,
) -> std::result::Result<String, ExecutionError> {
    run_connections(
        program,
        output,
        &mut crate::runtime::input::unconfigured(),
        &Arguments::unconfigured(),
    )
}
pub fn run_with_io<R: std::io::Read, W: std::io::Write>(
    program: &ir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
) -> std::result::Result<(), ExecutionError> {
    run_connections(program, output, input, &Arguments::unconfigured()).map(|_| ())
}
/// 明示したファイル接続で実行します。標準出力は返却文字列に保持します。
pub fn run_with_files<B: files::Backend>(
    program: &ir::Program,
    files: &mut files::Files<B>,
) -> std::result::Result<String, ExecutionError> {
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
    program: &ir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    files: &mut files::Files<B>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), ExecutionError> {
    run_resources(program, output, input, arguments, files, Some(limit)).map(|_| ())
}

/// 子プロセス接続も含め、既存の入出力と同じ実行へ渡します。
pub fn run_with_io_files_processes_arguments_and_call_limit<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
    P: crate::runtime::process::Backend,
>(
    program: &ir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    files: &mut files::Files<B>,
    arguments: &Arguments,
    limit: NonZeroU32,
    processes: Option<(&mut crate::runtime::process::Processes<P>, usize)>,
) -> std::result::Result<(), ExecutionError> {
    run_connected(
        program,
        input,
        output,
        files,
        arguments,
        processes,
        RunOptions {
            call_depth_limit: limit,
            trace_event_limit: None,
        },
    )
    .0
}

pub use crate::runtime::RunOptions;

/// 接続を保ったまま一度実行し、要求された場合は停止時にもトレースを返します。
pub fn run_connected<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
    P: process::Backend,
>(
    program: &ir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    files: &mut files::Files<B>,
    arguments: &Arguments,
    processes: Option<(&mut process::Processes<P>, usize)>,
    options: RunOptions,
) -> (std::result::Result<(), ExecutionError>, Option<Trace>) {
    run_with_resources(
        program,
        input,
        output,
        crate::runtime::RunResources::new(files, arguments, processes),
        options,
    )
}

pub fn run_with_resources<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
    P: process::Backend,
>(
    program: &ir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    resources: crate::runtime::RunResources<'_, B, P>,
    options: RunOptions,
) -> (std::result::Result<(), ExecutionError>, Option<Trace>) {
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
    let mut trace = options.trace_event_limit.map(Trace::new);
    let processes =
        processes.map(|(access, available)| process_access::Connection { access, available });
    let mut executor = executor_for_resources(
        program,
        output,
        input,
        arguments,
        files,
        processes,
        Some(options.call_depth_limit),
    );
    #[cfg(feature = "sqlite")]
    {
        executor.database =
            database.map(
                |(db, last_report)| crate::runtime::db::language_values::Connection {
                    db,
                    last_report,
                },
            );
    }
    executor.clock = clock;
    executor.ffi = ffi;
    executor.network = network;
    let result = executor.run(trace.as_mut()).map(|_| ());
    (result, trace)
}

pub fn run_with_arguments(
    program: &ir::Program,
    arguments: &Arguments,
) -> std::result::Result<String, ExecutionError> {
    run_connections(
        program,
        &mut Capture::default(),
        &mut input::unconfigured(),
        arguments,
    )
}
/// 入出力・引数・ソース関数の呼出し深さを同じ実行に接続します。
pub fn run_with_io_arguments_and_call_limit<R: std::io::Read, W: std::io::Write>(
    program: &ir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), ExecutionError> {
    run_connections_with_limit(program, output, input, arguments, Some(limit)).map(|_| ())
}
pub fn run_with_io_and_arguments<R: std::io::Read, W: std::io::Write>(
    program: &ir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
) -> std::result::Result<(), ExecutionError> {
    run_connections(program, output, input, arguments).map(|_| ())
}
fn run_connections(
    program: &ir::Program,
    output: &mut dyn Sink,
    input: &mut dyn Source,
    program_arguments: &Arguments,
) -> std::result::Result<String, ExecutionError> {
    run_connections_with_limit(program, output, input, program_arguments, None)
}
fn run_connections_with_limit(
    program: &ir::Program,
    output: &mut dyn Sink,
    input: &mut dyn Source,
    program_arguments: &Arguments,
    limit: Option<NonZeroU32>,
) -> std::result::Result<String, ExecutionError> {
    run_resources(
        program,
        output,
        input,
        program_arguments,
        &mut files::unconfigured(),
        limit,
    )
}
fn run_resources(
    program: &ir::Program,
    output: &mut dyn Sink,
    input: &mut dyn Source,
    program_arguments: &Arguments,
    files: &mut dyn files::Access,
    limit: Option<NonZeroU32>,
) -> std::result::Result<String, ExecutionError> {
    executor_for_resources(
        program,
        output,
        input,
        program_arguments,
        files,
        None,
        limit,
    )
    .run(None)
}
fn executor_for_resources<'a, 'o>(
    program: &'a ir::Program,
    output: &'o mut dyn Sink,
    input: &'o mut dyn Source,
    program_arguments: &'o Arguments,
    files: &'o mut dyn files::Access,
    processes: Option<process_access::Connection<'o, Value>>,
    limit: Option<NonZeroU32>,
) -> Executor<'a, 'o> {
    Executor {
        #[cfg(feature = "sqlite")]
        database: None,
        calls: limit.map(call::Stack::new),
        program,
        output,
        input,
        program_arguments,
        files,
        ffi: None,
        network: None,
        processes,
        heap: StringHeap::new(program.string_heap_limit),
        clock: Default::default(),
        tasks: Default::default(),
        arrays: ArrayHeap::new(program.array_heap_limit),
    }
}
pub(crate) fn execute_function(
    program: &ir::Program,
    id: ir::FunctionId,
    args: Vec<Value>,
    limit: Option<NonZeroU32>,
) -> std::result::Result<(Option<Value>, String), ExecutionError> {
    let mut output = Capture::default();
    let mut input = input::unconfigured();
    let arguments = Arguments::unconfigured();
    let mut files = files::unconfigured();
    let mut executor = executor_for_resources(
        program,
        &mut output,
        &mut input,
        &arguments,
        &mut files,
        None,
        limit,
    );
    let result = machine::invoke(&mut executor, id, args);
    executor.finish(result, None)
}

impl Executor<'_, '_> {
    fn run(
        &mut self,
        mut trace: Option<&mut Trace>,
    ) -> std::result::Result<String, ExecutionError> {
        let result = machine::execute(self, trace.as_deref_mut());
        self.finish(result, trace).map(|(_, output)| output)
    }

    fn finish<T>(
        &mut self,
        result: Result<T>,
        mut trace: Option<&mut Trace>,
    ) -> std::result::Result<(T, String), ExecutionError> {
        self.tasks.shutdown(
            &mut self.arrays,
            self.network.as_deref_mut(),
            trace.as_deref_mut(),
        );
        let output = self.output.take_captured();
        match result {
            Ok(value) => {
                #[cfg(test)]
                {
                    self.heap.assert_empty();
                    self.arrays.assert_empty();
                }
                Ok((value, output))
            }
            Err(error) => {
                let error = ExecutionError {
                    kind: error.kind,
                    origin: error.origin,
                    output,
                };
                if let Some(trace) = trace
                    && let Some(stop) = error.trace_stop()
                {
                    trace.record(stop);
                }
                Err(error)
            }
        }
    }
    fn apply_statement(
        &mut self,
        s: &Statement,
        frame: &mut Frame,
        values: &mut impl Iterator<Item = Value>,
    ) -> Result<()> {
        match &s.kind {
            S::Binding {
                id, mutable, ty, ..
            } => {
                let value = operand(values)?;
                value.check(ty)?;
                if frame.get(id).is_some_and(|b| b.initializer != Some(s.id)) {
                    return Err(Fault::invalid("duplicate binding"));
                }
                if !frame.contains_key(id) {
                    frame
                        .try_reserve(1)
                        .map_err(|_| Fault::failure(FailureCode::AllocationFailed))?;
                }
                frame.insert(
                    *id,
                    Binding {
                        value,
                        mutable: *mutable,
                        initializer: Some(s.id),
                    },
                );
            }

            S::FileWriteNew { .. } => {
                let name = operand(values)?.string()?;
                let text = operand(values)?.string()?;
                let limit = operand(values)?.integer(IntegerType::I64)? as i64;
                self.files
                    .write_value(
                        &name.borrow_text(),
                        &text.borrow_text(),
                        limit,
                        files::Origin {
                            node_id: s.id,
                            span: s.span,
                        },
                    )
                    .map_err(|f| Fault {
                        kind: ErrorKind::Files(Box::new(f)),
                        origin: None,
                    })?;
            }
            S::FileWriteBytesNew { .. } => {
                let name = operand(values)?.string()?;
                let bytes = operand(values)?;
                let limit = operand(values)?.integer(IntegerType::I64)? as i64;
                files::write_array(
                    self.files,
                    &name.borrow_text(),
                    files::byte_storage(&bytes)
                        .ok_or_else(|| Fault::invalid("file write expects [u8]"))?,
                    limit,
                    files::Origin {
                        node_id: s.id,
                        span: s.span,
                    },
                )
                .map_err(|f| Fault {
                    kind: ErrorKind::Files(Box::new(f)),
                    origin: None,
                })?;
            }
            S::ArrayOpenSlot { .. } => {
                let Value::DynamicArray { storage, .. } = operand(values)? else {
                    return Err(Fault::invalid("array.open-slot of non-array"));
                };
                self.arrays.open_slot(&storage).map_err(array_error)?;
            }
            S::ArrayInitialize { .. } => {
                let Value::DynamicArray { element, storage } = operand(values)? else {
                    return Err(Fault::invalid("array initialize"));
                };
                let value = operand(values)?;
                value.check(&element)?;
                self.arrays
                    .initialize(&storage, value)
                    .map_err(array_error)?;
            }
            S::ArrayRetain { .. } | S::ArrayFree { .. } => {
                let Value::DynamicArray { storage, .. } = operand(values)? else {
                    return Err(Fault::invalid("array ownership"));
                };
                if matches!(s.kind, S::ArrayRetain { .. }) {
                    self.arrays.retain(&storage)
                } else {
                    self.arrays.free(&storage)
                }
                .map_err(array_error)?;
            }
            S::ArrayIndexCheck { .. } => {
                let length = operand(values)?.integer(IntegerType::I64)?;
                let index = operand(values)?.integer(IntegerType::I64)?;
                if index < 0 || index >= length {
                    return Err(Fault::failure(FailureCode::ArrayIndexOutOfBounds));
                }
            }
            S::ArrayRangeCheck { .. } => {
                let length = operand(values)?.integer(IntegerType::I64)?;
                let start = operand(values)?.integer(IntegerType::I64)?;
                let end = operand(values)?.integer(IntegerType::I64)?;
                if start < 0 || start > end || end > length {
                    return Err(Fault::failure(FailureCode::ArrayRangeOutOfBounds));
                }
            }
            S::StringManage { retain, .. } => {
                let value = operand(values)?.string()?;
                self.heap.manage(&value, *retain).map_err(heap_error)?;
            }
            S::Write { quoted, .. } => {
                let text = operand(values)?.text()?;
                let mut rendered = String::new();
                if *quoted {
                    write_quoted(&mut rendered, &text);
                } else {
                    rendered.push_str(&text);
                }
                self.output
                    .write(
                        &rendered,
                        Some(output::Origin {
                            node_id: s.id,
                            span: s.span,
                        }),
                    )
                    .map_err(|failure| Fault {
                        kind: ErrorKind::Output(Box::new(failure)),
                        origin: None,
                    })?;
            }
            S::Flush => {
                self.output
                    .flush(Some(output::Origin {
                        node_id: s.id,
                        span: s.span,
                    }))
                    .map_err(|failure| Fault {
                        kind: ErrorKind::Output(Box::new(failure)),
                        origin: None,
                    })?;
            }
            S::Print { .. } => {
                let mut text = operand(values)?.text()?;
                text.push('\n');
                self.output
                    .write(
                        &text,
                        Some(output::Origin {
                            node_id: s.id,
                            span: s.span,
                        }),
                    )
                    .map_err(|failure| Fault {
                        kind: ErrorKind::Output(Box::new(failure)),
                        origin: None,
                    })?;
            }
            _ => return Err(Fault::invalid("control statement reached value operation")),
        }
        Ok(())
    }
    fn apply_expr(
        &mut self,
        e: &Expr,
        caller: Option<Origin>,
        trace: Option<&mut Trace>,
        frame: &Frame,
        values: &mut impl Iterator<Item = Value>,
    ) -> Result<Value> {
        Ok(match &e.kind {
            E::ArrayCopy { .. }
            | E::BorrowedLength { .. }
            | E::ArrayRepeat { .. }
            | E::ArrayTryPush { .. }
            | E::ArrayAppend { .. } => {
                return Err(Fault::invalid("array copy must be lowered"));
            }
            E::ArrayReserve { element_width, .. } => {
                let Value::DynamicArray { element, storage } = operand(values)? else {
                    return Err(Fault::invalid("array reservation type"));
                };
                let n = u64::try_from(operand(values)?.integer(IntegerType::I64)?)
                    .map_err(|_| Fault::failure(FailureCode::ArrayLengthOutOfRange))?;
                Value::DynamicArray {
                    element,
                    storage: self
                        .arrays
                        .reserve(Some(&storage), n, *element_width)
                        .map_err(array_error)?,
                }
            }
            E::ArrayAllocate { element_width, .. } => {
                let ir::Type::DynamicArray { element } = &e.ty else {
                    return Err(Fault::invalid("array allocation type"));
                };
                let count = operand(values)?.integer(IntegerType::I64)?;
                let count = u64::try_from(count)
                    .map_err(|_| Fault::failure(FailureCode::ArrayLengthOutOfRange))?;
                let storage = self
                    .arrays
                    .allocate(count, *element_width)
                    .map_err(array_error)?;
                Value::DynamicArray {
                    element: *element.clone(),
                    storage,
                }
            }
            E::ArrayReleaseOwner { .. } => {
                let Value::DynamicArray { storage, .. } = operand(values)? else {
                    return Err(Fault::invalid("array release"));
                };
                Value::Bool(self.arrays.release_owner(&storage).map_err(array_error)?)
            }
            E::Boolean(v) => Value::Bool(*v),
            E::String(v) => Value::String(self.heap.literal(e.id.0, v)),
            E::Integer(v) => {
                let ir::Type::Integer(t) = e.ty else {
                    return Err(Fault::invalid("integer literal type"));
                };
                if !t.contains(*v) {
                    return Err(Fault::invalid("integer literal out of range"));
                }
                Value::Number(Number::Integer(*v, t))
            }
            E::Float { text } => Value::Number(match e.ty {
                ir::Type::F32 => Number::F32(
                    text.parse()
                        .map_err(|_| Fault::invalid("invalid f32 literal"))?,
                ),
                ir::Type::F64 => Number::F64(
                    text.parse()
                        .map_err(|_| Fault::invalid("invalid f64 literal"))?,
                ),
                _ => return Err(Fault::invalid("float literal type")),
            }),
            E::BorrowFixed { id, .. } => frame
                .get(id)
                .ok_or_else(|| Fault::invalid("unknown fixed array binding"))?
                .value
                .clone()
                .borrow_fixed()?,
            E::Variable { id, .. } => frame
                .get(id)
                .ok_or_else(|| Fault::invalid("read of unknown binding"))?
                .value
                .clone(),
            E::Constant { .. } => operand(values)?,
            E::MonotonicNs => {
                let o = caller.unwrap_or(Origin {
                    node_id: e.id,
                    span: e.span,
                });
                let ns = self
                    .clock
                    .read(
                        Site {
                            node: Some(o.node_id),
                            span: o.span,
                        },
                        trace,
                    )
                    .map_err(|err| Fault::failure(FailureCode::Clock(err)).at(o.node_id, o.span))?;
                Value::Number(Number::Integer(i128::from(ns), IntegerType::U64))
            }
            E::ArgumentCount => Value::Number(Number::Integer(
                self.program_arguments
                    .count_at(output::Origin {
                        node_id: e.id,
                        span: e.span,
                    })
                    .map_err(|failure| Fault {
                        kind: ErrorKind::Arguments(Box::new(failure)),
                        origin: None,
                    })? as i128,
                IntegerType::I64,
            )),
            E::ArgumentGet { .. } => {
                let index = operand(values)?.integer(IntegerType::I64)? as i64;
                Value::String(
                    self.program_arguments
                        .get_value(
                            &mut self.heap,
                            index,
                            output::Origin {
                                node_id: e.id,
                                span: e.span,
                            },
                        )
                        .map_err(|failure| Fault {
                            kind: ErrorKind::Arguments(Box::new(failure)),
                            origin: None,
                        })?,
                )
            }
            E::DatabaseRun { .. } => {
                let origin = caller.unwrap_or(Origin {
                    node_id: e.id,
                    span: e.span,
                });
                #[cfg(feature = "sqlite")]
                if let Some(connection) = &mut self.database {
                    return crate::runtime::db::language_values::execute(
                        connection,
                        &self.program.type_definitions,
                        (&mut self.heap, &mut self.arrays),
                        trace,
                        output::Origin {
                            node_id: origin.node_id,
                            span: origin.span,
                        },
                        operand(values)?,
                        &e.ty,
                    )
                    .map_err(|e| Fault::from(e).at(origin.node_id, origin.span));
                }
                return Err(Fault {
                    kind: ErrorKind::DatabaseUnconfigured,
                    origin: Some(origin),
                });
            }
            E::FfiCall {
                operation,
                arguments,
            } => {
                let ir::Type::Named(outcome_type) = e.ty else {
                    return Err(Fault::invalid("FFI outcome type"));
                };
                let args = arguments
                    .iter()
                    .map(|_| operand(values))
                    .collect::<Result<Vec<_>>>()?;
                let origin = self
                    .calls
                    .as_ref()
                    .and_then(call::Stack::current_call)
                    .unwrap_or(output::Origin {
                        node_id: e.id,
                        span: e.span,
                    });
                crate::runtime::ffi::dynamic::execute(
                    *operation,
                    &mut self.arrays,
                    self.ffi.as_deref_mut(),
                    trace,
                    &self.program.type_definitions,
                    outcome_type,
                    &args,
                    origin,
                )
                .map_err(|err| match err {
                    crate::runtime::ffi::dynamic::Error::Invalid => {
                        Fault::invalid("invalid FFI operation")
                    }
                    crate::runtime::ffi::dynamic::Error::Array(e) => array_error(e),
                })?
            }
            E::Task {
                operation,
                arguments,
            } => {
                let ir::Type::Named(outcome_type) = e.ty else {
                    return Err(Fault::invalid("task outcome type"));
                };
                let args = arguments
                    .iter()
                    .map(|_| operand(values))
                    .collect::<Result<Vec<_>>>()?;
                let origin = self
                    .calls
                    .as_ref()
                    .and_then(|calls| operation.action_origin(calls))
                    .unwrap_or(output::Origin {
                        node_id: e.id,
                        span: e.span,
                    });
                self.tasks
                    .execute(
                        self.processes.as_ref(),
                        self.network.as_deref_mut(),
                        trace,
                        &self.program.type_definitions,
                        outcome_type,
                        *operation,
                        &args,
                        &mut self.arrays,
                        origin,
                    )
                    .map_err(|err| {
                        crate::runtime::process::access::resource_error(err).map_or_else(
                            || Fault::invalid("invalid task operation"),
                            Fault::failure,
                        )
                    })?
            }
            E::Tcp {
                operation,
                arguments,
            } => {
                let ir::Type::Named(outcome_type) = e.ty else {
                    return Err(Fault::invalid("TCP outcome type"));
                };
                let args = arguments
                    .iter()
                    .map(|_| operand(values))
                    .collect::<Result<Vec<_>>>()?;
                let origin = self
                    .calls
                    .as_ref()
                    .and_then(call::Stack::current_call)
                    .unwrap_or(output::Origin {
                        node_id: e.id,
                        span: e.span,
                    });
                crate::runtime::net::language::execute(
                    self.network.as_deref_mut(),
                    trace,
                    &self.program.type_definitions,
                    outcome_type,
                    *operation,
                    &args,
                    &mut self.arrays,
                    origin,
                )
                .map_err(|err| match err {
                    crate::runtime::net::language::Error::Invalid => {
                        Fault::invalid("invalid TCP operation")
                    }
                    crate::runtime::net::language::Error::Array(e) => array_error(e),
                })?
            }
            E::ProcessRun { request } => {
                let ir::Type::Named(request_type) = request.ty else {
                    return Err(Fault::invalid("process request type"));
                };
                let ir::Type::Named(outcome_type) = e.ty else {
                    return Err(Fault::invalid("process outcome type"));
                };
                let request = operand(values)?;
                process_access::execute(
                    &mut self.processes,
                    process_access::Call {
                        definitions: &self.program.type_definitions,
                        request_type,
                        outcome_type,
                        request: &request,
                        heap: &mut self.arrays,
                        available: 0,
                        origin: process::Origin {
                            node_id: e.id,
                            span: e.span,
                        },
                    },
                )
                .map_err(|e| {
                    process_access::resource_error(e).map_or_else(
                        || Fault::invalid("invalid process operation"),
                        Fault::failure,
                    )
                })?
            }
            E::FileReadText { .. } => {
                let name = operand(values)?.string()?;
                let limit = operand(values)?.integer(IntegerType::I64)? as i64;
                let value = self
                    .files
                    .read_value(
                        &mut self.heap,
                        &name.borrow_text(),
                        limit,
                        files::Origin {
                            node_id: e.id,
                            span: e.span,
                        },
                    )
                    .map_err(|f| Fault {
                        kind: ErrorKind::Files(Box::new(f)),
                        origin: None,
                    })?;
                Value::String(value)
            }
            E::FileReadBytes { .. } => {
                let name = operand(values)?.string()?;
                let limit = operand(values)?.integer(IntegerType::I64)? as i64;
                files::read_array(
                    self.files,
                    &mut self.arrays,
                    &name.borrow_text(),
                    limit,
                    files::Origin {
                        node_id: e.id,
                        span: e.span,
                    },
                )
                .map_err(|f| Fault {
                    kind: ErrorKind::Files(Box::new(f)),
                    origin: None,
                })?
            }
            E::ReadLine { .. } => {
                let limit = operand(values)?.integer(IntegerType::I64)? as i64;
                Value::String(
                    self.input
                        .read_value(
                            &mut self.heap,
                            limit,
                            input::Origin {
                                node_id: e.id,
                                span: e.span,
                            },
                        )
                        .map_err(|failure| Fault {
                            kind: ErrorKind::Input(Box::new(failure)),
                            origin: None,
                        })?,
                )
            }
            E::StringConcat { .. } => {
                let left = operand(values)?.string()?;
                let right = operand(values)?.string()?;
                Value::String(self.heap.concat(&left, &right).map_err(heap_error)?)
            }
            E::StringByteAt { .. } => {
                let value = operand(values)?.string()?;
                let index = operand(values)?.integer(IntegerType::I64)?;
                let byte = value.byte_at(index);
                Value::Number(Number::Integer(byte, IntegerType::I64))
            }
            E::StringByteLength { .. } => {
                let value = operand(values)?.string()?;
                Value::Number(Number::Integer(value.len() as i128, IntegerType::I64))
            }
            E::StringFromUtf8Bytes { .. } => {
                let arr = operand(values)?;
                let start = operand(values)?.integer(IntegerType::I64)? as i64;
                let end = operand(values)?.integer(IntegerType::I64)? as i64;
                let result = self
                    .heap
                    .decode_utf8(&arr, start, end)
                    .ok_or_else(|| Fault::invalid("invalid UTF-8 byte range"))?;
                Value::String(result.map_err(heap_error)?)
            }
            E::ArrayCapacity { .. } => {
                let Value::DynamicArray { storage, .. } = operand(values)? else {
                    return Err(Fault::invalid("array.capacity of non-dynamic array"));
                };
                Value::Number(Number::Integer(
                    storage.capacity() as i128,
                    IntegerType::I64,
                ))
            }
            E::ArrayLength { .. } => {
                let len = match operand(values)? {
                    Value::Array { values, .. } | Value::BorrowedFixed { values, .. } => {
                        values.len()
                    }
                    Value::DynamicArray { storage, .. } => storage.len(),
                    _ => return Err(Fault::invalid("array_len of non-array")),
                };
                Value::Number(Number::Integer(len as i128, IntegerType::I64))
            }
            E::ConvertInteger { from, to, .. } => {
                let v = operand(values)?.integer(*from)?;
                if !to.contains(v) {
                    return Err(Fault::failure(FailureCode::IntegerConversionOutOfRange));
                }
                Value::Number(Number::Integer(v, *to))
            }
            E::ConvertNumeric {
                value,
                from,
                to,
                mode,
                ..
            } => {
                if value::numeric_type(&value.ty) != Some(*from) {
                    return Err(Fault::invalid("conversion source type"));
                }
                let v = operand(values)?.number()?;
                Value::Number(
                    numeric::convert_with_mode(v, *from, *to, *mode)
                        .map_err(value::numeric_error)?,
                )
            }
            E::Logical { op, .. } => {
                let left = operand(values)?.boolean()?;
                Value::Bool(match op {
                    ir::LogicalOp::And => left && operand(values)?.boolean()?,
                    ir::LogicalOp::Or => left || operand(values)?.boolean()?,
                })
            }
            E::Unary { op, .. } => {
                let value = operand(values)?;
                value::unary(*op, value)?
            }
            E::Binary { op, .. } => {
                let left = operand(values)?;
                let right = operand(values)?;
                value::binary(*op, left, right)?
            }
            E::Array(elements) => {
                let ir::Type::Array { element, length } = &e.ty else {
                    return Err(Fault::invalid("array literal type"));
                };
                if *length != elements.len() {
                    return Err(Fault::invalid("array literal length"));
                }
                let mut items = Vec::new();
                items
                    .try_reserve(elements.len())
                    .map_err(|_| Fault::failure(FailureCode::AllocationFailed))?;
                for _ in elements {
                    let v = operand(values)?;
                    v.check(element)?;
                    items.push(v);
                }
                Value::Array {
                    element: *element.clone(),
                    values: items.into(),
                }
            }
            E::Index { .. } => {
                let base = operand(values)?;
                let index = operand(values)?.integer(IntegerType::I64)?;
                match base {
                    Value::Array { values, .. } | Value::BorrowedFixed { values, .. } => {
                        values[checked_index(index, values.len())?].clone()
                    }
                    Value::DynamicArray { storage, .. } => storage
                        .get(checked_index(index, storage.len())?)
                        .map_err(array_error)?,
                    _ => return Err(Fault::invalid("index of non-array")),
                }
            }
            E::Construct {
                type_id,
                base,
                fields,
                ..
            } => {
                let def = self
                    .program
                    .type_definitions
                    .get(type_id.0)
                    .filter(|d| d.id == *type_id)
                    .ok_or_else(|| Fault::invalid("unknown product type"))?;
                let mut fields_values = if base.is_some() {
                    let base = operand(values)?;
                    base.check(&ir::Type::Named(*type_id))?;
                    let Value::Aggregate { fields, .. } = base else {
                        return Err(Fault::invalid("product base"));
                    };
                    fields.into_iter().map(Some).collect::<Vec<_>>()
                } else {
                    vec![None; def.fields.len()]
                };
                for field in fields {
                    let value = operand(values)?;
                    let expected = def
                        .fields
                        .get(field.id.0)
                        .ok_or_else(|| Fault::invalid("unknown constructor field"))?;
                    value.check(&expected.ty)?;
                    let slot = fields_values
                        .get_mut(field.id.0)
                        .ok_or_else(|| Fault::invalid("invalid product base layout"))?;
                    *slot = Some(value);
                }
                let fields = fields_values
                    .into_iter()
                    .map(|v| v.ok_or_else(|| Fault::invalid("missing constructor field")))
                    .collect::<Result<Vec<_>>>()?;
                Value::Aggregate {
                    type_id: *type_id,
                    fields,
                }
            }
            E::FieldAccess {
                type_id, field_id, ..
            } => {
                let base = operand(values)?;
                base.check(&ir::Type::Named(*type_id))?;
                let Value::Aggregate { fields, .. } = base else {
                    return Err(Fault::invalid("field of non-product"));
                };
                fields
                    .get(field_id.0)
                    .ok_or_else(|| Fault::invalid("unknown product field"))?
                    .clone()
            }
            E::Call { .. } => return Err(Fault::invalid("call reached value operation")),
            E::Let { .. } | E::Conditional { .. } => {
                return Err(Fault::invalid("IR must have completed common expansion"));
            }
        })
    }
}
fn operand(values: &mut impl Iterator<Item = Value>) -> Result<Value> {
    values
        .next()
        .ok_or_else(|| Fault::invalid("missing evaluated operand"))
}
fn checked_index(index: i128, length: usize) -> Result<usize> {
    usize::try_from(index)
        .ok()
        .filter(|i| *i < length)
        .ok_or_else(|| Fault::failure(FailureCode::ArrayIndexOutOfBounds))
}
fn at_path(current: &Value, path: &[usize]) -> Result<Value> {
    let mut current = current.clone();
    for i in path {
        current = match current {
            Value::Array { values, .. } => values
                .get(*i)
                .cloned()
                .ok_or_else(|| Fault::invalid("invalid checked index"))?,
            Value::DynamicArray { storage, .. } => storage.get(*i).map_err(array_error)?,
            _ => return Err(Fault::invalid("invalid array path")),
        };
    }
    Ok(current)
}

/// 起動対象を登録した接続と転送領域上限を明示して実行します。暗黙のOS接続は行いません。
pub fn run_with_processes<B: process::Backend>(
    program: &ir::Program,
    processes: &mut process::Processes<B>,
    transfer_bytes: usize,
) -> std::result::Result<String, ExecutionError> {
    executor_for_resources(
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
    .run(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_cleanup_releases_every_successful_example() {
        for entry in std::fs::read_dir("examples").unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "ceru") {
                let source = std::fs::read_to_string(path).unwrap();
                run(&crate::compile_to_ir(&source).unwrap()).unwrap();
            }
        }
    }

    #[test]
    fn allocation_failure_preserves_original_expression_and_prior_output() {
        let source = r#"print("before"); print(concat("a","b")); print("bad");"#;
        let program = crate::compile_to_ir(source).unwrap();
        let mut captured = Capture::default();
        let mut executor = Executor {
            #[cfg(feature = "sqlite")]
            database: None,
            calls: None,
            program: &program,
            output: &mut captured,
            input: &mut crate::runtime::input::unconfigured(),
            files: &mut crate::runtime::files::unconfigured(),
            ffi: None,
            network: None,
            processes: None,
            program_arguments: &Arguments::unconfigured(),
            heap: StringHeap::new(program.string_heap_limit),
            clock: Default::default(),
            tasks: Default::default(),
            arrays: ArrayHeap::new(program.array_heap_limit),
        };
        executor.heap.fail_next_allocation();
        let error = machine::execute(&mut executor, None).unwrap_err();
        assert_eq!(
            error.kind,
            ErrorKind::Runtime(FailureCode::AllocationFailed)
        );
        assert_eq!(executor.output.captured(), "before\n");
        let origin = error.origin.unwrap();
        assert_eq!(
            &source[origin.span.start()..origin.span.end()],
            r#"concat("a","b")"#
        );
        executor.heap.assert_empty();
        assert_eq!(run(&program).unwrap(), "before\nab\nbad\n");
    }

    #[test]
    fn dynamic_array_examples_release_all_array_and_string_storage() {
        for source in [
            include_str!("../examples/dynamic_arrays/copy.ceru"),
            include_str!("../examples/dynamic_arrays/nested.ceru"),
            r#"enum E { A{v:[string]}, B }
                mut e:E=E::A{v:array_copy([concat("a","b")])};copy:E=e;e=E::B{};
                for(x:[string] in array_copy([array_copy([concat("c","d")])])){break;}
                print(copy);"#,
        ] {
            let p = crate::compile_to_ir(source).unwrap();
            run(&p).unwrap();
            crate::vm::run(&crate::bytecode::lower(&p).unwrap()).unwrap();
        }
    }

    #[test]
    fn forced_array_allocation_failure_preserves_origin_and_prior_output() {
        let source = r#"print("before");a:[i64]=array_copy([1]);print(a);"#;
        let p = crate::compile_to_ir(source).unwrap();
        let mut captured = Capture::default();
        let mut executor = Executor {
            #[cfg(feature = "sqlite")]
            database: None,
            calls: None,
            program: &p,
            output: &mut captured,
            input: &mut crate::runtime::input::unconfigured(),
            files: &mut crate::runtime::files::unconfigured(),
            ffi: None,
            network: None,
            processes: None,
            program_arguments: &Arguments::unconfigured(),
            heap: StringHeap::new(p.string_heap_limit),
            clock: Default::default(),
            tasks: Default::default(),
            arrays: ArrayHeap::new(p.array_heap_limit),
        };
        executor.arrays.fail_next_allocation();
        let e = machine::execute(&mut executor, None).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Runtime(FailureCode::AllocationFailed));
        assert_eq!(executor.output.captured(), "before\n");
        let origin = e.origin.unwrap();
        assert_eq!(
            &source[origin.span.start()..origin.span.end()],
            "array_copy([1])"
        );
        executor.arrays.assert_empty();
    }
}
