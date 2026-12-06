//! Values, source locations and outcomes shared by database execution routes.
use super::output::Origin;
use serde::{Deserialize, Serialize};

#[cfg(feature = "sqlite")]
pub mod sqlite;

#[derive(Debug, Clone, PartialEq)]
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

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    pub read: bool,
    pub write: bool,
    pub ddl: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    Validate,
    Begin,
    Prepare,
    Bind,
    Step,
    Decode,
    Materialize,
    Commit,
    Rollback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    Disabled,
    Limit,
    InvalidSql,
    ParameterCount,
    InvalidReal,
    InvalidText,
    PermissionDenied,
    WorkLimit,
    AllocationFailed,
    Busy,
    Constraint,
    Engine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    Read,
    Write,
    Ddl,
    Attach,
    Pragma,
    Extension,
    Transaction,
    Function,
    Other,
}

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
