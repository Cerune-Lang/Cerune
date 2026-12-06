//! Values, source locations and outcomes shared by database execution routes.
use super::output::Origin;
use serde::{Deserialize, Serialize};

#[cfg(feature = "sqlite-c-abi")]
pub mod abi;
#[cfg(feature = "sqlite")]
pub mod sqlite;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

pub struct Statement<'a> {
    pub sql: &'a str,
    pub parameters: &'a [Value],
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Commit,
    Rollback,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    pub read: bool,
    pub write: bool,
    pub ddl: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub statements: usize,
    pub sql_bytes: usize,
    pub parameters: usize,
    pub parameter_bytes: usize,
    pub rows: usize,
    pub cells: usize,
    pub result_bytes: usize,
    /// Upper bound on SQLite progress callbacks at 100 VM instructions each.
    pub work_units: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transaction {
    NotStarted,
    Committed,
    RolledBack,
    Unknown,
}

// Use the same labels in JSON reports and std:db::Failure on every route.
macro_rules! labels {
    ($ty:ident { $( $variant:ident => $label:literal ),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
        pub enum $ty { $( #[serde(rename = $label)] $variant ),+ }
        impl $ty {
            pub const LABELS: &'static [&'static str] = &[$($label),+];
            #[cfg(feature = "sqlite")]
            pub fn label(self) -> &'static str {
                match self { $( Self::$variant => $label ),+ }
            }
        }
    };
}
labels! { Phase {
    Validate => "validate",
    Begin => "begin",
    Prepare => "prepare",
    Bind => "bind",
    Step => "step",
    Decode => "decode",
    Materialize => "materialize",
    Commit => "commit",
    Rollback => "rollback",
} }

labels! { Code {
    Disabled => "disabled",
    Limit => "limit",
    InvalidSql => "invalid-sql",
    ParameterCount => "parameter-count",
    InvalidReal => "invalid-real",
    InvalidText => "invalid-text",
    PermissionDenied => "permission-denied",
    WorkLimit => "work-limit",
    AllocationFailed => "allocation-failed",
    Busy => "busy",
    Constraint => "constraint",
    Engine => "engine",
} }

labels! { Permission {
    Read => "read",
    Write => "write",
    Ddl => "ddl",
    Attach => "attach",
    Pragma => "pragma",
    Extension => "extension",
    Transaction => "transaction",
    Function => "function",
    Other => "other",
} }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Failure {
    pub statement: Option<usize>,
    pub phase: Phase,
    pub code: Code,
    pub sqlite_extended_code: Option<i32>,
    pub denied: Option<Permission>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct StatementReport {
    pub sql_sha256: Option<String>,
    pub completed: bool,
    pub changed_rows: u64,
    pub node_id: usize,
    pub source_id: usize,
    pub start: usize,
    pub end: usize,
    pub parameters: usize,
    pub rows: usize,
    pub cells: usize,
    pub result_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
enum ReportSchema {
    #[serde(rename = "cerune-db-report-v1")]
    V1,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Report {
    schema: ReportSchema,
    pub requested_statements: usize,
    pub transaction: Transaction,
    pub statements: Vec<StatementReport>,
    pub failure: Option<Failure>,
    pub rollback_failure: Option<Failure>,
}

/// One outer entry per completed statement, then rows in SQLite step order and cells in column order.
pub struct Outcome<T = Vec<Vec<Value>>> {
    pub results: Vec<T>,
    pub report: Report,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterializeError {
    Limit,
    AllocationFailed,
}

#[cfg(feature = "sqlite")]
pub(crate) mod language_values;
