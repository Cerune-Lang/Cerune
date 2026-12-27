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

pub(super) const TASK_MODULE: &str = "std:process::task";

pub(super) fn has_task_wrapper(sources: &SourceMap) -> bool {
    module_id(sources, TASK_MODULE).is_some()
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
            Operation::ProcessSessionStart
            | Operation::ProcessWaitLine
            | Operation::ProcessCloseStdin => return Err("images do not support process sessions"),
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
        }
    }

    pub(super) fn intrinsic(self) -> &'static str {
        match self {
            Self::Start => "__cerune_process_task_start",
            Self::Status => "__cerune_process_task_status",
            Self::Wait => "__cerune_process_task_wait",
            Self::Cancel => "__cerune_process_task_cancel",
            Self::Take => "__cerune_process_task_take",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct TaskTypes {
    process: Types,
    ticket: usize,
    state: usize,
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
        Ok(Self {
            process,
            ticket: ticket.id.0,
            state: state.id.0,
        })
    }

    pub(super) fn signature(self, task: Task) -> (ValueType, usize) {
        let id = Scalar::Integer(IntegerType::U64).into();
        match task {
            Task::Start => (
                ValueType::Record {
                    record: self.process.request,
                },
                self.ticket,
            ),
            Task::Take => (id, self.process.outcome),
            Task::Status | Task::Wait | Task::Cancel => (id, self.state),
        }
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
