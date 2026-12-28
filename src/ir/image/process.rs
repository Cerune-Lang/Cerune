//! Resolve the nominal types of the bundled process wrappers.
use super::{Scalar, ValueType};
use crate::runtime::task::{Operation, State};
use crate::types::IntegerType;
use crate::{
    ir::{Type, TypeDefinition, TypeId},
    source::{SourceId, SourceKind, SourceMap},
};
use serde::{Deserialize, Serialize};

fn module_id(sources: &SourceMap, module: &str) -> Option<SourceId> {
    sources.files().find_map(|file| {
        matches!(file.kind(), SourceKind::Standard { identifier, .. } if identifier == module)
            .then_some(file.id())
    })
}

fn definition<'a>(
    definitions: &'a [TypeDefinition],
    module: SourceId,
    name: &str,
) -> Result<&'a TypeDefinition, &'static str> {
    let qualified = crate::modules::qualified_name(module, name);
    definitions
        .iter()
        .find(|d| d.span.source_id() == module && d.name == qualified)
        .ok_or("missing standard process or task type")
}

pub(super) fn has_wrapper(sources: &SourceMap) -> bool {
    module_id(sources, "std:process::run").is_some()
}

#[derive(Clone, Copy)]
pub(super) struct Types {
    pub request: usize,
    pub outcome: usize,
}

const TASK_MODULE: &str = "std:process::task";
const SESSION_MODULE: &str = "std:process::session";

pub(super) fn has_task_wrapper(sources: &SourceMap) -> bool {
    module_id(sources, TASK_MODULE).is_some() || has_session_wrapper(sources)
}

pub(super) fn has_session_wrapper(sources: &SourceMap) -> bool {
    module_id(sources, SESSION_MODULE).is_some()
}

// Only an instruction crosses the save/load boundary. Job slots, grants and
// results belong to an execution. TCP uses different arguments and ownership.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Task {
    Start,
    Status,
    Wait,
    Cancel,
    Take,
    SessionStart,
    WaitLine,
    CloseStdin,
}

impl TryFrom<Operation> for Task {
    type Error = &'static str;

    fn try_from(operation: Operation) -> Result<Self, Self::Error> {
        Ok(match operation {
            Operation::ProcessStart => Self::Start,
            Operation::ProcessStatus => Self::Status,
            Operation::ProcessWait => Self::Wait,
            Operation::ProcessCancel => Self::Cancel,
            Operation::ProcessTake => Self::Take,
            Operation::ProcessSessionStart => Self::SessionStart,
            Operation::ProcessWaitLine => Self::WaitLine,
            Operation::ProcessCloseStdin => Self::CloseStdin,
            _ => return Err("images do not support TCP tasks"),
        })
    }
}

impl Task {
    pub(super) fn operation(self) -> Operation {
        match self {
            Self::Start => Operation::ProcessStart,
            Self::Status => Operation::ProcessStatus,
            Self::Wait => Operation::ProcessWait,
            Self::Cancel => Operation::ProcessCancel,
            Self::Take => Operation::ProcessTake,
            Self::SessionStart => Operation::ProcessSessionStart,
            Self::WaitLine => Operation::ProcessWaitLine,
            Self::CloseStdin => Operation::ProcessCloseStdin,
        }
    }

    pub(super) fn is_session(self) -> bool {
        matches!(self, Self::SessionStart | Self::WaitLine | Self::CloseStdin)
    }

    pub(super) fn module(self) -> &'static str {
        if self.is_session() {
            SESSION_MODULE
        } else {
            TASK_MODULE
        }
    }

    pub(super) fn intrinsic(self) -> &'static str {
        match self {
            Self::Start => "__cerune_process_task_start",
            Self::Status => "__cerune_process_task_status",
            Self::Wait => "__cerune_process_task_wait",
            Self::Cancel => "__cerune_process_task_cancel",
            Self::Take => "__cerune_process_task_take",
            Self::SessionStart => "__cerune_process_session_start",
            Self::WaitLine => "__cerune_process_session_wait_line",
            Self::CloseStdin => "__cerune_process_session_close_stdin",
        }
    }
}

// The three public wrappers forward their parameters to generated helpers.
// The helpers alone cannot detect two swapped u64 arguments in start().
pub(super) fn session_wrappers(sources: &SourceMap) -> Result<[(String, Task); 3], &'static str> {
    let module = module_id(sources, SESSION_MODULE).ok_or("missing process session module")?;
    Ok([
        ("start", Task::SessionStart),
        ("wait_line", Task::WaitLine),
        ("close_stdin", Task::CloseStdin),
    ]
    .map(|(name, task)| (crate::modules::qualified_name(module, name), task)))
}

pub(super) fn check_session_calls(
    program: &super::Program,
    sources: &SourceMap,
) -> Result<(), &'static str> {
    use crate::ir::{ExprKind as E, StatementKind as S};
    let functions = &program.function_definitions;
    for (name, task) in session_wrappers(sources)? {
        let f = functions
            .iter()
            .find(|f| f.name == name && f.lowering.is_none())
            .ok_or("missing process session wrapper")?;
        let Some(S::Binding { value, .. }) = f.body.first().map(|s| &s.kind) else {
            return Err("invalid process session wrapper");
        };
        let E::Call {
            function_id,
            arguments,
            ..
        } = &value.kind
        else {
            return Err("missing process session call");
        };
        let n = task.operation().arity();
        let helper = functions
            .get(function_id.0)
            .ok_or("missing process session helper")?;
        let call = helper.body.get(n).map(|s| &s.kind);
        if arguments.len() != n
            || f.parameters.len() != n
            || !arguments
                .iter()
                .zip(&f.parameters)
                .all(|(arg, param)| matches!(arg.kind, E::Variable { id, .. } if id == param.id))
            || helper.span != value.span
            || f.span.source_id() != helper.span.source_id()
            || f.span.start() > value.span.start()
            || value.span.end() > f.span.end()
            || !matches!(call, Some(S::Binding { value, .. })
                if matches!(value.kind, E::Task { operation, .. } if operation == task.operation()))
        {
            return Err("invalid process session call");
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) struct TaskTypes {
    process: Types,
    ticket: usize,
    state: usize,
    notification: Option<usize>,
}

impl TaskTypes {
    pub(super) fn restore(
        definitions: &[TypeDefinition],
        sources: &SourceMap,
    ) -> Result<Self, &'static str> {
        let process = Types::restore(definitions, sources)?;
        let module = module_id(sources, "std:task").ok_or("missing std:task types")?;
        let ticket = definition(definitions, module, "Ticket")?;
        let state = definition(definitions, module, "State")?;
        let variants = [
            State::Pending,
            State::Cancelling,
            State::Ready,
            State::Cancelled,
            State::Unknown,
            State::Busy,
            State::Unconfigured,
            State::Unavailable,
        ]
        .map(State::name);
        if !state
            .variants
            .as_ref()
            .is_some_and(|names| names == &variants)
            || !matches!(state.fields.as_slice(), [tag] if tag.name == "$tag" && tag.ty == Type::Integer(IntegerType::I64))
            || ticket.variants.is_some()
            || !matches!(ticket.fields.as_slice(), [id, status] if id.name == "id"
                && id.ty == Type::Integer(IntegerType::U64)
                && status.name == "state" && status.ty == Type::Named(state.id))
        {
            return Err("invalid task record layout");
        }
        let notification = if let Some(id) = module_id(sources, SESSION_MODULE) {
            let record = definition(definitions, id, "Notification")?;
            if record.variants.is_some()
                || !matches!(record.fields.as_slice(), [status, bytes]
                    if status.name == "state" && status.ty == Type::Named(state.id)
                    && bytes.name == "bytes" && bytes.ty == super::byte_array()?.ir())
            {
                return Err("invalid session notification layout");
            }
            Some(record.id.0)
        } else {
            None
        };
        Ok(Self {
            notification,
            process,
            ticket: ticket.id.0,
            state: state.id.0,
        })
    }

    // The first argument and return type carry all nominal type IDs.
    // The two additional session.start limits are always u64.
    pub(super) fn signature(self, task: Task) -> Result<(ValueType, usize), &'static str> {
        let id = Scalar::Integer(IntegerType::U64).into();
        Ok(match task {
            Task::Start | Task::SessionStart => (
                ValueType::Record {
                    record: self.process.request,
                },
                self.ticket,
            ),
            Task::Take => (id, self.process.outcome),
            Task::WaitLine => (id, self.notification.ok_or("missing session notification")?),
            Task::Status | Task::Wait | Task::Cancel | Task::CloseStdin => (id, self.state),
        })
    }
}

impl Types {
    pub(super) fn restore(
        definitions: &[TypeDefinition],
        sources: &SourceMap,
    ) -> Result<Self, &'static str> {
        let module = module_id(sources, "std:process").ok_or("missing std:process types")?;
        let request = definition(definitions, module, "Request")?.id.0;
        let outcome = definition(definitions, module, "Outcome")?.id.0;
        crate::runtime::process::language_values::validate_layouts(
            definitions,
            TypeId(request),
            TypeId(outcome),
        )
        .map_err(|_| "invalid process record layout")?;
        // A matching field layout alone does not identify a bundled type.
        for def in definitions.iter().filter(|d| d.span.source_id() == module) {
            for field in &def.fields {
                if let crate::ir::Type::Named(id) = field.ty
                    && definitions
                        .get(id.0)
                        .is_none_or(|d| d.span.source_id() != module)
                {
                    return Err("foreign type in process record");
                }
            }
        }
        Ok(Self { request, outcome })
    }
}
