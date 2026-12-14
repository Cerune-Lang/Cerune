//! 実行中に通った箇所を順番に保持します。
pub mod file;
use crate::{
    ir::{FunctionId, NodeId},
    runtime::RuntimeFailure,
    source::Span,
};

/// 呼出し式・条件式・return文の位置。暗黙のmain呼出しと末尾復帰では関数宣言を指します。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub node: Option<NodeId>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Call {
        function: FunctionId,
        site: Site,
    },
    Branch {
        taken: bool,
        site: Site,
    },
    Return {
        function: FunctionId,
        site: Site,
    },
    Stop(RuntimeFailure),
    /// A source operation rejected by the host or the call-depth check.
    HostStop {
        operation: &'static str,
        code: &'static str,
        site: Site,
    },
    Database(DatabaseEvent),
    Ffi(super::ffi::Report),
    FfiBytes(super::ffi::ByteReport),
    Tcp(super::net::Report),
    Clock {
        ns: u64,
        site: Site,
    },
    Task(super::task::Report),
}

// A failed host operation can leave source calls active. Keep only the
// operation, reason and source site. Neither data nor OS messages enter a log.
pub(crate) enum HostFailure {
    File(super::files::Operation, super::files::Code),
    Input(super::input::Code),
    Output(super::output::Operation),
    Argument(super::arguments::Code, bool),
    Depth,
    Database,
}
impl HostFailure {
    pub(crate) fn at(self, node: NodeId, span: Span) -> Event {
        let (operation, code) = match self {
            Self::File(op, code) => (op.name(), code.name()),
            Self::Input(code) => ("read-line", code.name()),
            Self::Output(super::output::Operation::Write) => ("write", "write-failed"),
            Self::Output(super::output::Operation::Flush) => ("flush", "flush-failed"),
            Self::Argument(code, indexed) => (if indexed { "get" } else { "count" }, code.name()),
            Self::Depth => ("call", "depth-limit"),
            Self::Database => ("db.run", "unconfigured"),
        };
        Event::HostStop {
            operation,
            code,
            site: Site {
                node: Some(node),
                span,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatabaseEvent {
    Statement {
        site: Site,
        index: usize,
        sql_sha256: Option<[u8; 64]>,
        progress: StatementProgress,
    },
    Transaction {
        site: Site,
        requested_statements: usize,
        transaction: super::db::Transaction,
        failure: Option<super::db::Failure>,
        rollback_failure: Option<super::db::Failure>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StatementProgress {
    pub completed: bool,
    pub parameters: usize,
    pub changed_rows: u64,
    pub rows: usize,
    pub cells: usize,
    pub result_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Incomplete {
    EventLimit,
    AllocationFailed,
}

/// events()[0]が最初の出来事。関数名は同じコンパイルのFunctionIdから取得します。
#[derive(Debug)]
pub struct Trace(BoundedEvents<Event>);
impl Trace {
    pub(crate) fn new(limit: usize) -> Self {
        Self(BoundedEvents::new(limit))
    }
    pub(crate) fn record(&mut self, event: Event) {
        self.0.record(event);
    }
    #[cfg(feature = "sqlite")]
    pub(crate) fn record_database(
        &mut self,
        origin: super::output::Origin,
        report: &super::db::Report,
    ) {
        self.0.record_database(origin, report);
    }
    pub fn events(&self) -> &[Event] {
        self.0.events()
    }
    pub fn incomplete(&self) -> Option<Incomplete> {
        self.0.incomplete()
    }
}

/// 実行器はEvent、WATホストは記録箇所の番号を実行順に保持します。
#[derive(Debug)]
pub struct BoundedEvents<T> {
    events: Vec<T>,
    limit: usize,
    incomplete: Option<Incomplete>,
}
impl<T> BoundedEvents<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            events: Vec::new(),
            limit,
            incomplete: None,
        }
    }
    pub fn events(&self) -> &[T] {
        &self.events
    }
    pub fn incomplete(&self) -> Option<Incomplete> {
        self.incomplete
    }
    pub fn record(&mut self, event: T) {
        if self.incomplete.is_some() {
            return;
        }
        if self.events.len() == self.limit {
            self.incomplete = Some(Incomplete::EventLimit);
        } else if self.events.try_reserve(1).is_err() {
            self.incomplete = Some(Incomplete::AllocationFailed);
        } else {
            self.events.push(event);
        }
    }
}

impl From<DatabaseEvent> for Event {
    fn from(event: DatabaseEvent) -> Self {
        Self::Database(event)
    }
}

#[cfg(feature = "sqlite")]
impl<T: From<DatabaseEvent>> BoundedEvents<T> {
    pub fn record_database(&mut self, origin: super::output::Origin, report: &super::db::Report) {
        for event in database_events(origin, report) {
            if self.incomplete().is_some() {
                break;
            }
            self.record(event.into());
        }
    }
}

#[cfg(feature = "sqlite")]
pub(crate) fn database_events(
    origin: super::output::Origin,
    report: &super::db::Report,
) -> impl Iterator<Item = DatabaseEvent> + '_ {
    let site = Site {
        node: Some(origin.node_id),
        span: origin.span,
    };
    report
        .statements
        .iter()
        .enumerate()
        .map(move |(index, statement)| DatabaseEvent::Statement {
            site,
            index,
            sql_sha256: statement
                .sql_sha256
                .as_ref()
                .and_then(|hex| hex.as_bytes().try_into().ok()),
            progress: StatementProgress {
                completed: statement.completed,
                parameters: statement.parameters,
                changed_rows: statement.changed_rows,
                rows: statement.rows,
                cells: statement.cells,
                result_bytes: statement.result_bytes,
            },
        })
        .chain(std::iter::once(DatabaseEvent::Transaction {
            site,
            requested_statements: report.requested_statements,
            transaction: report.transaction,
            failure: report.failure,
            rollback_failure: report.rollback_failure,
        }))
}
