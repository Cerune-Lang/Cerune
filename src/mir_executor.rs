//! 型付きMIRの局所値・命令・CFGを直接実行します。
//! HIR実行器やbytecode/VMの実行には委譲しません。
use crate::runtime::arguments::{self, Arguments};
use crate::runtime::call;
use crate::runtime::files;
use crate::runtime::process::{self, access as process_access};
use crate::runtime::{
    RunOptions,
    trace::{Event, Trace},
};
use crate::{
    ir,
    mir::{self, TerminatorKind as T},
    runtime::{
        FailureCode, RuntimeFailure,
        array_heap::ArrayError,
        string_heap::HeapError,
        value::{self, Value},
    },
};
use std::num::NonZeroU32;

pub(crate) mod semantics;
use crate::runtime::input;
use crate::runtime::output::{self, Capture, Sink};
use semantics::{Context, Frame as _, State};

/// emit-mir内の関数・ブロック・命令を識別します。Noneは入口の本体です。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub function: Option<ir::FunctionId>,
    pub block: mir::BlockId,
    pub instruction: mir::InstructionId,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    DatabaseUnconfigured,
    CallDepth(Box<call::Failure>),
    Arguments(Box<arguments::Failure>),
    Files(Box<files::Failure>),
    Input(Box<input::Failure>),
    Output(Box<output::Failure>),
    Validation(Box<mir::Error>),
    Runtime(FailureCode),
    InvalidMir(&'static str),
}
#[derive(Clone, PartialEq, Eq)]
pub struct ExecutionError {
    kind: ErrorKind,
    origin: Option<mir::SourceOrigin>,
    location: Option<Location>,
    output: String,
}

// Callers can read prior output explicitly via output(). Keep it out of logs.
impl std::fmt::Debug for ExecutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecutionError")
            .field("kind", &self.kind)
            .field("origin", &self.origin)
            .field("location", &self.location)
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
    pub fn origin(&self) -> Option<mir::SourceOrigin> {
        self.origin
    }
    pub fn location(&self) -> Option<Location> {
        self.location
    }
    /// 停止前の標準出力を返します。デバッグ表示では本文を省きます。
    pub fn output(&self) -> &str {
        &self.output
    }
    pub fn runtime_failure(&self) -> Option<RuntimeFailure> {
        match (&self.kind, self.origin) {
            (ErrorKind::Runtime(code), Some(o)) => Some(RuntimeFailure {
                code: *code,
                node_id: o.node_id,
                span: o.span,
            }),
            _ => None,
        }
    }
    pub fn diagnostic(&self) -> crate::diagnostic::Diagnostic {
        if let ErrorKind::Validation(e) = &self.kind {
            return e.diagnostic();
        }
        let message = match &self.kind {
            ErrorKind::DatabaseUnconfigured => {
                "db.run requires an explicit database connection".into()
            }
            ErrorKind::CallDepth(failure) => failure.to_string(),
            ErrorKind::Arguments(failure) => failure.to_string(),
            ErrorKind::Files(failure) => failure.to_string(),
            ErrorKind::Input(failure) => failure.to_string(),
            ErrorKind::Output(failure) => failure.to_string(),
            ErrorKind::Runtime(code) => format!("runtime error: {}", code.name()),
            ErrorKind::InvalidMir(reason) => format!("invalid Cerune MIR: {reason}"),
            ErrorKind::Validation(_) => unreachable!(),
        };
        match self.origin {
            Some(o) => crate::diagnostic::Diagnostic::new(message, o.span),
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
pub(crate) struct Fault {
    kind: ErrorKind,
    origin: Option<mir::SourceOrigin>,
    location: Option<Location>,
}
pub(crate) type Result<T> = std::result::Result<T, Fault>;
impl Fault {
    pub(crate) fn call_failure(failure: call::EnterError) -> Self {
        Self {
            kind: match failure {
                call::EnterError::Depth(f) => ErrorKind::CallDepth(f),
                call::EnterError::Allocation => ErrorKind::Runtime(FailureCode::AllocationFailed),
            },
            origin: None,
            location: None,
        }
    }
    pub(crate) fn output(failure: output::Failure) -> Self {
        Self {
            kind: ErrorKind::Output(Box::new(failure)),
            origin: None,
            location: None,
        }
    }
    pub(crate) fn invalid(reason: &'static str) -> Self {
        Self {
            kind: ErrorKind::InvalidMir(reason),
            origin: None,
            location: None,
        }
    }
    fn failure(code: FailureCode) -> Self {
        Self {
            kind: ErrorKind::Runtime(code),
            origin: None,
            location: None,
        }
    }
    pub(crate) fn at(mut self, location: Location, origin: mir::Origin) -> Self {
        // 呼出し先で決まった命令と出自を、呼出し元の位置で上書きしません。
        if self.location.is_none() {
            self.location = Some(location);
            self.origin = origin.source();
        }
        self
    }
}
impl From<value::Error> for Fault {
    fn from(e: value::Error) -> Self {
        match e {
            value::Error::Invalid(s) => Self::invalid(s),
            value::Error::Runtime(c) => Self::failure(c),
        }
    }
}
impl From<ArrayError> for Fault {
    fn from(e: ArrayError) -> Self {
        value::array_error(e).into()
    }
}
impl From<HeapError> for Fault {
    fn from(e: HeapError) -> Self {
        value::heap_error(e).into()
    }
}
struct Frame<'a> {
    locals: &'a [mir::Local],
    values: Vec<Option<Value>>,
}
impl Frame<'_> {
    // 戻り値を渡した後はこのフレームを破棄するため、値をそのまま取り出せます。
    fn take_return(&mut self, id: mir::LocalId) -> Result<Value> {
        self.values
            .get_mut(id.0)
            .and_then(Option::take)
            .ok_or_else(|| Fault::invalid("uninitialized MIR local"))
    }
}
impl semantics::Frame<mir::LocalId> for Frame<'_> {
    fn get_ref(&self, id: mir::LocalId) -> Result<&Value> {
        self.values
            .get(id.0)
            .and_then(Option::as_ref)
            .ok_or_else(|| Fault::invalid("uninitialized MIR local"))
    }
    fn store_root(&mut self, id: mir::LocalId) -> Result<&mut Value> {
        self.values
            .get_mut(id.0)
            .and_then(Option::as_mut)
            .ok_or_else(|| Fault::invalid("uninitialized MIR local"))
    }
    fn set(&mut self, id: mir::LocalId, v: Value) -> Result<()> {
        *self
            .values
            .get_mut(id.0)
            .ok_or_else(|| Fault::invalid("unknown MIR local"))? = Some(v);
        Ok(())
    }
    fn ty(&self, id: mir::LocalId) -> Result<&ir::Type> {
        self.locals
            .get(id.0)
            .map(|l| &l.ty)
            .ok_or_else(|| Fault::invalid("unknown MIR local"))
    }
}
// スライスの読取りでは、式の評価、添字の検査、位置の計算で補助関数を三段呼びます。
// 呼び出しから戻るたびに値を手放し、次の呼び出しでローカル変数の領域を再利用します。
#[derive(Default)]
struct SpareLocals {
    entries: [Vec<Option<Value>>; 3],
    len: usize,
}
impl SpareLocals {
    const MAX_CAPACITY: usize = 64;

    fn take(&mut self, count: usize) -> Result<Vec<Option<Value>>> {
        if self.len == 0 || count > Self::MAX_CAPACITY {
            return semantics::empty_values(count);
        }
        self.len -= 1;
        let mut values = std::mem::take(&mut self.entries[self.len]);
        debug_assert!(values.is_empty());
        semantics::reserve(&mut values, count)?;
        values.resize_with(count, || None);
        Ok(values)
    }

    fn recycle(&mut self, mut values: Vec<Option<Value>>) {
        if self.len < self.entries.len() && values.capacity() <= Self::MAX_CAPACITY {
            values.clear();
            self.entries[self.len] = values;
            self.len += 1;
        }
    }
}

struct Executor<'a, 'o> {
    program: &'a mir::Program,
    state: State<'o>,
}
/// コンパイラ内で構築したMIRを検証後、新しい実行状態で実行します。
/// 成功時にも論理的な領域が残っていたら内部不整合として返します。
/// 外部の不正入力に対するsandboxや、実行時間の制限を提供するAPIではありません。
pub fn run(program: &mir::Program) -> std::result::Result<String, ExecutionError> {
    run_sink(program, &mut Capture::default())
}

/// ソース関数の同時呼出し数を明示した上限で検査します。既定値は選びません。
/// 物理stack・memory消費を制限するAPIではありません。
pub fn run_with_call_limit(
    program: &mir::Program,
    limit: NonZeroU32,
) -> std::result::Result<String, ExecutionError> {
    run_connections_with_limit(program, &mut Capture::default(), None, None, Some(limit))
}

/// 接続先へ逐次出力し、ソースのflush命令を実行します。終了時の自動flushや再収集は行いません。
pub fn run_with_output<W: std::io::Write>(
    program: &mir::Program,
    output: &mut output::Output<W>,
) -> std::result::Result<(), ExecutionError> {
    run_sink(program, output).map(|_| ())
}
fn run_sink(
    program: &mir::Program,
    output: &mut dyn Sink,
) -> std::result::Result<String, ExecutionError> {
    run_connections(program, output, None, None)
}
pub fn run_with_io<R: std::io::Read, W: std::io::Write>(
    program: &mir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
) -> std::result::Result<(), ExecutionError> {
    run_connections(program, output, Some(input), None).map(|_| ())
}
/// 明示したファイル接続で実行します。標準出力は返却文字列に保持します。
pub fn run_with_files<B: files::Backend>(
    program: &mir::Program,
    files: &mut files::Files<B>,
) -> std::result::Result<String, ExecutionError> {
    run_resources(
        program,
        &mut Capture::default(),
        None,
        None,
        Some(files),
        None,
    )
}
/// 入出力・引数・ファイル接続・呼出し深さを同じ実行に指定します。
pub fn run_with_io_files_arguments_and_call_limit<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
>(
    program: &mir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    files: &mut files::Files<B>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), ExecutionError> {
    run_resources(
        program,
        output,
        Some(input),
        Some(arguments),
        Some(files),
        Some(limit),
    )
    .map(|_| ())
}

/// 子プロセス接続も含め、既存の入出力と同じ実行へ渡します。
pub fn run_with_io_files_processes_arguments_and_call_limit<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
    P: crate::runtime::process::Backend,
>(
    program: &mir::Program,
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

/// 指定した接続で一度実行し、指定した件数までの記録を返します。
pub fn run_connected<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
    P: process::Backend,
>(
    program: &mir::Program,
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
    program: &mir::Program,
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
    let processes =
        processes.map(|(access, available)| process_access::Connection { access, available });
    let mut executor = executor_for_resources(
        program,
        output,
        Some(input),
        Some(arguments),
        Some(files),
        processes,
        Some(options.call_depth_limit),
    );
    #[cfg(feature = "sqlite")]
    {
        executor.state.database =
            database.map(
                |(db, last_report)| crate::runtime::db::language_values::Connection {
                    db,
                    last_report,
                },
            );
    }
    executor.state.clock = clock;
    executor.state.ffi = ffi;
    executor.state.network = network;
    let (result, trace) = executor.run(options.trace_event_limit);
    (result.map(|_| ()), trace)
}

#[cfg(feature = "sqlite")]
pub fn run_with_database(
    program: &mir::Program,
    db: &mut crate::runtime::db::sqlite::Database,
    limit: NonZeroU32,
) -> (
    std::result::Result<String, ExecutionError>,
    Option<crate::runtime::db::Report>,
) {
    let mut output = Capture::default();
    let mut report = None;
    let mut executor =
        executor_for_resources(program, &mut output, None, None, None, None, Some(limit));
    executor.state.database = Some(crate::runtime::db::language_values::Connection {
        db,
        last_report: &mut report,
    });
    (executor.run(None).0, report)
}

pub fn run_with_arguments(
    program: &mir::Program,
    arguments: &Arguments,
) -> std::result::Result<String, ExecutionError> {
    run_connections(program, &mut Capture::default(), None, Some(arguments))
}
/// 入出力・引数・ソース関数の呼出し深さを同じ実行に接続します。
pub fn run_with_io_arguments_and_call_limit<R: std::io::Read, W: std::io::Write>(
    program: &mir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), ExecutionError> {
    run_connections_with_limit(program, output, Some(input), Some(arguments), Some(limit))
        .map(|_| ())
}
pub fn run_with_io_and_arguments<R: std::io::Read, W: std::io::Write>(
    program: &mir::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
) -> std::result::Result<(), ExecutionError> {
    run_connections(program, output, Some(input), Some(arguments)).map(|_| ())
}
fn run_connections<'o>(
    program: &mir::Program,
    output: &'o mut dyn Sink,
    input: Option<&'o mut dyn input::Source>,
    arguments: Option<&'o Arguments>,
) -> std::result::Result<String, ExecutionError> {
    run_connections_with_limit(program, output, input, arguments, None)
}
fn run_connections_with_limit<'o>(
    program: &mir::Program,
    output: &'o mut dyn Sink,
    input: Option<&'o mut dyn input::Source>,
    arguments: Option<&'o Arguments>,
    limit: Option<NonZeroU32>,
) -> std::result::Result<String, ExecutionError> {
    run_resources(program, output, input, arguments, None, limit)
}
fn run_resources<'o>(
    program: &mir::Program,
    output: &'o mut dyn Sink,
    input: Option<&'o mut dyn input::Source>,
    arguments: Option<&'o Arguments>,
    files: Option<&'o mut dyn files::Access>,
    limit: Option<NonZeroU32>,
) -> std::result::Result<String, ExecutionError> {
    executor_for_resources(program, output, input, arguments, files, None, limit)
        .run(None)
        .0
}
fn executor_for_resources<'a, 'o>(
    program: &'a mir::Program,
    output: &'o mut dyn Sink,
    input: Option<&'o mut dyn input::Source>,
    arguments: Option<&'o Arguments>,
    files: Option<&'o mut dyn files::Access>,
    processes: Option<process_access::Connection<'o, Value>>,
    limit: Option<NonZeroU32>,
) -> Executor<'a, 'o> {
    let mut executor = Executor::new(program, output);
    executor.state.input = input;
    executor.state.files = files;
    executor.state.processes = processes;
    executor.state.arguments = arguments;
    executor.state.calls = limit.map(call::Stack::new);
    executor
}
pub(crate) fn validation_error(e: mir::Error) -> ExecutionError {
    ExecutionError {
        origin: e.origin,
        kind: ErrorKind::Validation(Box::new(e)),
        location: None,
        output: String::new(),
    }
}
pub(crate) fn finish_recorded(
    result: Result<()>,
    mut state: State<'_>,
) -> (std::result::Result<String, ExecutionError>, Option<Trace>) {
    let mut trace = state.trace.take();
    let result = finish(result, state);
    if let Some(trace) = &mut trace
        && let Err(error) = &result
        && let Some(stop) = error.trace_stop()
    {
        trace.record(stop);
    }
    (result, trace)
}
pub(crate) fn execute_function(
    program: &mir::Program,
    id: ir::FunctionId,
    args: Vec<Value>,
    limit: Option<NonZeroU32>,
) -> std::result::Result<(Option<Value>, String), ExecutionError> {
    let mut output = Capture::default();
    let mut executor = Executor::new(program, &mut output);
    executor.state.calls = limit.map(call::Stack::new);
    let result = executor.invoke(Some(id), args);
    finish_value(result, executor.state)
}

pub(crate) fn finish(
    result: Result<()>,
    state: State<'_>,
) -> std::result::Result<String, ExecutionError> {
    finish_value(result, state).map(|(_, output)| output)
}
pub(crate) fn finish_value<T>(
    result: Result<T>,
    state: State<'_>,
) -> std::result::Result<(T, String), ExecutionError> {
    let output = state.output.take_captured();
    match result {
        Ok(value) => Ok((value, output)),
        Err(e) => Err(ExecutionError {
            kind: e.kind,
            origin: e.origin,
            location: e.location,
            output,
        }),
    }
}
impl<'a, 'o> Executor<'a, 'o> {
    fn run(
        mut self,
        event_limit: Option<usize>,
    ) -> (std::result::Result<String, ExecutionError>, Option<Trace>) {
        self.state.trace = event_limit.map(Trace::new);
        if let Err(error) = mir::validate(self.program).map_err(validation_error) {
            return (Err(error), self.state.trace);
        }
        let result = self.entry();
        finish_recorded(result, self.state)
    }
    fn new(program: &'a mir::Program, output: &'o mut dyn Sink) -> Self {
        Self {
            program,
            state: State::new(program.string_heap_limit, program.array_heap_limit, output),
        }
    }
    fn entry(&mut self) -> Result<()> {
        self.invoke(None, vec![]).map(|_| ())
    }
    fn invoke(&mut self, id: Option<ir::FunctionId>, args: Vec<Value>) -> Result<Option<Value>> {
        let mut returned = None;
        let mut active = Vec::new();
        semantics::reserve(&mut active, 1)?;
        let mut spares = SpareLocals::default();
        active.push(self.activation(id, args.into_iter().map(Ok), None, &mut spares)?);
        let result = (|| {
            while let Some((frame, parents)) = active.split_last_mut() {
                let block = frame
                    .function
                    .blocks
                    .get(frame.block.0)
                    .ok_or_else(|| Fault::invalid("unknown MIR block"))?;
                if let Some(instruction) = block.instructions.get(frame.next) {
                    let location = Location {
                        function: frame.function.id,
                        block: frame.block,
                        instruction: instruction.id,
                    };
                    let fault = |e: Fault| e.at(location, instruction.origin);
                    frame.next += 1;
                    if let Some((id, destination, arguments)) =
                        semantics::call_site(&instruction.kind)
                    {
                        if let Some(f) = self.program.functions.get(id.0)
                            && let Some(name) = &f.external
                        {
                            let args = frame.data.arguments(arguments).map_err(fault)?;
                            let result = self
                                .state
                                .foreign(f, name, &args, instruction.origin)
                                .map_err(fault)?;
                            semantics::ReturnTo {
                                destination,
                                location,
                                origin: instruction.origin,
                            }
                            .resume(&mut frame.data, result)?;
                            continue;
                        }
                        let mut callee = self
                            .activation(
                                Some(id),
                                arguments.iter().map(|arg| frame.data.get(*arg)),
                                Some(semantics::ReturnTo {
                                    destination,
                                    location,
                                    origin: instruction.origin,
                                }),
                                &mut spares,
                            )
                            .map_err(fault)?;
                        callee.caller = if callee.function.lowering.is_none() {
                            instruction.origin.source()
                        } else {
                            frame.caller
                        };
                        if let Err(e) = semantics::reserve(&mut active, 1) {
                            self.state.leave(callee.counted);
                            return Err(fault(e));
                        }
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_call(callee.function, instruction.origin);
                        }
                        active.push(callee);
                    } else {
                        let origin = semantics::execution_origin(
                            &instruction.kind,
                            instruction.origin,
                            frame.caller,
                        );
                        let site = semantics::report_origin(
                            &instruction.kind,
                            origin,
                            frame.caller,
                            || {
                                parents
                                    .iter()
                                    .rev()
                                    .filter(|p| p.function.lowering.is_none())
                                    .nth(usize::from(frame.function.lowering.is_some()))
                                    .and_then(|p| p.caller)
                            },
                        );
                        semantics::instruction(self, &instruction.kind, site, &mut frame.data)
                            .map_err(|e| e.at(location, origin))?;
                    }
                    continue;
                }
                let terminator = &block.terminator;
                let location = Location {
                    function: frame.function.id,
                    block: frame.block,
                    instruction: terminator.id,
                };
                let fault = |e: Fault| e.at(location, terminator.origin);
                match &terminator.kind {
                    T::Resolved { taken, target } => {
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_branch(frame.function, terminator.if_condition, *taken);
                        }
                        frame.block = *target;
                    }
                    T::Jump(next) => frame.block = *next,
                    T::Branch {
                        condition,
                        then_block,
                        else_block,
                    } => {
                        let yes = frame
                            .data
                            .get(*condition)
                            .and_then(|v| v.boolean().map_err(Into::into))
                            .map_err(fault)?;
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_branch(frame.function, terminator.if_condition, yes);
                        }
                        frame.block = if yes { *then_block } else { *else_block };
                    }
                    T::Unreachable => {
                        return Err(fault(Fault::invalid("reached unreachable MIR block")));
                    }
                    T::External => {
                        return Err(fault(Fault::invalid("external call entered a local frame")));
                    }
                    T::Return(value) => {
                        let result = value
                            .map(|v| frame.data.take_return(v))
                            .transpose()
                            .map_err(fault)?;
                        match (&frame.function.return_type, &result) {
                            (ir::ReturnType::Void, None) => {}
                            (ir::ReturnType::Value(ty), Some(v)) => {
                                v.check(ty).map_err(Fault::from).map_err(fault)?
                            }
                            _ => return Err(fault(Fault::invalid("MIR return signature"))),
                        }
                        let finished = active.pop().unwrap();
                        self.state.leave(finished.counted);
                        if let Some(return_to) = finished.return_to {
                            spares.recycle(finished.data.values);
                            return_to.resume(&mut active.last_mut().unwrap().data, result)?;
                        } else {
                            returned = result;
                        }
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_return(finished.function, terminator.origin);
                        }
                        continue;
                    }
                }
                frame.next = 0;
            }
            Ok(())
        })();
        // 停止後はソースを再実行せず、残る内部の深さ計数だけを外します。
        while let Some(frame) = active.pop() {
            self.state.leave(frame.counted);
        }
        self.state.finish_tasks();
        result?;
        self.state.check_released()?;
        Ok(returned)
    }
    fn activation(
        &mut self,
        id: Option<ir::FunctionId>,
        args: impl ExactSizeIterator<Item = Result<Value>>,
        return_to: Option<semantics::ReturnTo<mir::LocalId>>,
        spares: &mut SpareLocals,
    ) -> Result<Activation<'a>> {
        let function = match id {
            None => &self.program.main,
            Some(id) => self
                .program
                .functions
                .get(id.0)
                .ok_or_else(|| Fault::invalid("unknown MIR function"))?,
        };
        if function.parameters.len() != args.len() {
            return Err(Fault::invalid("MIR argument count"));
        }
        let counted = self
            .state
            .enter(function, return_to.as_ref().and_then(|r| r.origin.source()))?;
        let result = (|| {
            // 暗黙入口を除いたcalleeの確保失敗をテストで注入できます。
            if id.is_some() {
                self.state.prepare_frame()?;
            }
            let mut frame = Frame {
                locals: &function.locals,
                values: spares.take(function.locals.len())?,
            };
            for (parameter, value) in function.parameters.iter().zip(args) {
                let value = value?;
                value.check(frame.ty(*parameter)?)?;
                frame.set(*parameter, value)?;
            }
            Ok(Activation {
                function,
                data: frame,
                block: function.entry,
                next: 0,
                return_to,
                counted,
                caller: None,
            })
        })();
        if result.is_err() {
            self.state.leave(counted);
        }
        result
    }
}
struct Activation<'a> {
    function: &'a mir::Function,
    data: Frame<'a>,
    block: mir::BlockId,
    next: usize,
    return_to: Option<semantics::ReturnTo<mir::LocalId>>,
    counted: bool,
    caller: Option<mir::SourceOrigin>,
}
impl<'o> Context<'o> for Executor<'_, 'o> {
    fn state(&mut self) -> &mut State<'o> {
        &mut self.state
    }
    fn types(&self) -> &[mir::TypeDefinition] {
        &self.program.types
    }
}
/// 起動対象を登録した接続と転送領域上限を明示して実行します。暗黙のOS接続は行いません。
pub fn run_with_processes<B: process::Backend>(
    program: &mir::Program,
    processes: &mut process::Processes<B>,
    transfer_bytes: usize,
) -> std::result::Result<String, ExecutionError> {
    executor_for_resources(
        program,
        &mut Capture::default(),
        None,
        None,
        None,
        Some(process_access::Connection {
            access: processes,
            available: transfer_bytes,
        }),
        None,
    )
    .run(None)
    .0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spare_locals_release_values_and_start_uninitialized() {
        use std::rc::Rc;

        let mut spares = SpareLocals::default();
        let mut locals = spares.take(8).unwrap();
        let storage = locals.as_ptr();
        let array: Rc<[Value]> = Rc::from([Value::Bool(true)]);
        let weak = Rc::downgrade(&array);
        locals[7] = Some(Value::Array {
            element: ir::Type::Bool,
            values: array,
        });
        spares.recycle(locals);
        assert!(weak.upgrade().is_none());

        let short = spares.take(2).unwrap();
        assert_eq!(short.as_ptr(), storage);
        spares.recycle(short);
        let next = spares.take(8).unwrap();
        assert_eq!(next.as_ptr(), storage);
        assert!(next.iter().all(Option::is_none));

        let large = spares.take(SpareLocals::MAX_CAPACITY + 1).unwrap();
        spares.recycle(large);
        assert_eq!(spares.len, 0);
    }

    #[test]
    fn repeated_borrowed_calls_keep_results_output_and_ownership() {
        use crate::{runtime::array_heap::count_array_ops, ssa_executor};

        let source = "fn pick(borrow xs: [i64], i: i64) -> [i64] {
            print(i);
            return array_copy([xs[i]]);
        }
        fn relay(borrow xs: [i64], i: i64) -> [i64] {
            return pick(borrow xs, i);
        }
        xs: [i64] = array_copy([2, 5]);
        print(relay(borrow xs, 1));
        print(relay(borrow xs, 0));";
        let mut p = mir::lower(&crate::compile_to_ir(source).unwrap()).unwrap();
        // 元の配列 16 バイトと、一度に一つの戻り値 8 バイトが収まります。
        p.array_heap_limit = 24;
        let ssa = mir::ssa::construct(&p).unwrap();
        let limit = NonZeroU32::new(2).unwrap();
        let observed = count_array_ops(|| run_with_call_limit(&p, limit).unwrap());
        assert_eq!(observed.0, "1\n[5]\n0\n[2]\n");
        assert_eq!(observed.1.allocations, 3);
        assert_eq!(observed.1.frees, 3);
        assert_eq!(
            observed,
            count_array_ops(|| ssa_executor::run_with_call_limit(&ssa, limit).unwrap())
        );

        let depth = run_with_call_limit(&p, NonZeroU32::MIN).unwrap_err();
        let other = ssa_executor::run_with_call_limit(&ssa, NonZeroU32::MIN).unwrap_err();
        assert_eq!(depth.call_failure().unwrap(), other.call_failure().unwrap());
        let origin = depth.origin().unwrap();
        assert_eq!(
            &source[origin.span.start()..origin.span.end()],
            "pick(borrow xs, i)"
        );
        assert_eq!(
            depth.location().unwrap().instruction,
            other.location().unwrap().original_instruction
        );
        assert_eq!(depth.output(), "");
    }

    #[test]
    fn injected_allocation_failures_keep_site_and_prior_output() {
        for (src, array, expected) in [
            (
                r#"print("before"); print(concat("a","b"));"#,
                false,
                r#"concat("a","b")"#,
            ),
            (
                r#"print("before"); a:[i64]=array_copy([1]);print(a);"#,
                true,
                "array_copy([1])",
            ),
        ] {
            let p = crate::mir::lower(&crate::compile_to_ir(src).unwrap()).unwrap();
            let mut captured = Capture::default();
            let mut executor = Executor::new(&p, &mut captured);
            if array {
                executor.state.arrays.fail_next_allocation();
            } else {
                executor.state.strings.fail_next_allocation();
            }
            let e = executor.entry().unwrap_err();
            assert_eq!(e.kind, ErrorKind::Runtime(FailureCode::AllocationFailed));
            assert_eq!(executor.state.output.captured(), "before\n");
            let o = e.origin.unwrap();
            assert_eq!(&src[o.span.start()..o.span.end()], expected);
            assert!(e.location.is_some());
            assert!(executor.state.arrays.is_empty());
            assert!(executor.state.strings.is_empty());
            assert!(run(&p).is_ok());
        }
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
                "fn leaf()->void {print(17);} leaf(); leaf();",
                "leaf();",
                1,
                1,
                "17\n",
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
            let p = crate::mir::lower(&crate::compile_to_ir(source).unwrap()).unwrap();
            let mut captured = Capture::default();
            let mut executor = Executor::new(&p, &mut captured);
            executor.state.calls = Some(call::Stack::new(NonZeroU32::new(limit).unwrap()));
            executor.state.fail_frame_after = Some(after);
            let result = executor.entry();
            assert_eq!(executor.state.output.captured(), prior);
            executor.state.fail_frame_after = None;
            executor.entry().unwrap();
            assert!(
                executor
                    .state
                    .output
                    .captured()
                    .starts_with(&format!("{prior}{prior}"))
            );
            let e = finish(result, executor.state).unwrap_err();
            assert_eq!(
                e.kind(),
                &ErrorKind::Runtime(crate::runtime::FailureCode::AllocationFailed)
            );
            let origin = e.origin().unwrap();
            assert_eq!(&source[origin.span.start()..origin.span.end()], site);
            assert!(e.location().is_some());
        }
    }
}
