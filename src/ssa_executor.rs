//! SSAのblock・辺の引数・値・残存slotを直接実行します。
//! 元MIRへの逆変換や、HIR/VM実行へのfallbackは行いません。
use crate::runtime::arguments::Arguments;
use crate::runtime::call;
use crate::runtime::files;
use crate::runtime::input;
use crate::runtime::output::{self, Capture, Sink};
use crate::runtime::process::{self, access as process_access};
use crate::runtime::{RunOptions, trace::Trace};
use crate::{
    ir,
    mir::{
        self,
        ssa::{self, Operand, TerminatorKind as T},
    },
    mir_executor::{
        self, Fault, Result,
        semantics::{self, Context, Frame as _, State},
    },
    runtime::{RuntimeFailure, value::Value},
};
pub use mir_executor::ErrorKind;
use std::num::NonZeroU32;

/// blockはSSA側の番号です。元MIRの位置は別フィールドに保持します。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub function: Option<ir::FunctionId>,
    pub block: mir::BlockId,
    pub original_block: mir::BlockId,
    pub original_instruction: mir::InstructionId,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionError {
    inner: Box<mir_executor::ExecutionError>,
    location: Option<Location>,
}
impl ExecutionError {
    pub fn call_failure(&self) -> Option<&call::Failure> {
        self.inner.call_failure()
    }
    pub fn kind(&self) -> &ErrorKind {
        self.inner.kind()
    }
    pub fn origin(&self) -> Option<mir::SourceOrigin> {
        self.inner.origin()
    }
    pub fn location(&self) -> Option<Location> {
        self.location
    }
    pub fn output(&self) -> &str {
        self.inner.output()
    }
    pub fn runtime_failure(&self) -> Option<RuntimeFailure> {
        self.inner.runtime_failure()
    }
    pub fn diagnostic(&self) -> crate::diagnostic::Diagnostic {
        self.inner.diagnostic()
    }
}
impl std::fmt::Display for ExecutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}
impl std::error::Error for ExecutionError {}
fn error(program: &ssa::Program, inner: mir_executor::ExecutionError) -> ExecutionError {
    let location = inner.location().and_then(|location| {
        let f = match location.function {
            Some(id) => program.functions.get(id.0)?,
            None => &program.main,
        };
        let block = f
            .blocks
            .iter()
            .position(|b| b.original_block == location.block)?;
        Some(Location {
            function: location.function,
            block: mir::BlockId(block),
            original_block: location.block,
            original_instruction: location.instruction,
        })
    });
    ExecutionError {
        inner: Box::new(inner),
        location,
    }
}
struct Frame<'a> {
    function: &'a ssa::Function,
    original: &'a mir::Function,
    values: Vec<Option<Value>>,
    slots: Vec<Option<Value>>,
}
impl semantics::Frame<Operand> for Frame<'_> {
    fn get_ref(&self, id: Operand) -> Result<&Value> {
        let value = match id {
            Operand::Value(v) => self.values.get(v.0),
            Operand::Slot(id) => self.slots.get(id.0),
        };
        value
            .and_then(Option::as_ref)
            .ok_or_else(|| Fault::invalid("uninitialized SSA value/slot"))
    }
    fn store_root(&mut self, id: Operand) -> Result<&mut Value> {
        let Operand::Slot(id) = id else {
            return Err(Fault::invalid("store into SSA value"));
        };
        self.slots
            .get_mut(id.0)
            .and_then(Option::as_mut)
            .ok_or_else(|| Fault::invalid("uninitialized SSA slot"))
    }
    fn set(&mut self, id: Operand, value: Value) -> Result<()> {
        value.check(self.ty(id)?)?;
        let place = match id {
            Operand::Value(v) => self.values.get_mut(v.0),
            Operand::Slot(id) => self.slots.get_mut(id.0),
        };
        *place.ok_or_else(|| Fault::invalid("unknown SSA value/slot"))? = Some(value);
        Ok(())
    }
    fn ty(&self, id: Operand) -> Result<&ir::Type> {
        match id {
            Operand::Value(v) => self.function.values.get(v.0).map(|v| &v.ty),
            Operand::Slot(id) => self.original.locals.get(id.0).map(|l| &l.ty),
        }
        .ok_or_else(|| Fault::invalid("unknown SSA value/slot type"))
    }
}
impl Frame<'_> {
    fn transfer(&mut self, edge: &ssa::Edge) -> Result<mir::BlockId> {
        let target = self
            .function
            .blocks
            .get(edge.target.0)
            .ok_or_else(|| Fault::invalid("unknown SSA edge target"))?;
        if target.arguments.len() != edge.arguments.len() {
            return Err(Fault::invalid("SSA edge argument count"));
        }
        // 入力をすべて読んでから書きます。自己ループの入替えでも古い値を失いません。
        let mut incoming = Vec::new();
        semantics::reserve(&mut incoming, edge.arguments.len())?;
        for v in &edge.arguments {
            incoming.push(self.get(Operand::Value(*v))?);
        }
        for (&arg, value) in target.arguments.iter().zip(incoming) {
            self.set(Operand::Value(arg), value)?;
        }
        Ok(edge.target)
    }
}
struct Executor<'a, 'o> {
    program: &'a ssa::Program,
    state: State<'o>,
}

/// 検証に成功した SSA プログラムを借りて、同じ命令列を繰り返し実行できます。
/// ヒープ、関数の呼び出し履歴、実行記録は実行のたびに作ります。
#[derive(Debug)]
pub struct PreparedProgram<'a> {
    program: &'a ssa::Program,
}

/// [`ssa::validate`] で元の MIR と SSA を検証し、実行の準備をします。
/// 最適化後は [`ssa::Optimized::program`] が返すプログラムを渡します。
///
/// Rust は最後の実行までプログラムへの共有参照を保ち、途中の変更を検出します。
/// ```compile_fail,E0502
/// use cerune_lang::{mir::ssa, ssa_executor};
/// fn change(program: &mut ssa::Program) {
///     let prepared = ssa_executor::prepare(program).unwrap();
///     program.main.blocks.clear();
///     prepared.run().unwrap();
/// }
/// ```
pub fn prepare(program: &ssa::Program) -> std::result::Result<PreparedProgram<'_>, ExecutionError> {
    ssa::validate(program).map_err(|e| error(program, mir_executor::validation_error(e)))?;
    Ok(PreparedProgram { program })
}

impl PreparedProgram<'_> {
    /// 先頭から実行し、今回の標準出力を返します。
    pub fn run(&self) -> std::result::Result<String, ExecutionError> {
        self.run_to(&mut Capture::default(), None, None, None, None)
    }

    /// 同時に呼び出せるソース関数の数を指定して実行します。
    pub fn run_with_call_limit(
        &self,
        limit: NonZeroU32,
    ) -> std::result::Result<String, ExecutionError> {
        self.run_to(&mut Capture::default(), None, None, None, Some(limit))
    }

    /// 今回の入出力と接続先を指定します。実行記録の件数は `options` で指定できます。
    pub fn run_with_resources<
        R: std::io::Read,
        W: std::io::Write,
        B: files::Backend,
        P: process::Backend,
    >(
        &self,
        input: &mut input::Input<R>,
        output: &mut output::Output<W>,
        resources: crate::runtime::RunResources<'_, B, P>,
        options: RunOptions,
    ) -> (std::result::Result<(), ExecutionError>, Option<Trace>) {
        let (result, trace) = self.run_recorded(
            output,
            Some(options.call_depth_limit),
            options.trace_event_limit,
            |state| {
                state.input = Some(input);
                state.files = Some(resources.files);
                state.arguments = Some(resources.arguments);
                state.processes = resources
                    .processes
                    .map(|(access, available)| process_access::Connection { access, available });
                #[cfg(feature = "sqlite")]
                {
                    state.database = resources.database.map(|(db, last_report)| {
                        crate::runtime::db::language_values::Connection { db, last_report }
                    });
                }
                state.clock = resources.clock;
                state.ffi = resources.ffi;
                state.network = resources.network;
            },
        );
        (result.map(|_| ()), trace)
    }

    fn run_to<'o>(
        &self,
        output: &'o mut dyn Sink,
        input: Option<&'o mut dyn input::Source>,
        arguments: Option<&'o Arguments>,
        files: Option<&'o mut dyn files::Access>,
        limit: Option<NonZeroU32>,
    ) -> std::result::Result<String, ExecutionError> {
        self.run_recorded(output, limit, None, |state| {
            state.input = input;
            state.files = files;
            state.arguments = arguments;
        })
        .0
    }

    fn run_recorded<'o>(
        &self,
        output: &'o mut dyn Sink,
        limit: Option<NonZeroU32>,
        event_limit: Option<usize>,
        connect: impl FnOnce(&mut State<'o>),
    ) -> (std::result::Result<String, ExecutionError>, Option<Trace>) {
        let mut executor = Executor::new(self.program, output);
        executor.state.calls = limit.map(call::Stack::new);
        executor.state.trace = event_limit.map(Trace::new);
        connect(&mut executor.state);
        let result = executor.entry();
        let (result, trace) = mir_executor::finish_recorded(result, executor.state);
        (result.map_err(|e| error(self.program, e)), trace)
    }
}

/// SSA を検証して一度実行します。同じプログラムを繰り返し実行するには [`prepare`] を使います。
/// 実行時間の制限や外部 Image の隔離は呼び出し側で行います。
pub fn run(program: &ssa::Program) -> std::result::Result<String, ExecutionError> {
    prepare(program)?.run()
}

/// 同時に呼び出せるソース関数の数を指定します。実際のスタックやメモリの使用量は環境に依存します。
pub fn run_with_call_limit(
    program: &ssa::Program,
    limit: NonZeroU32,
) -> std::result::Result<String, ExecutionError> {
    prepare(program)?.run_with_call_limit(limit)
}

/// 接続先へ逐次出力し、ソースのflush命令を実行します。終了時の自動flushや再収集は行いません。
pub fn run_with_output<W: std::io::Write>(
    program: &ssa::Program,
    output: &mut output::Output<W>,
) -> std::result::Result<(), ExecutionError> {
    prepare(program)?
        .run_to(output, None, None, None, None)
        .map(|_| ())
}
pub fn run_with_io<R: std::io::Read, W: std::io::Write>(
    program: &ssa::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
) -> std::result::Result<(), ExecutionError> {
    prepare(program)?
        .run_to(output, Some(input), None, None, None)
        .map(|_| ())
}
/// 明示したファイル接続で実行します。標準出力は返却文字列に保持します。
pub fn run_with_files<B: files::Backend>(
    program: &ssa::Program,
    files: &mut files::Files<B>,
) -> std::result::Result<String, ExecutionError> {
    prepare(program)?.run_to(&mut Capture::default(), None, None, Some(files), None)
}
/// 入出力・引数・ファイル接続・呼出し深さを同じ実行に指定します。
pub fn run_with_io_files_arguments_and_call_limit<
    R: std::io::Read,
    W: std::io::Write,
    B: files::Backend,
>(
    program: &ssa::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    files: &mut files::Files<B>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), ExecutionError> {
    prepare(program)?
        .run_to(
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
    program: &ssa::Program,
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
    program: &ssa::Program,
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
    program: &ssa::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    resources: crate::runtime::RunResources<'_, B, P>,
    options: RunOptions,
) -> (std::result::Result<(), ExecutionError>, Option<Trace>) {
    match prepare(program) {
        Ok(prepared) => prepared.run_with_resources(input, output, resources, options),
        Err(error) => (Err(error), options.trace_event_limit.map(Trace::new)),
    }
}

#[cfg(feature = "sqlite")]
pub fn run_with_database(
    program: &ssa::Program,
    db: &mut crate::runtime::db::sqlite::Database,
    limit: NonZeroU32,
) -> (
    std::result::Result<String, ExecutionError>,
    Option<crate::runtime::db::Report>,
) {
    let prepared = match prepare(program) {
        Ok(prepared) => prepared,
        Err(error) => return (Err(error), None),
    };
    let mut report = None;
    let (result, _) = prepared.run_recorded(&mut Capture::default(), Some(limit), None, |state| {
        state.database = Some(crate::runtime::db::language_values::Connection {
            db,
            last_report: &mut report,
        });
    });
    (result, report)
}

pub fn run_with_arguments(
    program: &ssa::Program,
    arguments: &Arguments,
) -> std::result::Result<String, ExecutionError> {
    prepare(program)?.run_to(&mut Capture::default(), None, Some(arguments), None, None)
}
/// 入出力・引数・ソース関数の呼出し深さを同じ実行に接続します。
pub fn run_with_io_arguments_and_call_limit<R: std::io::Read, W: std::io::Write>(
    program: &ssa::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
    limit: NonZeroU32,
) -> std::result::Result<(), ExecutionError> {
    prepare(program)?
        .run_to(output, Some(input), Some(arguments), None, Some(limit))
        .map(|_| ())
}
pub fn run_with_io_and_arguments<R: std::io::Read, W: std::io::Write>(
    program: &ssa::Program,
    input: &mut input::Input<R>,
    output: &mut output::Output<W>,
    arguments: &Arguments,
) -> std::result::Result<(), ExecutionError> {
    prepare(program)?
        .run_to(output, Some(input), Some(arguments), None, None)
        .map(|_| ())
}
pub(crate) fn execute_function(
    program: &ssa::Program,
    id: ir::FunctionId,
    args: Vec<Value>,
    limit: Option<NonZeroU32>,
) -> std::result::Result<(Option<Value>, String), ExecutionError> {
    let mut output = Capture::default();
    let mut executor = Executor::new(program, &mut output);
    executor.state.calls = limit.map(call::Stack::new);
    let result = executor.invoke(Some(id), args, |_, _| Ok(()));
    mir_executor::finish_value(result, executor.state).map_err(|e| error(program, e))
}
impl<'a, 'o> Executor<'a, 'o> {
    fn new(program: &'a ssa::Program, output: &'o mut dyn Sink) -> Self {
        Self {
            program,
            state: State::new(
                program.original.string_heap_limit,
                program.original.array_heap_limit,
                output,
            ),
        }
    }
    fn entry(&mut self) -> Result<()> {
        self.invoke(None, vec![], |_, _| Ok(())).map(|_| ())
    }

    fn invoke(
        &mut self,
        id: Option<ir::FunctionId>,
        args: Vec<Value>,
        check: impl Fn(&Frame<'_>, &ssa::Instruction) -> Result<()>,
    ) -> Result<Option<Value>> {
        let mut returned = None;
        let mut active = Vec::new();
        semantics::reserve(&mut active, 1)?;
        active.push(self.activation(id, args, None)?);
        let result = (|| {
            while let Some((frame, parents)) = active.split_last_mut() {
                let block = frame
                    .function
                    .blocks
                    .get(frame.block.0)
                    .ok_or_else(|| Fault::invalid("unknown SSA block"))?;
                if let Some(instruction) = block.instructions.get(frame.next) {
                    let location = mir_executor::Location {
                        function: frame.data.original.id,
                        block: block.original_block,
                        instruction: instruction.original_instruction,
                    };
                    let fault = |e: Fault| e.at(location, instruction.origin);
                    frame.next += 1;
                    if let Some((id, destination, arguments)) =
                        semantics::call_site(&instruction.kind)
                    {
                        let args = frame.data.arguments(arguments).map_err(fault)?;
                        if let Some(f) = self.program.original.functions.get(id.0)
                            && let Some(name) = &f.external
                        {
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
                                args,
                                Some(semantics::ReturnTo {
                                    destination,
                                    location,
                                    origin: instruction.origin,
                                }),
                            )
                            .map_err(fault)?;
                        callee.caller = if callee.data.original.lowering.is_none() {
                            instruction.origin.source()
                        } else {
                            frame.caller
                        };
                        if let Err(e) = semantics::reserve(&mut active, 1) {
                            self.state.leave(callee.counted);
                            return Err(fault(e));
                        }
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_call(callee.data.original, instruction.origin);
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
                                    .filter(|p| p.data.original.lowering.is_none())
                                    .nth(usize::from(frame.data.original.lowering.is_some()))
                                    .and_then(|p| p.caller)
                            },
                        );
                        semantics::instruction(self, &instruction.kind, site, &mut frame.data)
                            .map_err(|e| e.at(location, origin))?;
                        check(&frame.data, instruction).map_err(fault)?;
                    }
                    continue;
                }
                let terminator = &block.terminator;
                let location = mir_executor::Location {
                    function: frame.data.original.id,
                    block: block.original_block,
                    instruction: terminator.original_instruction,
                };
                let fault = |e: Fault| e.at(location, terminator.origin);
                match &terminator.kind {
                    T::Resolved { taken, edge } => {
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_branch(
                                frame.data.original,
                                frame.data.original.blocks[block.original_block.0]
                                    .terminator
                                    .if_condition,
                                *taken,
                            );
                        }
                        frame.block = frame.data.transfer(edge).map_err(fault)?;
                    }
                    T::Jump(edge) => frame.block = frame.data.transfer(edge).map_err(fault)?,
                    T::Branch {
                        condition,
                        then_edge,
                        else_edge,
                    } => {
                        let yes = frame
                            .data
                            .get(Operand::Value(*condition))
                            .and_then(|v| v.boolean().map_err(Into::into))
                            .map_err(fault)?;
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_branch(
                                frame.data.original,
                                frame.data.original.blocks[block.original_block.0]
                                    .terminator
                                    .if_condition,
                                yes,
                            );
                        }
                        frame.block = frame
                            .data
                            .transfer(if yes { then_edge } else { else_edge })
                            .map_err(fault)?;
                    }
                    T::External => {
                        return Err(fault(Fault::invalid("external call entered a local frame")));
                    }
                    T::Return(value) => {
                        let result = value
                            .map(|v| frame.data.get(v))
                            .transpose()
                            .map_err(fault)?;
                        match (&frame.data.original.return_type, &result) {
                            (ir::ReturnType::Void, None) => {}
                            (ir::ReturnType::Value(ty), Some(v)) => {
                                v.check(ty).map_err(Fault::from).map_err(fault)?
                            }
                            _ => return Err(fault(Fault::invalid("SSA return signature"))),
                        }
                        let finished = active.pop().unwrap();
                        self.state.leave(finished.counted);
                        if let Some(return_to) = finished.return_to {
                            return_to.resume(&mut active.last_mut().unwrap().data, result)?;
                        } else {
                            returned = result;
                        }
                        if let Some(trace) = &mut self.state.trace {
                            trace.mir_return(finished.data.original, terminator.origin);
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
        args: Vec<Value>,
        return_to: Option<semantics::ReturnTo<Operand>>,
    ) -> Result<Activation<'a>> {
        let function = match id {
            None => &self.program.main,
            Some(id) => self
                .program
                .functions
                .get(id.0)
                .ok_or_else(|| Fault::invalid("unknown SSA function"))?,
        };
        let original = match id {
            None => &self.program.original.main,
            Some(id) => self
                .program
                .original
                .functions
                .get(id.0)
                .ok_or_else(|| Fault::invalid("unknown SSA signature"))?,
        };
        if function.parameters.len() != args.len() {
            return Err(Fault::invalid("SSA argument count"));
        }
        let counted = self
            .state
            .enter(original, return_to.as_ref().and_then(|r| r.origin.source()))?;
        let result = (|| {
            // 暗黙入口を除いたcalleeの確保失敗をテストで注入できます。
            if id.is_some() {
                self.state.prepare_frame()?;
            }
            let mut frame = Frame {
                function,
                original,
                values: semantics::empty_values(function.values.len())?,
                slots: semantics::empty_values(original.locals.len())?,
            };
            for (parameter, value) in function.parameters.iter().zip(args) {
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
/// Only for a validated, side-effect-free compute function. Each lane gets its own frame.
pub(crate) fn compute_lane(
    program: &ssa::Program,
    id: ir::FunctionId,
    args: Vec<Value>,
) -> std::result::Result<Value, ExecutionError> {
    let mut out = Capture::default();
    let mut executor = Executor::new(program, &mut out);
    let result = executor
        .invoke(Some(id), args, |frame, i| {
            if let mir::InstructionKind::Assign {
                destination: Operand::Value(v),
                ..
            } = i.kind
                && let Some(Value::Number(crate::runtime::numeric::Number::F32(x))) =
                    &frame.values[v.0]
                && (!x.is_finite() || x.is_subnormal())
            {
                return Err(Fault::invalid(
                    "compute f32 intermediate outside normal or zero range",
                ));
            }
            Ok(())
        })
        .and_then(|v| v.ok_or_else(|| Fault::invalid("missing compute result")));
    result.map_err(|e| {
        error(
            program,
            mir_executor::finish(Err(e), executor.state).unwrap_err(),
        )
    })
}

struct Activation<'a> {
    function: &'a ssa::Function,
    data: Frame<'a>,
    block: mir::BlockId,
    next: usize,
    return_to: Option<semantics::ReturnTo<Operand>>,
    counted: bool,
    caller: Option<mir::SourceOrigin>,
}
impl<'o> Context<'o> for Executor<'_, 'o> {
    fn state(&mut self) -> &mut State<'o> {
        &mut self.state
    }
    fn types(&self) -> &[mir::TypeDefinition] {
        &self.program.original.types
    }
}
/// 起動対象を登録した接続と転送領域上限を明示して実行します。暗黙のOS接続は行いません。
pub fn run_with_processes<B: process::Backend>(
    program: &ssa::Program,
    processes: &mut process::Processes<B>,
    transfer_bytes: usize,
) -> std::result::Result<String, ExecutionError> {
    prepare(program)?
        .run_recorded(&mut Capture::default(), None, None, |state| {
            state.processes = Some(process_access::Connection {
                access: processes,
                available: transfer_bytes,
            });
        })
        .0
}

#[cfg(test)]
mod tests {
    use super::*;
    fn program(source: &str) -> ssa::Program {
        ssa::construct(&mir::lower(&crate::compile_to_ir(source).unwrap()).unwrap()).unwrap()
    }

    #[test]
    fn prepared_runs_restart_after_a_call_limit_failure_for_every_pass() {
        let source = r#"
            fn leaf(n:i64)->i64 { return n; }
            fn outer()->i64 {
                mut i:i64=0;
                while i<1 { x:i64=20+22; if true { print(x); } i=i+1; }
                return leaf(i);
            }
            print(outer());
        "#;
        let original = program(source);
        let optimized = ssa::Pass::ALL.map(|pass| pass.apply(&original).unwrap());
        for p in std::iter::once(&original).chain(optimized.iter().map(ssa::Optimized::program)) {
            let prepared = prepare(p).unwrap();
            let one = NonZeroU32::MIN;
            let two = NonZeroU32::new(2).unwrap();
            let failure = prepared.run_with_call_limit(one).unwrap_err();
            assert_eq!(failure, run_with_call_limit(p, one).unwrap_err());
            assert_eq!(failure.output(), "42\n");
            assert_eq!(failure.call_failure().unwrap().active().len(), 1);
            let site = failure.origin().unwrap().span;
            assert_eq!(&source[site.start()..site.end()], "leaf(i)");
            assert_eq!(prepared.run_with_call_limit(two).unwrap(), "42\n1\n");
            assert_eq!(prepared.run().unwrap(), "42\n1\n");
            assert_eq!(prepared.run_with_call_limit(one).unwrap_err(), failure);
        }
    }

    #[test]
    fn prepared_runs_preserve_heap_limits_and_diagnostics() {
        for source in [
            r#"print(1); print(concat("a","b"));"#,
            "print(1); a:[i64]=array_copy([1]); print(a);",
        ] {
            let mut p = program(source);
            p.original.string_heap_limit = 0;
            p.original.array_heap_limit = 0;
            let expected = run(&p).unwrap_err();
            assert_eq!(expected.output(), "1\n");
            assert_eq!(
                expected.runtime_failure().unwrap().code,
                crate::runtime::FailureCode::AllocationLimitExceeded
            );
            assert!(expected.location().is_some());
            let prepared = prepare(&p).unwrap();
            for _ in 0..2 {
                assert_eq!(prepared.run().unwrap_err(), expected);
            }
        }
    }

    #[test]
    fn prepared_io_preserves_events_and_rejects_invalid_ssa_before_io() {
        use crate::runtime::{RunResources, trace::Incomplete};
        #[cfg(not(any(windows, target_os = "linux")))]
        use process::configuration::OsBackend as Backend;
        #[cfg(target_os = "linux")]
        use process::linux::Linux as Backend;
        #[cfg(windows)]
        use process::windows::Windows as Backend;

        let mut p = program(
            r#"
            import "std:io" as io;
            fn echo()->void {
                match io::read_line(8) {
                    io::ReadLine::Line{text:text}=>{print(text);},
                    io::ReadLine::End{}=>{print("end");}
                }
                flush();
            }
            echo();
        "#,
        );
        let observe = |p: &ssa::Program, ready: Option<&PreparedProgram<'_>>, limit| {
            let mut input = input::Input::with_trace_limit("ok\n".as_bytes(), 4);
            let mut output = output::Output::with_trace_limit(Vec::new(), 4);
            let mut files = files::Files::<files::Directory>::unconfigured();
            let args = Arguments::unconfigured();
            let resources = RunResources::<_, Backend>::new(&mut files, &args, None);
            let options = RunOptions {
                // echo から標準モジュールの read_line へ入る分も数えます。
                call_depth_limit: NonZeroU32::new(2).unwrap(),
                trace_event_limit: Some(limit),
            };
            let (result, trace) = match ready {
                Some(prepared) => {
                    prepared.run_with_resources(&mut input, &mut output, resources, options)
                }
                None => run_with_resources(p, &mut input, &mut output, resources, options),
            };
            let trace = trace.unwrap();
            (
                result,
                trace.events().to_vec(),
                trace.incomplete(),
                input.events().to_vec(),
                output.events().to_vec(),
                output.into_inner(),
            )
        };
        let prepared = prepare(&p).unwrap();
        for limit in [1, 32] {
            let actual = observe(&p, Some(&prepared), limit);
            assert_eq!(actual, observe(&p, None, limit));
            let (result, events, incomplete, reads, writes, bytes) = actual;
            result.unwrap();
            assert!(!events.is_empty());
            assert_eq!(incomplete, (limit == 1).then_some(Incomplete::EventLimit));
            assert_eq!(reads.len(), 1);
            assert_eq!(writes.last().unwrap().operation, output::Operation::Flush);
            // read_line が保持した LF に、print が行末の LF を加える。
            assert_eq!(bytes, b"ok\n\n");
        }

        p.main.blocks.clear();
        let expected = prepare(&p).unwrap_err();
        assert!(matches!(expected.kind(), ErrorKind::Validation(_)));
        assert_eq!(run(&p).unwrap_err(), expected);
        let (result, events, incomplete, reads, writes, bytes) = observe(&p, None, 8);
        assert_eq!(result.unwrap_err(), expected);
        assert!(events.is_empty() && incomplete.is_none());
        assert!(reads.is_empty() && writes.is_empty() && bytes.is_empty());
    }

    #[test]
    fn self_edge_reads_all_arguments_before_binding() {
        use crate::{runtime::numeric::Number, types::IntegerType};
        let p =
            program("mut a:u8=10; mut b:u8=20; while a<b {c:u8=a; a=b; b=c;} print(a); print(b);");
        let (index, block) = p
            .main
            .blocks
            .iter()
            .enumerate()
            .find(|(_, b)| b.arguments.len() == 2)
            .unwrap();
        let [a, b] = block.arguments[..] else {
            panic!()
        };
        let mut frame = Frame {
            function: &p.main,
            original: &p.original.main,
            values: vec![None; p.main.values.len()],
            slots: vec![None; p.original.main.locals.len()],
        };
        frame
            .set(
                Operand::Value(a),
                Value::Number(Number::Integer(10, IntegerType::U8)),
            )
            .unwrap();
        frame
            .set(
                Operand::Value(b),
                Value::Number(Number::Integer(20, IntegerType::U8)),
            )
            .unwrap();
        let edge = ssa::Edge {
            target: mir::BlockId(index),
            arguments: vec![b, a],
        };
        for expected in [(20, 10), (10, 20), (20, 10)] {
            assert_eq!(frame.transfer(&edge).unwrap(), edge.target);
            assert_eq!(
                frame
                    .get(Operand::Value(a))
                    .unwrap()
                    .integer(IntegerType::U8)
                    .unwrap(),
                expected.0
            );
            assert_eq!(
                frame
                    .get(Operand::Value(b))
                    .unwrap()
                    .integer(IntegerType::U8)
                    .unwrap(),
                expected.1
            );
        }
    }
    #[test]
    fn injected_allocation_failures_keep_site_and_prior_output() {
        for (source, array, expected) in [
            (
                r#"print("before"); print(concat("a","b"));"#,
                false,
                r#"concat("a","b")"#,
            ),
            (
                r#"print("before"); a:[i64]=array_copy([1]); print(a);"#,
                true,
                "array_copy([1])",
            ),
        ] {
            let p = program(source);
            let mut captured = Capture::default();
            let mut executor = Executor::new(&p, &mut captured);
            if array {
                executor.state.arrays.fail_next_allocation();
            } else {
                executor.state.strings.fail_next_allocation();
            }
            let result = executor.entry();
            assert!(executor.state.arrays.is_empty());
            assert!(executor.state.strings.is_empty());
            let e = error(
                &p,
                mir_executor::finish(result, executor.state).unwrap_err(),
            );
            assert_eq!(
                e.runtime_failure().unwrap().code,
                crate::runtime::FailureCode::AllocationFailed
            );
            assert_eq!(e.output(), "before\n");
            let origin = e.origin().unwrap();
            assert_eq!(&source[origin.span.start()..origin.span.end()], expected);
            assert!(e.location().is_some());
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
            let p = program(source);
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
            let e = mir_executor::finish(result, executor.state).unwrap_err();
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
