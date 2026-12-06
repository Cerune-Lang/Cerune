//! C callers borrow parameters for one call and copy each result before SQLite commits.
use super::{
    Failure, Finish, MaterializeError, Permission, Report, Statement, Transaction, Value,
    sqlite::{Database, open_config},
};
use crate::{
    ir::NodeId,
    runtime::output::Origin,
    source::{SourceId, Span},
};
use std::{ffi::c_void, ptr, slice, str};

pub struct Context {
    database: Database,
    report: Option<(Origin, Report)>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Bytes {
    data: *const u8,
    length: usize,
}
impl Bytes {
    fn borrowed(bytes: &[u8]) -> Self {
        Self {
            data: bytes.as_ptr(),
            length: bytes.len(),
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Cell {
    tag: u32,
    integer: i64,
    real: f64,
    bytes: Bytes,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Row {
    cells: *const Cell,
    count: usize,
}
#[repr(C)]
pub struct Sql {
    sql: Bytes,
    parameters: Row,
}
#[repr(C)]
pub struct Site {
    node: usize,
    source: usize,
    start: usize,
    end: usize,
}
#[repr(C)]
pub struct FailureRecord {
    present: u32,
    phase: Bytes,
    reason: Bytes,
    denied: Bytes,
    statement: i64,
    sqlite_code: i64,
}
#[repr(C)]
pub struct ResultRecord {
    transaction: u32,
    failure: FailureRecord,
    rollback_failure: FailureRecord,
}
pub type RowsFn = extern "C" fn(*mut c_void, usize, *const Row, usize) -> u32;
pub type ReportFn = extern "C" fn(*mut c_void, Bytes);

// The caller owns the pointed-to storage and keeps it alive for the entire call.
unsafe fn borrowed<'a, T>(data: *const T, count: usize) -> Result<&'a [T], u32> {
    if count == 0 {
        return Ok(&[]);
    }
    if data.is_null() || !data.is_aligned() || count > (isize::MAX as usize) / size_of::<T>() {
        return Err(1);
    }
    Ok(unsafe { slice::from_raw_parts(data, count) })
}
impl Cell {
    unsafe fn parameter(&self) -> Result<Value, u32> {
        Ok(match self.tag {
            0 => Value::Null,
            1 => Value::Integer(self.integer),
            2 => Value::Real(self.real),
            3 | 4 => {
                let bytes = unsafe { borrowed(self.bytes.data, self.bytes.length) }?;
                if self.tag == 3 {
                    Value::Text(str::from_utf8(bytes).map_err(|_| 1u32)?.to_owned())
                } else {
                    Value::Blob(bytes.to_vec())
                }
            }
            _ => return Err(1),
        })
    }
    fn result(value: &Value) -> Self {
        let mut cell = Self {
            tag: 0,
            integer: 0,
            real: 0.0,
            bytes: Bytes::borrowed(&[]),
        };
        match value {
            Value::Null => {}
            Value::Integer(n) => {
                cell.tag = 1;
                cell.integer = *n;
            }
            Value::Real(n) => {
                cell.tag = 2;
                cell.real = *n;
            }
            Value::Text(s) => {
                cell.tag = 3;
                cell.bytes = Bytes::borrowed(s.as_bytes());
            }
            Value::Blob(b) => {
                cell.tag = 4;
                cell.bytes = Bytes::borrowed(b);
            }
        }
        cell
    }
}

impl From<Option<Failure>> for FailureRecord {
    fn from(f: Option<Failure>) -> Self {
        Self {
            present: u32::from(f.is_some()),
            phase: Bytes::borrowed(f.map(|e| e.phase.label()).unwrap_or_default().as_bytes()),
            reason: Bytes::borrowed(f.map(|e| e.code.label()).unwrap_or_default().as_bytes()),
            denied: Bytes::borrowed(
                f.and_then(|e| e.denied)
                    .map(Permission::label)
                    .unwrap_or_default()
                    .as_bytes(),
            ),
            statement: f.and_then(|e| e.statement).map_or(-1, |n| n as i64),
            sqlite_code: f.and_then(|e| e.sqlite_extended_code).map_or(-1, i64::from),
        }
    }
}

/// # Safety
/// `out` must be writable. The supplied JSON bytes must remain readable until return.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cerune_db_v1_open(config: Bytes, out: *mut *mut Context) -> u32 {
    if out.is_null() {
        return 1;
    }
    unsafe { out.write(ptr::null_mut()) };
    if config.length > 65_536 {
        return 1;
    }
    let Ok(bytes) = (unsafe { borrowed(config.data, config.length) }) else {
        return 1;
    };
    let Ok(database) = open_config(bytes) else {
        return 1;
    };
    unsafe {
        out.write(Box::into_raw(Box::new(Context {
            database,
            report: None,
        })))
    };
    0
}
/// # Safety
/// Pass a null pointer or a live, exclusively owned context returned by open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cerune_db_v1_close(ctx: *mut Context) {
    if !ctx.is_null() {
        drop(unsafe { Box::from_raw(ctx) })
    }
}

fn deliver(
    rows: &[Vec<Value>],
    index: usize,
    user: *mut c_void,
    callback: RowsFn,
) -> Result<(), (u32, MaterializeError)> {
    let mut cells = Vec::new();
    let mut views = Vec::new();
    views
        .try_reserve_exact(rows.len())
        .map_err(|_| (2, MaterializeError::AllocationFailed))?;
    for row in rows {
        cells
            .try_reserve(row.len())
            .map_err(|_| (2, MaterializeError::AllocationFailed))?;
        cells.extend(row.iter().map(Cell::result));
    }
    let mut rest = cells.as_slice();
    for row in rows {
        let (current, next) = rest.split_at(row.len());
        views.push(Row {
            cells: current.as_ptr(),
            count: current.len(),
        });
        rest = next;
    }
    match callback(user, index, views.as_ptr(), views.len()) {
        0 => Ok(()),
        1 => Err((0, MaterializeError::Limit)),
        2 => Err((0, MaterializeError::AllocationFailed)),
        _ => Err((1, MaterializeError::Limit)),
    }
}
/// # Safety
/// The request arrays and all nested spans must remain readable until return. `out` must be
/// writable and the callback must not unwind, close or reenter this context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cerune_db_v1_run(
    ctx: *mut Context,
    sql: *const Sql,
    count: usize,
    finish: u32,
    site: Site,
    user: *mut c_void,
    callback: Option<RowsFn>,
    out: *mut ResultRecord,
) -> u32 {
    let (Some(ctx), Some(callback)) = (unsafe { ctx.as_mut() }, callback) else {
        return 1;
    };
    if out.is_null() || site.start > site.end {
        return 1;
    }
    let finish = match finish {
        0 => Finish::Commit,
        1 => Finish::Rollback,
        _ => return 1,
    };
    let Ok(sql) = (unsafe { borrowed(sql, count) }) else {
        return 1;
    };
    let mut data = Vec::new();
    if data.try_reserve_exact(sql.len()).is_err() {
        return 2;
    }
    for statement in sql {
        let Ok(bytes) = (unsafe { borrowed(statement.sql.data, statement.sql.length) }) else {
            return 1;
        };
        let Ok(text) = str::from_utf8(bytes) else {
            return 1;
        };
        let Ok(cells) =
            (unsafe { borrowed(statement.parameters.cells, statement.parameters.count) })
        else {
            return 1;
        };
        let mut values = Vec::new();
        if values.try_reserve_exact(cells.len()).is_err() {
            return 2;
        }
        for c in cells {
            match unsafe { c.parameter() } {
                Ok(v) => values.push(v),
                Err(code) => return code,
            }
        }
        data.push((text, values));
    }
    let origin = Origin {
        node_id: NodeId(site.node),
        span: Span::in_source(SourceId::from_index(site.source), site.start, site.end),
    };
    let statements: Vec<_> = data
        .iter()
        .map(|(text, parameters)| Statement {
            sql: text,
            parameters,
            origin,
        })
        .collect();
    let mut index = 0;
    let mut transport_status = 0;
    let outcome = ctx
        .database
        .execute_with_results(&statements, finish, |_, rows| {
            deliver(&rows, index, user, callback).map_err(|(status, error)| {
                transport_status = status;
                error
            })?;
            index += 1;
            Ok(())
        });
    let (_, report) = ctx.report.insert((origin, outcome.report));
    unsafe {
        out.write(ResultRecord {
            transaction: match report.transaction {
                Transaction::NotStarted => 0,
                Transaction::Committed => 1,
                Transaction::RolledBack => 2,
                Transaction::Unknown => 3,
            },
            failure: report.failure.into(),
            rollback_failure: report.rollback_failure.into(),
        })
    };
    transport_status
}
/// # Safety
/// The context must remain live. The callback may read the provided span only before returning.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cerune_db_v1_report(
    ctx: *const Context,
    user: *mut c_void,
    callback: Option<ReportFn>,
) -> u32 {
    let (Some((_, report)), Some(callback)) = (
        (unsafe { ctx.as_ref() }).and_then(|c| c.report.as_ref()),
        callback,
    ) else {
        return 1;
    };
    match serde_json::to_vec(report) {
        Ok(bytes) => {
            callback(user, Bytes::borrowed(&bytes));
            0
        }
        Err(_) => 1,
    }
}

struct TraceRow(Vec<u8>);

impl std::io::Write for TraceRow {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0
            .try_reserve(data.len())
            .map_err(|_| std::io::ErrorKind::OutOfMemory)?;
        self.0.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Visit completed trace fields without executing any SQL. A zero callback result ends the visit.
/// # Safety
/// The caller holds a live context and may read the row only during the callback.
/// The callback must not mutate or close the context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cerune_db_v1_trace_rows(
    ctx: *const Context,
    user: *mut c_void,
    callback: Option<extern "C" fn(*mut c_void, *const u8, usize) -> u32>,
) -> u32 {
    let (Some((origin, report)), Some(callback)) = (
        (unsafe { ctx.as_ref() }).and_then(|c| c.report.as_ref()),
        callback,
    ) else {
        return 1;
    };
    let mut row = TraceRow(Vec::new());
    for event in crate::runtime::trace::database_events(*origin, report) {
        row.0.clear();
        if serde_json::to_writer(&mut row, &event.fields()).is_err() {
            return 2;
        }
        if callback(user, row.0.as_ptr(), row.0.len()) == 0 {
            break;
        }
    }
    0
}
