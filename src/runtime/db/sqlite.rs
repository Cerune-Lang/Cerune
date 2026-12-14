//! SQLite adapter for an explicitly opened database. Each call owns one transaction.
use super::*;
use rusqlite::{
    Connection, OpenFlags, PrepFlags,
    config::DbConfig,
    ffi,
    hooks::{AuthAction as Action, AuthContext, Authorization},
    types::{Assign, ValueRef},
};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

pub fn open_config_file(path: &Path) -> Result<Database, String> {
    open_requested_config_file(path, None)
}

/// Apply the application's reviewed operations before selecting the SQLite open flags.
pub fn open_requested_config_file(
    path: &Path,
    requested: Option<Permissions>,
) -> Result<Database, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(65_537).read_to_end(&mut bytes))
        .map_err(|_| "db-config-v1: cannot read configuration")?;
    open_requested_config(&bytes, requested)
}

pub fn open_config(bytes: &[u8]) -> Result<Database, String> {
    open_requested_config(bytes, None)
}

fn open_requested_config(bytes: &[u8], requested: Option<Permissions>) -> Result<Database, String> {
    use std::path::PathBuf;
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Config {
        schema: String,
        path: PathBuf,
        permissions: Permissions,
        limits: Limits,
    }
    if bytes.len() > 65_536 {
        return Err("db-config-v1: configuration exceeds 64 KiB".into());
    }
    let c: Config =
        serde_json::from_slice(bytes).map_err(|_| "db-config-v1: invalid configuration")?;
    if c.schema != "cerune-sqlite-config-v1" {
        return Err("db-config-v1: unsupported schema".into());
    }
    let permissions = match requested {
        Some(app) => Permissions {
            read: app.read && c.permissions.read,
            write: app.write && c.permissions.write,
            ddl: app.ddl && c.permissions.ddl,
        },
        None => c.permissions,
    };
    Database::open_existing(&c.path, permissions, c.limits).map_err(|_| {
        "db-config-v1: expected an accessible existing database at an absolute path".into()
    })
}

pub struct Database {
    pub(super) include_in_trace: bool,
    conn: Option<Connection>,
    limits: Limits,
    control: Arc<AtomicBool>,
    work: Arc<AtomicU32>,
    denied: Arc<Mutex<Option<Permission>>>,
}

/// Records the same validation result for in-memory and streamed SQL requests.
pub struct RequestCheck {
    remaining: Limits,
    report: Report,
}
impl RequestCheck {
    fn new(limits: Limits, count: usize) -> Self {
        Self {
            remaining: limits,
            report: Report {
                schema: ReportSchema::V1,
                requested_statements: count,
                transaction: Transaction::NotStarted,
                statements: Vec::new(),
                failure: (count > limits.statements).then(|| failure(Phase::Validate, Code::Limit)),
                rollback_failure: None,
            },
        }
    }
    pub fn failed(&self) -> bool {
        self.report.failure.is_some()
    }
    pub fn into_report(self) -> Report {
        self.report
    }
    fn reject(&mut self, code: Code) -> bool {
        self.report.failure = Some(Failure {
            statement: self.report.statements.len().checked_sub(1),
            ..failure(Phase::Validate, code)
        });
        false
    }
    /// Check the SQL length before the host asks for any bytes.
    pub fn statement(&mut self, origin: Origin, sql_bytes: usize, parameters: usize) -> bool {
        if self.failed() {
            return false;
        }
        let span = origin.span;
        self.report.statements.push(StatementReport {
            sql_sha256: None,
            completed: false,
            changed_rows: 0,
            node_id: origin.node_id.0,
            source_id: span.source_id().index(),
            start: span.start(),
            end: span.end(),
            parameters,
            rows: 0,
            cells: 0,
            result_bytes: 0,
        });
        let Some(left) = self.remaining.sql_bytes.checked_sub(sql_bytes) else {
            return self.reject(Code::Limit);
        };
        self.remaining.sql_bytes = left;
        true
    }
    /// Validate the SQL text before allowing storage for the declared parameters.
    pub fn sql(&mut self, sql: &str) -> bool {
        if self.failed() {
            return false;
        }
        let Some(stats) = self.report.statements.last_mut() else {
            return self.reject(Code::InvalidSql);
        };
        stats.sql_sha256 = Some(
            Sha256::digest(sql.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        );
        if sql.contains('\0') || sql.trim().is_empty() {
            return self.reject(Code::InvalidSql);
        }
        let Some(left) = self.remaining.parameters.checked_sub(stats.parameters) else {
            return self.reject(Code::Limit);
        };
        self.remaining.parameters = left;
        true
    }
    pub fn parameter(&mut self, bytes: usize, is_nan: bool) -> bool {
        if self.failed() {
            return false;
        }
        if is_nan {
            return self.reject(Code::InvalidReal);
        }
        let Some(left) = self.remaining.parameter_bytes.checked_sub(bytes) else {
            return self.reject(Code::Limit);
        };
        self.remaining.parameter_bytes = left;
        true
    }
}

fn failure(phase: Phase, code: Code) -> Failure {
    Failure {
        statement: None,
        phase,
        code,
        sqlite_extended_code: None,
        denied: None,
    }
}
fn engine(phase: Phase, error: rusqlite::Error) -> Failure {
    let extended = match &error {
        rusqlite::Error::SqlInputError { error, .. } => Some(error.extended_code.get()),
        _ => error.sqlite_extended_error_code(),
    };
    let code = match extended.map(|c| c & 255) {
        Some(ffi::SQLITE_AUTH | ffi::SQLITE_READONLY | ffi::SQLITE_PERM) => Code::PermissionDenied,
        Some(ffi::SQLITE_INTERRUPT) => Code::WorkLimit,
        Some(ffi::SQLITE_BUSY | ffi::SQLITE_LOCKED) => Code::Busy,
        Some(ffi::SQLITE_CONSTRAINT) => Code::Constraint,
        Some(ffi::SQLITE_TOOBIG) => Code::Limit,
        Some(ffi::SQLITE_ERROR) if phase == Phase::Prepare => Code::InvalidSql,
        _ if matches!(
            error,
            rusqlite::Error::Empty | rusqlite::Error::MultipleStatement
        ) =>
        {
            Code::InvalidSql
        }
        _ => Code::Engine,
    };
    Failure {
        sqlite_extended_code: extended,
        ..failure(phase, code)
    }
}

fn required(action: Action<'_>) -> Permission {
    match action {
        Action::Read { .. } | Action::Select | Action::Recursive => Permission::Read,
        Action::Insert { table_name }
        | Action::Delete { table_name }
        | Action::Update { table_name, .. } => {
            if matches!(table_name, "sqlite_master" | "sqlite_schema") {
                Permission::Ddl
            } else {
                Permission::Write
            }
        }
        Action::CreateTable { .. }
        | Action::CreateIndex { .. }
        | Action::DropIndex { .. }
        | Action::CreateTrigger { .. }
        | Action::DropTrigger { .. }
        | Action::CreateView { .. }
        | Action::DropView { .. }
        | Action::DropTable { .. }
        | Action::AlterTable { .. } => Permission::Ddl,
        Action::Attach { .. } | Action::Detach { .. } => Permission::Attach,
        Action::Pragma { .. } => Permission::Pragma,
        Action::Transaction { .. } | Action::Savepoint { .. } => Permission::Transaction,
        Action::Function { function_name }
            if function_name.eq_ignore_ascii_case("load_extension") =>
        {
            Permission::Extension
        }
        Action::Function { .. } => Permission::Function,
        _ => Permission::Other,
    }
}

fn authorize(
    context: AuthContext<'_>,
    rights: Permissions,
    internal: bool,
    denied: &Mutex<Option<Permission>>,
) -> Authorization {
    let catalog = |name: &str| matches!(name, "sqlite_master" | "sqlite_schema");
    let allowed = context.database_name.is_none_or(|name| name == "main")
        && match context.action {
            Action::Transaction { .. } => internal,
            Action::Select | Action::Recursive => rights.read,
            Action::Read { table_name, .. } => rights.read || (rights.ddl && catalog(table_name)),
            Action::Insert { table_name }
            | Action::Update { table_name, .. }
            | Action::Delete { table_name } => {
                if catalog(table_name) {
                    rights.ddl
                } else {
                    rights.write
                }
            }
            Action::CreateTable { .. } | Action::CreateIndex { .. } | Action::DropIndex { .. } => {
                rights.ddl
            }
            Action::Function { function_name } => matches!(
                function_name.to_ascii_lowercase().as_str(),
                "abs"
                    | "avg"
                    | "coalesce"
                    | "count"
                    | "hex"
                    | "ifnull"
                    | "length"
                    | "max"
                    | "min"
                    | "nullif"
                    | "round"
                    | "substr"
                    | "sum"
                    | "total"
                    | "typeof"
            ),
            _ => false,
        };
    if allowed {
        Authorization::Allow
    } else {
        *denied.lock().expect("database authorization") = Some(required(context.action));
        Authorization::Deny
    }
}

impl Database {
    pub fn open_existing(
        path: &Path,
        rights: Permissions,
        limits: Limits,
    ) -> rusqlite::Result<Self> {
        if !path.is_absolute() {
            return Err(rusqlite::Error::InvalidPath(path.to_owned()));
        }
        let access = if rights.write || rights.ddl {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        Self::configure(
            Connection::open_with_flags(path, access | OpenFlags::SQLITE_OPEN_NOFOLLOW)?,
            rights,
            limits,
        )
    }

    pub fn memory(rights: Permissions, limits: Limits) -> rusqlite::Result<Self> {
        Self::configure(Connection::open_in_memory()?, rights, limits)
    }

    fn configure(
        mut conn: Connection,
        rights: Permissions,
        limits: Limits,
    ) -> rusqlite::Result<Self> {
        use rusqlite::limits::Limit::*;
        conn.busy_timeout(Duration::ZERO)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY")?;
        let as_limit = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        conn.set_limit(SQLITE_LIMIT_ATTACHED, 0)?;
        conn.set_limit(SQLITE_LIMIT_VARIABLE_NUMBER, as_limit(limits.parameters))?;
        conn.set_limit(
            SQLITE_LIMIT_LENGTH,
            as_limit(limits.parameter_bytes.max(limits.result_bytes).max(4096)),
        )?;
        conn.set_limit(SQLITE_LIMIT_SQL_LENGTH, as_limit(limits.sql_bytes.max(32)))?;
        let control = Arc::new(AtomicBool::new(false));
        let trusted = Arc::clone(&control);
        let denied = Arc::new(Mutex::new(None));
        let detail = Arc::clone(&denied);
        conn.authorizer(Some(move |ctx: AuthContext<'_>| {
            authorize(ctx, rights, trusted.load(Ordering::Relaxed), &detail)
        }))?;
        let work = Arc::new(AtomicU32::new(0));
        let remaining = Arc::clone(&work);
        let trusted = Arc::clone(&control);
        conn.progress_handler(
            100,
            Some(move || {
                !trusted.load(Ordering::Relaxed)
                    && remaining
                        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                        .is_err()
            }),
        )?;
        Ok(Self {
            conn: Some(conn),
            include_in_trace: false,
            limits,
            control,
            work,
            denied,
        })
    }

    fn control(&self, sql: &'static str, phase: Phase) -> Result<(), Failure> {
        let conn = self
            .conn
            .as_ref()
            .ok_or_else(|| failure(phase, Code::Disabled))?;
        self.control.store(true, Ordering::Relaxed);
        let result = conn.execute_batch(sql);
        self.control.store(false, Ordering::Relaxed);
        result.map_err(|e| engine(phase, e))
    }

    /// Validate the lengths of a request before copying it from a guest.
    /// Include statement metadata and transaction outcomes in an attached execution trace.
    pub fn set_trace_enabled(&mut self, enabled: bool) {
        self.include_in_trace = enabled;
    }

    pub fn check_request(&self, count: usize) -> RequestCheck {
        RequestCheck::new(self.limits, count)
    }

    pub fn execute(&mut self, statements: &[Statement<'_>], finish: Finish) -> Outcome {
        self.execute_with_results(statements, finish, |_, rows| Ok(rows))
    }

    /// Convert each statement's rows while the transaction is open. Only converted
    /// results enter the outcome. A conversion failure rolls back earlier writes.
    pub fn execute_with_results<T>(
        &mut self,
        statements: &[Statement<'_>],
        finish: Finish,
        mut convert: impl FnMut(Origin, Vec<Vec<Value>>) -> Result<T, MaterializeError>,
    ) -> Outcome<T> {
        let mut check = self.check_request(statements.len());
        for statement in statements {
            if !check.statement(
                statement.origin,
                statement.sql.len(),
                statement.parameters.len(),
            ) || !check.sql(statement.sql)
            {
                break;
            }
            for value in statement.parameters {
                let bytes = match value {
                    Value::Null => 0,
                    Value::Integer(_) | Value::Real(_) => 8,
                    Value::Text(s) => s.len(),
                    Value::Blob(b) => b.len(),
                };
                if !check.parameter(bytes, matches!(value, Value::Real(x) if x.is_nan())) {
                    break;
                }
            }
            if check.failed() {
                break;
            }
        }
        let mut outcome = Outcome {
            results: Vec::new(),
            report: check.into_report(),
        };
        let report = &mut outcome.report;
        if report.failure.is_some() {
            return outcome;
        }
        self.work.store(self.limits.work_units, Ordering::Relaxed);
        if let Err(e) = self.control("BEGIN", Phase::Begin) {
            report.failure = Some(e);
            return outcome;
        }
        let mut available = self.limits;
        for (i, (statement, stats)) in statements.iter().zip(&mut report.statements).enumerate() {
            self.denied.lock().expect("database authorization").take();
            let conn = self.conn.as_ref().expect("active transaction");
            let before = conn.total_changes();
            let rows = execute_one(conn, statement, stats, &mut available);
            stats.changed_rows = conn.total_changes() - before;
            let result = rows.and_then(|rows| {
                // If an embedding unwinds during conversion, release the transaction
                // before it can catch the panic and reuse the connection.
                let converted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    convert(statement.origin, rows)
                }));
                match converted {
                    Ok(result) => result.map_err(|error| {
                        let code = match error {
                            MaterializeError::Limit => Code::Limit,
                            MaterializeError::AllocationFailed => Code::AllocationFailed,
                        };
                        failure(Phase::Materialize, code)
                    }),
                    Err(panic) => {
                        if self.control("ROLLBACK", Phase::Rollback).is_err() {
                            self.conn.take();
                        }
                        std::panic::resume_unwind(panic)
                    }
                }
            });
            match result {
                Ok(rows) => {
                    stats.completed = true;
                    outcome.results.push(rows);
                }
                Err(e) => {
                    let denied = self.denied.lock().expect("database authorization").take();
                    report.failure = Some(Failure {
                        statement: Some(i),
                        denied,
                        code: if denied.is_some() {
                            Code::PermissionDenied
                        } else {
                            e.code
                        },
                        ..e
                    });
                    break;
                }
            }
        }
        if report.failure.is_none() && finish == Finish::Commit {
            match self.control("COMMIT", Phase::Commit) {
                Ok(()) => {
                    report.transaction = Transaction::Committed;
                    return outcome;
                }
                Err(e) => report.failure = Some(e),
            }
        }
        if self
            .conn
            .as_ref()
            .expect("active connection")
            .is_autocommit()
        {
            // A failed statement can roll back the transaction itself. A failed COMMIT
            // followed by autocommit does not establish the durable outcome.
            report.transaction = if report.failure.is_some_and(|f| f.phase == Phase::Commit) {
                Transaction::Unknown
            } else {
                Transaction::RolledBack
            };
        } else {
            match self.control("ROLLBACK", Phase::Rollback) {
                Ok(()) => report.transaction = Transaction::RolledBack,
                Err(e) => {
                    report.rollback_failure = Some(e);
                    report.transaction = Transaction::Unknown;
                }
            }
        }
        if report.transaction == Transaction::Unknown {
            self.conn.take();
        }
        outcome
    }
}

impl<'a> From<&'a Value> for ValueRef<'a> {
    fn from(value: &'a Value) -> Self {
        match value {
            Value::Null => ValueRef::Null,
            Value::Integer(n) => ValueRef::Integer(*n),
            Value::Real(n) => ValueRef::Real(*n),
            Value::Text(s) => ValueRef::Text(s.as_bytes()),
            Value::Blob(b) => ValueRef::Blob(b),
        }
    }
}

impl rusqlite::ToSql for Value {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        ValueRef::from(self).to_sql(target)
    }
}

fn execute_one(
    conn: &Connection,
    input: &Statement<'_>,
    stats: &mut StatementReport,
    available: &mut Limits,
) -> Result<Vec<Vec<Value>>, Failure> {
    // Batch uses SQLite's parser to find the next statement, including across SQL comments
    // and quoted semicolons. Check the tail before stepping the first statement.
    if input.sql.contains(';') {
        use rusqlite::fallible_iterator::FallibleIterator;
        let mut batch = rusqlite::Batch::new(conn, input.sql);
        if batch
            .next()
            .map_err(|e| engine(Phase::Prepare, e))?
            .is_none()
            || batch
                .next()
                .map_err(|e| engine(Phase::Prepare, e))?
                .is_some()
        {
            return Err(failure(Phase::Prepare, Code::InvalidSql));
        }
    }
    let mut statement = conn
        .prepare_with_flags(input.sql, PrepFlags::SQLITE_PREPARE_NO_VTAB)
        .map_err(|e| engine(Phase::Prepare, e))?;
    if statement.parameter_count() != input.parameters.len() {
        return Err(failure(Phase::Bind, Code::ParameterCount));
    }
    for (index, value) in input.parameters.iter().enumerate() {
        statement
            .raw_bind_parameter(index + 1, value)
            .map_err(|e| engine(Phase::Bind, e))?;
    }
    let columns = statement.column_count();
    let mut cursor = statement.raw_query();
    let mut rows = Vec::new();
    let limit = || failure(Phase::Decode, Code::Limit);
    while let Some(row) = cursor.next().map_err(|e| engine(Phase::Step, e))? {
        available.rows = available.rows.checked_sub(1).ok_or_else(limit)?;
        available.cells = available.cells.checked_sub(columns).ok_or_else(limit)?;
        let mut cells = Vec::with_capacity(columns);
        for i in 0..columns {
            let value = row.get_ref(i).map_err(|e| engine(Phase::Decode, e))?;
            let bytes = match value {
                ValueRef::Null => 0,
                ValueRef::Integer(_) | ValueRef::Real(_) => 8,
                ValueRef::Text(b) | ValueRef::Blob(b) => b.len(),
            };
            available.result_bytes = available
                .result_bytes
                .checked_sub(bytes)
                .ok_or_else(limit)?;
            cells.push(match value {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) => Value::Integer(n),
                ValueRef::Real(n) => Value::Real(n),
                ValueRef::Text(b) => Value::Text(
                    std::str::from_utf8(b)
                        .map_err(|_| failure(Phase::Decode, Code::InvalidText))?
                        .to_owned(),
                ),
                ValueRef::Blob(b) => Value::Blob(b.to_owned()),
            });
            stats.result_bytes += bytes;
        }
        stats.rows += 1;
        stats.cells += cells.len();
        rows.push(cells);
    }
    Ok(rows)
}
