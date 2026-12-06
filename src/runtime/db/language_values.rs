use super::{self as db, sqlite::Database};
use crate::{
    ir,
    runtime::{
        FailureCode,
        array_heap::ArrayHeap,
        numeric::Number,
        output::Origin,
        string_heap::StringHeap,
        value::{Error, array_error, heap_error},
    },
    types::IntegerType,
};
mod view;
use view::{DbValue, View};
type Result<T> = std::result::Result<T, Error>;

pub(crate) struct Connection<'a> {
    pub(crate) db: &'a mut Database,
    pub(crate) last_report: &'a mut Option<db::Report>,
}

fn invalid() -> Error {
    Error::invalid("invalid std:db value or definition")
}

fn fields<V: DbValue>(value: &V) -> Result<&[V]> {
    match value.view() {
        View::Fields(fields) => Ok(fields),
        _ => Err(invalid()),
    }
}

fn integer<V: DbValue>(value: &V, ty: IntegerType) -> Result<i128> {
    match value.view() {
        View::Number(Number::Integer(n, t)) if t == ty && ty.contains(n) => Ok(n),
        _ => Err(invalid()),
    }
}

fn number<V: DbValue>(n: i64) -> V {
    V::integer(i128::from(n), IntegerType::I64)
}

fn elements<V: DbValue>(value: &V) -> Result<std::cell::Ref<'_, [V]>> {
    match value.view() {
        View::Array(storage) => storage.borrow_values().map_err(array_error),
        _ => Err(invalid()),
    }
}

fn parameter<V: DbValue>(value: &V) -> Result<db::Value> {
    let [tag, n, real, text, bytes] = fields(value)? else {
        return Err(invalid());
    };
    Ok(match integer(tag, IntegerType::I64)? {
        0 => db::Value::Null,
        1 => db::Value::Integer(integer(n, IntegerType::I64)? as i64),
        2 => match real.view() {
            View::Number(Number::F64(n)) => db::Value::Real(n),
            _ => return Err(invalid()),
        },
        3 => match text.view() {
            View::Text(s) => db::Value::Text(s.text()),
            _ => return Err(invalid()),
        },
        4 => db::Value::Blob(
            elements(bytes)?
                .iter()
                .map(|v| Ok(integer(v, IntegerType::U8)? as u8))
                .collect::<Result<_>>()?,
        ),
        _ => return Err(invalid()),
    })
}

fn record<V: DbValue>(ty: &ir::Type, fields: Vec<V>) -> Result<V> {
    let ir::Type::Named(type_id) = ty else {
        return Err(invalid());
    };
    Ok(V::aggregate(*type_id, fields))
}

struct Results<'a, V> {
    definitions: &'a [ir::TypeDefinition],
    heap: &'a mut StringHeap,
    arrays: &'a mut ArrayHeap<V>,
}

impl<V: DbValue> Results<'_, V> {
    fn array<T>(
        &mut self,
        element: &ir::Type,
        values: impl ExactSizeIterator<Item = T>,
        mut convert: impl FnMut(&mut Self, T) -> Result<V>,
    ) -> Result<V> {
        let width = ir::element_width(self.definitions, element);
        let array = self
            .arrays
            .allocate(values.len() as u64, width)
            .map_err(array_error)?;
        for item in values {
            let value = convert(self, item)?;
            self.arrays.initialize(&array, value).map_err(array_error)?;
        }
        Ok(V::from_array(element, array))
    }
    fn cell(&mut self, ty: &ir::Type, v: db::Value) -> Result<V> {
        let mut n = 0;
        let mut real = 0.0;
        let mut text = String::new();
        let mut bytes = Vec::new();
        let tag = match v {
            db::Value::Null => 0,
            db::Value::Integer(x) => {
                n = x;
                1
            }
            db::Value::Real(x) => {
                real = x;
                2
            }
            db::Value::Text(x) => {
                text = x;
                3
            }
            db::Value::Blob(x) => {
                bytes = x;
                4
            }
        };
        let text = self
            .heap
            .allocate_utf8_bytes(text.as_bytes())
            .map_err(heap_error)?;
        let bytes = self.array(
            &ir::Type::Integer(IntegerType::U8),
            bytes.into_iter(),
            |_, x| Ok(V::integer(i128::from(x), IntegerType::U8)),
        )?;
        record(
            ty,
            vec![
                number(tag),
                number(n),
                V::from_real(real),
                V::from_text(text),
                bytes,
            ],
        )
    }
    fn statement(&mut self, ty: &ir::Type, rows: Vec<Vec<db::Value>>) -> Result<V> {
        let row_ty = array_field(self.definitions, ty, 0)?.clone();
        let cell_ty = array_field(self.definitions, &row_ty, 0)?.clone();
        let rows = self.array(&row_ty, rows.into_iter(), |encoder, row| {
            let cells = encoder.array(&cell_ty, row.into_iter(), |encoder, cell| {
                encoder.cell(&cell_ty, cell)
            })?;
            record(&row_ty, vec![cells])
        })?;
        record(ty, vec![rows])
    }
}

fn field<'a>(defs: &'a [ir::TypeDefinition], ty: &ir::Type, index: usize) -> Result<&'a ir::Type> {
    let ir::Type::Named(id) = ty else {
        return Err(invalid());
    };
    defs.get(id.0)
        .and_then(|d| d.fields.get(index))
        .map(|f| &f.ty)
        .ok_or_else(invalid)
}
fn array_field<'a>(
    defs: &'a [ir::TypeDefinition],
    ty: &ir::Type,
    index: usize,
) -> Result<&'a ir::Type> {
    let ir::Type::DynamicArray { element } = field(defs, ty, index)? else {
        return Err(invalid());
    };
    Ok(element)
}

fn failure_value<V: DbValue>(ty: &ir::Type, f: Option<db::Failure>) -> Result<V> {
    record(
        ty,
        vec![
            V::boolean(f.is_some()),
            V::from_text(
                f.map(|f| f.phase.label())
                    .unwrap_or_default()
                    .to_owned()
                    .into(),
            ),
            V::from_text(
                f.map(|f| f.code.label())
                    .unwrap_or_default()
                    .to_owned()
                    .into(),
            ),
            number(f.and_then(|f| f.statement).map_or(-1, |i| i as i64)),
            number(f.and_then(|f| f.sqlite_extended_code).map_or(-1, i64::from)),
            V::from_text(
                f.and_then(|f| f.denied)
                    .map(db::Permission::label)
                    .unwrap_or_default()
                    .to_owned()
                    .into(),
            ),
        ],
    )
}

pub(crate) fn execute<V: DbValue>(
    connection: &mut Connection<'_>,
    defs: &[ir::TypeDefinition],
    heaps: (&mut StringHeap, &mut ArrayHeap<V>),
    trace: Option<&mut crate::runtime::trace::Trace>,
    origin: Origin,
    request: V,
    outcome_ty: &ir::Type,
) -> Result<V> {
    let [statements, finish] = fields(&request)? else {
        return Err(invalid());
    };
    let [finish] = fields(finish)? else {
        return Err(invalid());
    };
    let finish = match integer(finish, IntegerType::I64)? {
        0 => db::Finish::Commit,
        1 => db::Finish::Rollback,
        _ => return Err(invalid()),
    };
    let statements = elements(statements)?;
    let mut data = Vec::new();
    for statement in statements.iter() {
        let [sql, params] = fields(statement)? else {
            return Err(invalid());
        };
        let View::Text(sql) = sql.view() else {
            return Err(invalid());
        };
        data.push((
            sql.borrow_text(),
            elements(params)?
                .iter()
                .map(parameter)
                .collect::<Result<Vec<_>>>()?,
        ));
    }
    let statements: Vec<_> = data
        .iter()
        .map(|(sql, parameters)| db::Statement {
            sql,
            parameters,
            origin,
        })
        .collect();

    let item = array_field(defs, outcome_ty, 1)?;
    let mut encoder = Results {
        definitions: defs,
        heap: heaps.0,
        arrays: heaps.1,
    };
    let mut results = Vec::new();
    let mut complete = None;
    let mut fault = None;
    let outcome = connection
        .db
        .execute_with_results(&statements, finish, |_, rows| {
            let result = encoder.statement(item, rows).and_then(|value| {
                results.push(value);
                if results.len() == statements.len() {
                    complete = Some(encoder.array(
                        item,
                        std::mem::take(&mut results).into_iter(),
                        |_, v| Ok(v),
                    )?);
                }
                Ok(())
            });
            result.map_err(|e| {
                let code = match e {
                    Error::Runtime(FailureCode::AllocationFailed) => {
                        db::MaterializeError::AllocationFailed
                    }
                    _ => db::MaterializeError::Limit,
                };
                fault = Some(e);
                code
            })
        });
    let report = connection.last_report.insert(outcome.report);
    if connection.db.include_in_trace
        && let Some(trace) = trace
    {
        trace.record_database(origin, report);
    }
    if let Some(e) = fault {
        return Err(e);
    }
    let state = match report.transaction {
        db::Transaction::NotStarted => 0,
        db::Transaction::Committed => 1,
        db::Transaction::RolledBack => 2,
        db::Transaction::Unknown => 3,
    };
    let results = match complete {
        Some(v) => v,
        None => encoder.array(item, results.into_iter(), |_, v| Ok(v))?,
    };
    record(
        outcome_ty,
        vec![
            record(field(defs, outcome_ty, 0)?, vec![number(state)])?,
            results,
            failure_value(field(defs, outcome_ty, 2)?, report.failure)?,
            failure_value(field(defs, outcome_ty, 3)?, report.rollback_failure)?,
        ],
    )
}
