use super::*;
use crate::runtime::db::{self, sqlite::Database};

pub(super) struct Connection<'a> {
    pub(super) db: &'a mut Database,
    pub(super) last_report: &'a mut Option<db::Report>,
}

/// Run with an explicitly opened database and retain the last transaction report.
pub fn run_with_database(
    program: &ir::Program,
    database: &mut Database,
    call_limit: NonZeroU32,
) -> (
    std::result::Result<String, ExecutionError>,
    Option<db::Report>,
) {
    let mut capture = Capture::default();
    let mut input = input::unconfigured();
    let mut files = files::unconfigured();
    let args = Arguments::unconfigured();
    let mut report = None;
    let mut executor = executor_for_resources(
        program,
        &mut capture,
        &mut input,
        &args,
        &mut files,
        None,
        Some(call_limit),
    );
    executor.database = Some(Connection {
        db: database,
        last_report: &mut report,
    });
    (executor.run(None), report)
}

fn invalid() -> Fault {
    Fault::invalid("invalid std:db value or definition")
}

fn fields(value: &Value) -> Result<&[Value]> {
    match value {
        Value::Aggregate { fields, .. } => Ok(fields),
        _ => Err(invalid()),
    }
}

fn integer(value: &Value, ty: IntegerType) -> Result<i128> {
    match value {
        Value::Number(Number::Integer(n, t)) if *t == ty && ty.contains(*n) => Ok(*n),
        _ => Err(invalid()),
    }
}

fn number(n: i64) -> Value {
    Value::Number(Number::Integer(i128::from(n), IntegerType::I64))
}

fn elements(value: &Value) -> Result<std::cell::Ref<'_, [Value]>> {
    match value {
        Value::DynamicArray { storage, .. } => storage.borrow_values().map_err(array_error),
        _ => Err(invalid()),
    }
}

fn parameter(value: &Value) -> Result<db::Value> {
    let [tag, n, real, text, bytes] = fields(value)? else {
        return Err(invalid());
    };
    Ok(match integer(tag, IntegerType::I64)? {
        0 => db::Value::Null,
        1 => db::Value::Integer(integer(n, IntegerType::I64)? as i64),
        2 => match real {
            Value::Number(Number::F64(n)) => db::Value::Real(*n),
            _ => return Err(invalid()),
        },
        3 => match text {
            Value::String(s) => db::Value::Text(s.text()),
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

fn record(ty: &ir::Type, fields: Vec<Value>) -> Result<Value> {
    let ir::Type::Named(type_id) = ty else {
        return Err(invalid());
    };
    Ok(Value::Aggregate {
        type_id: *type_id,
        fields,
    })
}

struct Results<'a> {
    definitions: &'a [ir::TypeDefinition],
    heap: &'a mut StringHeap,
    arrays: &'a mut ArrayHeap<Value>,
}

impl Results<'_> {
    fn array<T>(
        &mut self,
        element: &ir::Type,
        values: impl ExactSizeIterator<Item = T>,
        mut convert: impl FnMut(&mut Self, T) -> Result<Value>,
    ) -> Result<Value> {
        let width = ir::element_width(self.definitions, element);
        let array = self
            .arrays
            .allocate(values.len() as u64, width)
            .map_err(array_error)?;
        for item in values {
            let value = convert(self, item)?;
            self.arrays.initialize(&array, value).map_err(array_error)?;
        }
        Ok(Value::DynamicArray {
            element: element.clone(),
            storage: array,
        })
    }
    fn cell(&mut self, ty: &ir::Type, v: db::Value) -> Result<Value> {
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
            |_, x| {
                Ok(Value::Number(Number::Integer(
                    i128::from(x),
                    IntegerType::U8,
                )))
            },
        )?;
        record(
            ty,
            vec![
                number(tag),
                number(n),
                Value::Number(Number::F64(real)),
                Value::String(text),
                bytes,
            ],
        )
    }
    fn statement(&mut self, ty: &ir::Type, rows: Vec<Vec<db::Value>>) -> Result<Value> {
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

fn label<T: serde::Serialize>(v: Option<T>) -> Result<Value> {
    let text = match v {
        Some(v) => serde_json::to_value(v)
            .map_err(|_| invalid())?
            .as_str()
            .ok_or_else(invalid)?
            .to_owned(),
        None => String::new(),
    };
    Ok(Value::String(text.into()))
}
fn failure_value(ty: &ir::Type, f: Option<db::Failure>) -> Result<Value> {
    record(
        ty,
        vec![
            Value::Bool(f.is_some()),
            label(f.map(|f| f.phase))?,
            label(f.map(|f| f.code))?,
            number(f.and_then(|f| f.statement).map_or(-1, |i| i as i64)),
            number(f.and_then(|f| f.sqlite_extended_code).map_or(-1, i64::from)),
            label(f.and_then(|f| f.denied))?,
        ],
    )
}

pub(super) fn execute(
    connection: &mut Connection<'_>,
    program: &ir::Program,
    heap: &mut StringHeap,
    arrays: &mut ArrayHeap<Value>,
    origin: Origin,
    request: Value,
    outcome_ty: &ir::Type,
) -> Result<Value> {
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
        let [Value::String(sql), params] = fields(statement)? else {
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
            origin: output::Origin {
                node_id: origin.node_id,
                span: origin.span,
            },
        })
        .collect();

    let defs = &program.type_definitions;
    let item = array_field(defs, outcome_ty, 1)?;
    let mut encoder = Results {
        definitions: defs,
        heap,
        arrays,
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
                let code = match e.kind {
                    ErrorKind::Runtime(FailureCode::AllocationFailed) => {
                        db::MaterializeError::AllocationFailed
                    }
                    _ => db::MaterializeError::Limit,
                };
                fault = Some(e);
                code
            })
        });
    let report = connection.last_report.insert(outcome.report);
    if let Some(e) = fault {
        return Err(e.at(origin.node_id, origin.span));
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
