use cerune_lang::{
    ir::NodeId,
    runtime::{
        db::{self, Value, sqlite::Database},
        output::Origin,
    },
    source::{SourceId, Span},
};
use wasmi::{Caller, Error, Func, Linker, Nullable, TypedFunc};

/// Each instance owns one explicit connection. Rows are borrowed by the guest only during conversion.
#[derive(Default)]
pub struct Connection {
    database: Option<Database>,
    running: bool,
    rows: Option<Vec<Vec<Value>>>,
    report: Option<db::Report>,
}
impl Connection {
    pub fn new(database: Option<Database>) -> Self {
        Self {
            database,
            ..Default::default()
        }
    }
    pub fn report(&self) -> Option<&db::Report> {
        self.report.as_ref()
    }
}
fn invalid() -> Error {
    Error::new("invalid db host protocol")
}
fn index(n: i64) -> Result<usize, Error> {
    usize::try_from(n).map_err(|_| invalid())
}
type Reader = TypedFunc<(i32, i64, i64, i64), i64>;
type Writer = TypedFunc<(i64, i64), i32>;
fn bytes<T>(
    c: &mut Caller<'_, T>,
    reader: Reader,
    field: i32,
    s: i64,
    p: i64,
    n: usize,
) -> Result<Vec<u8>, Error> {
    let mut value = Vec::new();
    value
        .try_reserve_exact(n)
        .map_err(|_| Error::new("db transfer allocation failed"))?;
    for offset in (0..n).step_by(8) {
        let word = reader
            .call(&mut *c, (field, s, p, offset as i64))?
            .to_le_bytes();
        value.extend_from_slice(&word[..(n - offset).min(8)]);
    }
    Ok(value)
}
fn execute<T: AsMut<Connection>>(
    c: &mut Caller<'_, T>,
    database: &mut Database,
    origin: Origin,
    count: usize,
    finish: db::Finish,
    reader: Reader,
    writer: Writer,
) -> Result<(), Error> {
    let mut check = database.check_request(count);
    let mut input = Vec::new();
    for i in 0..count {
        if check.failed() {
            break;
        }
        let i = i as i64;
        let sql_bytes = index(reader.call(&mut *c, (0, i, 0, 0))?)?;
        let parameters = index(reader.call(&mut *c, (2, i, 0, 0))?)?;
        if !check.statement(origin, sql_bytes, parameters) {
            break;
        }
        let sql =
            String::from_utf8(bytes(c, reader, 1, i, 0, sql_bytes)?).map_err(|_| invalid())?;
        if !check.sql(&sql) {
            break;
        }
        let mut values = Vec::new();
        for j in 0..parameters {
            let j = j as i64;
            let tag = reader.call(&mut *c, (3, i, j, 0))?;
            let word = reader.call(&mut *c, (4, i, j, 0))?;
            let size = match tag {
                0 => 0,
                1 | 2 => 8,
                3 | 4 => index(word)?,
                _ => return Err(invalid()),
            };
            if !check.parameter(size, tag == 2 && f64::from_bits(word as u64).is_nan()) {
                break;
            }
            let value = match tag {
                0 => Value::Null,
                1 => Value::Integer(word),
                2 => Value::Real(f64::from_bits(word as u64)),
                3 => Value::Text(
                    String::from_utf8(bytes(c, reader, 5, i, j, size)?).map_err(|_| invalid())?,
                ),
                4 => Value::Blob(bytes(c, reader, 5, i, j, size)?),
                _ => unreachable!(),
            };
            values.push(value);
        }
        input.push((sql, values));
    }
    if check.failed() {
        c.data_mut().as_mut().report = Some(check.into_report());
        return Ok(());
    }
    drop(check);
    let statements = input
        .iter()
        .map(|(sql, values)| db::Statement {
            sql,
            parameters: values,
            origin,
        })
        .collect::<Vec<_>>();
    let mut guest_error = None;
    let mut statement_index = 0;
    let outcome = database.execute_with_results(&statements, finish, |_, rows| {
        let n = rows.len() as i64;
        c.data_mut().as_mut().rows = Some(rows);
        let converted = writer.call(&mut *c, (statement_index, n));
        c.data_mut().as_mut().rows = None;
        statement_index += 1;
        match converted {
            Ok(0) => Ok(()),
            Ok(1) => Err(db::MaterializeError::Limit),
            Ok(2) => Err(db::MaterializeError::AllocationFailed),
            other => {
                guest_error = Some(other.err().unwrap_or_else(invalid));
                Err(db::MaterializeError::AllocationFailed)
            }
        }
    });
    c.data_mut().as_mut().report = Some(outcome.report);
    if let Some(e) = guest_error {
        return Err(e);
    }
    Ok(())
}
fn row_field(
    rows: &[Vec<Value>],
    field: i32,
    row: i64,
    column: i64,
    offset: i64,
) -> Result<i64, Error> {
    let cells = rows.get(index(row)?).ok_or_else(invalid)?;
    if field == 0 {
        return Ok(cells.len() as i64);
    }
    let cell = cells.get(index(column)?).ok_or_else(invalid)?;
    let (tag, word, bytes) = match cell {
        Value::Null => (0, 0, None),
        Value::Integer(n) => (1, *n, None),
        Value::Real(n) => (2, n.to_bits() as i64, None),
        Value::Text(s) => (3, s.len() as i64, Some(s.as_bytes())),
        Value::Blob(b) => (4, b.len() as i64, Some(b.as_slice())),
    };
    match field {
        1 => Ok(tag),
        2 => Ok(word),
        3 => {
            let bytes = bytes.ok_or_else(invalid)?;
            let offset = index(offset)?;
            if offset % 8 != 0 || offset >= bytes.len() {
                return Err(invalid());
            }
            let chunk = &bytes[offset..][..(bytes.len() - offset).min(8)];
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            Ok(i64::from_le_bytes(word))
        }
        _ => Err(invalid()),
    }
}
fn label(labels: &[&str], value: Option<&str>) -> i64 {
    value.map_or(0, |v| {
        1 + labels
            .iter()
            .position(|l| *l == v)
            .expect("defined db label") as i64
    })
}
fn outcome(report: &db::Report, part: i32, field: i32) -> Result<i64, Error> {
    let failure = match part {
        0 if field == 0 => {
            return Ok(match report.transaction {
                db::Transaction::NotStarted => 0,
                db::Transaction::Committed => 1,
                db::Transaction::RolledBack => 2,
                db::Transaction::Unknown => 3,
            });
        }
        1 => report.failure,
        2 => report.rollback_failure,
        _ => return Err(invalid()),
    };
    Ok(match field {
        0 => i64::from(failure.is_some()),
        1 => failure.and_then(|f| f.statement).map_or(-1, |i| i as i64),
        2 => failure
            .and_then(|f| f.sqlite_extended_code)
            .map_or(-1, i64::from),
        3 => label(db::Phase::LABELS, failure.map(|f| f.phase.label())),
        4 => label(db::Code::LABELS, failure.map(|f| f.code.label())),
        5 => label(
            db::Permission::LABELS,
            failure.and_then(|f| f.denied).map(|p| p.label()),
        ),
        _ => return Err(invalid()),
    })
}
pub fn imports<T: 'static + AsMut<Connection> + AsRef<Connection>>(
    linker: &mut Linker<T>,
    observe: fn(&mut T, Origin),
) -> Result<(), Error> {
    linker.func_wrap(
        "cerune",
        "db_run_v1",
        move |mut c: Caller<'_, T>,
              node: i64,
              source: i64,
              start: i64,
              end: i64,
              count: i64,
              finish: i32,
              reader: Nullable<Func>,
              writer: Nullable<Func>| {
            if c.data().as_ref().running {
                return Err(invalid());
            }
            let finish = match finish {
                0 => db::Finish::Commit,
                1 => db::Finish::Rollback,
                _ => return Err(invalid()),
            };
            if end < start {
                return Err(invalid());
            }
            let origin = Origin {
                node_id: NodeId(index(node)?),
                span: Span::in_source(
                    SourceId::from_index(index(source)?),
                    index(start)?,
                    index(end)?,
                ),
            };
            let count = index(count)?;
            let (Nullable::Val(reader), Nullable::Val(writer)) = (reader, writer) else {
                return Err(invalid());
            };
            let reader = reader.typed(&c)?;
            let writer = writer.typed(&c)?;
            let Some(mut db) = c.data_mut().as_mut().database.take() else {
                return Ok(1i32);
            };
            c.data_mut().as_mut().running = true;
            c.data_mut().as_mut().report = None;
            let result = execute(&mut c, &mut db, origin, count, finish, reader, writer);
            let state = c.data_mut().as_mut();
            state.database = Some(db);
            state.running = false;
            observe(c.data_mut(), origin);
            result.map(|()| 0i32)
        },
    )?;
    linker.func_wrap(
        "cerune",
        "db_row_v1",
        |c: Caller<'_, T>, field: i32, row: i64, column: i64, offset: i64| {
            row_field(
                c.data().as_ref().rows.as_deref().ok_or_else(invalid)?,
                field,
                row,
                column,
                offset,
            )
        },
    )?;
    linker.func_wrap(
        "cerune",
        "db_outcome_v1",
        |c: Caller<'_, T>, part: i32, field: i32| {
            outcome(c.data().as_ref().report().ok_or_else(invalid)?, part, field)
        },
    )?;
    Ok(())
}
