//! MIRとSSAで共有する個々の演算・所有操作です。CFGの実行や値の参照方式は含みません。
use super::{Fault, Result};
use crate::runtime::arguments::Arguments;
use crate::runtime::call;
use crate::runtime::files;
use crate::runtime::input::{self, Source};
use crate::runtime::output::{self, Sink};
use crate::runtime::trace::{Event, Site, Trace};
use crate::{
    ir,
    mir::{self, InstructionKind as I, Operation as O},
    runtime::{
        FailureCode,
        array_heap::{ArrayHeap, ArrayValue},
        numeric::{self, Number},
        string_heap::StringHeap,
        value::{self, Value},
    },
    types::IntegerType,
};

pub(crate) struct State<'a> {
    #[cfg(feature = "sqlite")]
    pub database: Option<crate::runtime::db::language_values::Connection<'a>>,
    pub calls: Option<call::Stack>,
    pub trace: Option<Trace>,
    #[cfg(test)]
    pub fail_frame_after: Option<usize>,
    pub output: &'a mut dyn Sink,
    pub input: Option<&'a mut dyn Source>,
    pub ffi: Option<&'a mut crate::runtime::ffi::Registry>,
    pub network: Option<&'a mut crate::runtime::net::Network>,
    pub processes: Option<crate::runtime::process::access::Connection<'a, Value>>,
    pub files: Option<&'a mut dyn files::Access>,
    pub arguments: Option<&'a Arguments>,
    pub strings: StringHeap,
    pub arrays: ArrayHeap<Value>,
    field_slots: Vec<Option<Value>>,
    pub clock: crate::runtime::clock::Clock,
    tasks: crate::runtime::task::language::Tasks<Value>,
}
impl<'a> State<'a> {
    pub fn new(string_limit: u64, array_limit: u64, output: &'a mut dyn Sink) -> Self {
        Self {
            #[cfg(feature = "sqlite")]
            database: None,
            calls: None,
            trace: None,
            #[cfg(test)]
            fail_frame_after: None,
            output,
            input: None,
            files: None,
            ffi: None,
            network: None,
            processes: None,
            arguments: None,
            strings: StringHeap::new(string_limit),
            clock: Default::default(),
            tasks: Default::default(),
            arrays: ArrayHeap::new(array_limit),
            field_slots: Vec::new(),
        }
    }
    pub(crate) fn finish_tasks(&mut self) {
        self.tasks.shutdown(
            &mut self.arrays,
            self.network.as_deref_mut(),
            self.trace.as_mut(),
        );
    }
    pub fn check_released(&self) -> Result<()> {
        if !self.strings.is_empty() || !self.arrays.is_empty() {
            Err(Fault::invalid(
                "live owned storage after successful MIR execution",
            ))
        } else {
            Ok(())
        }
    }
}
fn source_site(origin: mir::SourceOrigin) -> Site {
    Site {
        node: Some(origin.node_id),
        span: origin.span,
    }
}
fn function_site(f: &mir::Function, origin: mir::Origin) -> Option<(ir::FunctionId, Site)> {
    if f.lowering.is_some() {
        return None;
    }
    let site = match origin.source() {
        Some(source) => source_site(source),
        None => Site {
            node: None,
            span: f.declaration?,
        },
    };
    Some((f.id?, site))
}
impl Trace {
    pub(crate) fn mir_call(&mut self, f: &mir::Function, origin: mir::Origin) {
        if let Some((function, site)) = function_site(f, origin) {
            self.record(Event::Call { function, site });
        }
    }
    pub(crate) fn mir_return(&mut self, f: &mir::Function, origin: mir::Origin) {
        if let Some((function, site)) = function_site(f, origin) {
            self.record(Event::Return { function, site });
        }
    }
    pub(crate) fn mir_branch(
        &mut self,
        f: &mir::Function,
        condition: Option<mir::SourceOrigin>,
        taken: bool,
    ) {
        if crate::ir::traces_source_conditions(f.lowering)
            && let Some(condition) = condition
        {
            self.record(Event::Branch {
                taken,
                site: source_site(condition),
            });
        }
    }
}
pub(crate) trait Frame<R: Copy> {
    fn get_ref(&self, id: R) -> Result<&Value>;
    fn get(&self, id: R) -> Result<Value> {
        self.get_ref(id).cloned()
    }
    fn store_root(&mut self, id: R) -> Result<&mut Value>;
    fn set(&mut self, id: R, value: Value) -> Result<()>;
    fn ty(&self, id: R) -> Result<&ir::Type>;
    fn arguments(&self, args: &[R]) -> Result<Vec<Value>> {
        let mut values = Vec::new();
        reserve(&mut values, args.len())?;
        for id in args {
            values.push(self.get(*id)?);
        }
        Ok(values)
    }
}
pub(crate) trait Context<'a> {
    fn state(&mut self) -> &mut State<'a>;
    fn types(&self) -> &[mir::TypeDefinition];
}
pub(crate) fn instruction<'a, R: Copy>(
    executor: &mut impl Context<'a>,
    i: &I<R>,
    origin: mir::Origin,
    frame: &mut impl Frame<R>,
) -> Result<()> {
    match i {
        I::Assign { destination, value } => {
            let ty = frame.ty(*destination)?;
            let v = operation(executor, value, ty, frame, origin)?;
            v.check(ty)?;
            frame.set(*destination, v)?;
        }
        I::Call { .. } => return Err(Fault::invalid("call reached scalar semantics")),
        I::CheckIndex { root, path } => {
            // 最後の要素を読まず、長さで検査します。未初期化要素の読取りとは区別します。
            let mut array = frame.get_ref(*root)?;
            let mut nested;
            for (n, id) in path.iter().enumerate() {
                let index = checked_index(
                    frame.get(*id)?.integer(IntegerType::I64)?,
                    array_length(array)?,
                )?;
                if n + 1 < path.len() {
                    nested = array_get(array, index)?;
                    array = &nested;
                }
            }
        }
        I::Store { root, path, value } => {
            let indices = path
                .iter()
                .map(|id| {
                    usize::try_from(frame.get(*id)?.integer(IntegerType::I64)?)
                        .map_err(|_| Fault::invalid("invalid checked index"))
                })
                .collect::<Result<Vec<_>>>()?;
            let replacement = frame.get(*value)?;
            frame.store_root(*root)?.store_at(&indices, replacement)?;
        }
        I::FileWriteNew {
            name,
            text,
            max_bytes,
        } => {
            let name = frame.get(*name)?.string()?;
            let text = frame.get(*text)?.string()?;
            let limit = frame.get(*max_bytes)?.integer(IntegerType::I64)? as i64;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("file operation lacks source origin"))?;
            let mut missing = files::unconfigured();
            executor
                .state()
                .files
                .as_deref_mut()
                .unwrap_or(&mut missing)
                .write_value(
                    &name.borrow_text(),
                    &text.borrow_text(),
                    limit,
                    files::Origin {
                        node_id: o.node_id,
                        span: o.span,
                    },
                )
                .map_err(|f| Fault {
                    kind: super::ErrorKind::Files(Box::new(f)),
                    origin: Some(o),
                    location: None,
                })?;
        }
        I::FileWriteBytesNew {
            name,
            bytes,
            max_bytes,
        } => {
            let name = frame.get(*name)?.string()?;
            let bytes = frame.get(*bytes)?;
            let limit = frame.get(*max_bytes)?.integer(IntegerType::I64)? as i64;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("file operation lacks source origin"))?;
            let mut missing = files::unconfigured();
            files::write_array(
                executor
                    .state()
                    .files
                    .as_deref_mut()
                    .unwrap_or(&mut missing),
                &name.borrow_text(),
                files::byte_storage(&bytes)
                    .ok_or_else(|| Fault::invalid("file write expects [u8]"))?,
                limit,
                files::Origin {
                    node_id: o.node_id,
                    span: o.span,
                },
            )
            .map_err(|f| Fault {
                kind: super::ErrorKind::Files(Box::new(f)),
                origin: Some(o),
                location: None,
            })?;
        }
        I::Flush => {
            let origin = origin.source().map(|o| output::Origin {
                node_id: o.node_id,
                span: o.span,
            });
            executor
                .state()
                .output
                .flush(origin)
                .map_err(Fault::output)?;
        }
        I::Output {
            value: v,
            newline,
            quoted,
        } => {
            let text = frame.get(*v)?.text()?;
            let mut rendered = String::new();
            if *quoted {
                value::write_quoted(&mut rendered, &text);
            } else {
                rendered.push_str(&text);
            }
            if *newline {
                rendered.push('\n');
            }
            let origin = origin.source().map(|o| output::Origin {
                node_id: o.node_id,
                span: o.span,
            });
            executor
                .state()
                .output
                .write(&rendered, origin)
                .map_err(Fault::output)?;
        }
        I::ArrayInitialize { array, value } => {
            let array = dynamic(frame.get_ref(*array)?)?;
            executor
                .state()
                .arrays
                .initialize(array, frame.get(*value)?)?;
        }
        I::ArrayOpenSlot { value } => executor
            .state()
            .arrays
            .open_slot(dynamic(frame.get_ref(*value)?)?)?,
        I::ArrayRetain { value } => executor
            .state()
            .arrays
            .retain(dynamic(frame.get_ref(*value)?)?)?,
        I::ArrayFree { value } => executor
            .state()
            .arrays
            .free(dynamic(frame.get_ref(*value)?)?)?,
        I::ArrayIndexCheck { length, index } => {
            let length = frame.get(*length)?.integer(IntegerType::I64)?;
            let index = frame.get(*index)?.integer(IntegerType::I64)?;
            if index < 0 || index >= length {
                return Err(Fault::failure(FailureCode::ArrayIndexOutOfBounds));
            }
        }
        I::ArrayRangeCheck { length, start, end } => {
            let length = frame.get(*length)?.integer(IntegerType::I64)?;
            let start = frame.get(*start)?.integer(IntegerType::I64)?;
            let end = frame.get(*end)?.integer(IntegerType::I64)?;
            if start < 0 || start > end || end > length {
                return Err(Fault::failure(FailureCode::ArrayRangeOutOfBounds));
            }
        }
        I::StringManage { value, retain } => executor
            .state()
            .strings
            .manage(&frame.get(*value)?.string()?, *retain)?,
    }
    Ok(())
}
fn operation<'a, R: Copy>(
    executor: &mut impl Context<'a>,
    op: &O<R>,
    ty: &ir::Type,
    frame: &impl Frame<R>,
    origin: mir::Origin,
) -> Result<Value> {
    Ok(match op {
        O::MonotonicNs => {
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("clock read lacks source origin"))?;
            let state = executor.state();
            let ns = state
                .clock
                .read(source_site(o), state.trace.as_mut())
                .map_err(|e| Fault::failure(FailureCode::Clock(e)))?;
            Value::Number(Number::Integer(i128::from(ns), IntegerType::U64))
        }
        O::ArgumentCount | O::ArgumentGet(_) => {
            let index = match op {
                O::ArgumentGet(value) => Some(frame.get(*value)?.integer(IntegerType::I64)? as i64),
                _ => None,
            };
            let origin = origin
                .source()
                .ok_or_else(|| Fault::invalid("argument operation lacks source origin"))?;
            let site = output::Origin {
                node_id: origin.node_id,
                span: origin.span,
            };
            let state = executor.state();
            let missing = Arguments::unconfigured();
            let arguments = state.arguments.unwrap_or(&missing);
            let result = match index {
                None => arguments
                    .count_at(site)
                    .map(|n| Value::Number(Number::Integer(n as i128, IntegerType::I64))),
                Some(index) => arguments
                    .get_value(&mut state.strings, index, site)
                    .map(Value::String),
            };
            result.map_err(|f| Fault {
                kind: super::ErrorKind::Arguments(Box::new(f)),
                origin: Some(origin),
                location: None,
            })?
        }
        O::DatabaseRun { request, .. } => {
            let site = origin
                .source()
                .ok_or_else(|| Fault::invalid("db.run lacks a source origin"))?;
            #[cfg(feature = "sqlite")]
            {
                let request = frame.get(*request)?;
                let definitions = mir::runtime_types(executor.types());
                let state = executor.state();
                if let Some(connection) = &mut state.database {
                    return Ok(crate::runtime::db::language_values::execute(
                        connection,
                        &definitions,
                        (&mut state.strings, &mut state.arrays),
                        state.trace.as_mut(),
                        output::Origin {
                            node_id: site.node_id,
                            span: site.span,
                        },
                        request,
                        ty,
                    )?);
                }
            }
            #[cfg(not(feature = "sqlite"))]
            let _ = request;
            return Err(Fault {
                kind: super::ErrorKind::DatabaseUnconfigured,
                origin: Some(site),
                location: None,
            });
        }
        O::FfiCall {
            operation,
            arguments,
            outcome_type,
        } => {
            let args = arguments
                .iter()
                .map(|r| frame.get(*r))
                .collect::<Result<Vec<_>>>()?;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("FFI operation lacks source origin"))?;
            let definitions = mir::runtime_types(executor.types());
            let state = executor.state();
            let site = output::Origin {
                node_id: o.node_id,
                span: o.span,
            };
            crate::runtime::ffi::dynamic::execute(
                *operation,
                &mut state.arrays,
                state.ffi.as_deref_mut(),
                state.trace.as_mut(),
                &definitions,
                *outcome_type,
                &args,
                site,
            )
            .map_err(|err| match err {
                crate::runtime::ffi::dynamic::Error::Invalid => {
                    Fault::invalid("invalid FFI operation")
                }
                crate::runtime::ffi::dynamic::Error::Array(e) => Fault::from(e),
            })?
        }
        O::Task {
            operation,
            arguments,
            outcome_type,
        } => {
            let args = arguments
                .iter()
                .map(|r| frame.get(*r))
                .collect::<Result<Vec<_>>>()?;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("task operation lacks source origin"))?;
            let definitions = mir::runtime_types(executor.types());
            let state = executor.state();
            let site = output::Origin {
                node_id: o.node_id,
                span: o.span,
            };
            state
                .tasks
                .execute(
                    state.processes.as_ref(),
                    state.network.as_deref_mut(),
                    state.trace.as_mut(),
                    &definitions,
                    *outcome_type,
                    *operation,
                    &args,
                    &mut state.arrays,
                    site,
                )
                .map_err(|err| {
                    crate::runtime::process::access::resource_error(err)
                        .map_or_else(|| Fault::invalid("invalid task operation"), Fault::failure)
                })?
        }
        O::Tcp {
            operation,
            arguments,
            outcome_type,
        } => {
            let args = arguments
                .iter()
                .map(|r| frame.get(*r))
                .collect::<Result<Vec<_>>>()?;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("TCP operation lacks source origin"))?;
            let definitions = mir::runtime_types(executor.types());
            let state = executor.state();
            let site = output::Origin {
                node_id: o.node_id,
                span: o.span,
            };
            crate::runtime::net::language::execute(
                state.network.as_deref_mut(),
                state.trace.as_mut(),
                &definitions,
                *outcome_type,
                *operation,
                &args,
                &mut state.arrays,
                site,
            )
            .map_err(|err| match err {
                crate::runtime::net::language::Error::Invalid => {
                    Fault::invalid("invalid TCP operation")
                }
                crate::runtime::net::language::Error::Array(e) => Fault::from(e),
            })?
        }
        O::ProcessRun {
            request,
            request_type,
            outcome_type,
        } => {
            let request = frame.get(*request)?;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("process operation lacks source origin"))?;
            let definitions = mir::runtime_types(executor.types());
            let state = executor.state();
            crate::runtime::process::access::execute(
                &mut state.processes,
                crate::runtime::process::access::Call {
                    definitions: &definitions,
                    request_type: *request_type,
                    outcome_type: *outcome_type,
                    request: &request,
                    heap: &mut state.arrays,
                    available: 0,
                    origin: crate::runtime::process::Origin {
                        node_id: o.node_id,
                        span: o.span,
                    },
                },
            )
            .map_err(|e| {
                crate::runtime::process::access::resource_error(e).map_or_else(
                    || Fault::invalid("invalid process operation"),
                    Fault::failure,
                )
            })?
        }
        O::FileReadText { name, max_bytes } => {
            let name = frame.get(*name)?.string()?;
            let limit = frame.get(*max_bytes)?.integer(IntegerType::I64)? as i64;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("file operation lacks source origin"))?;
            let mut missing = files::unconfigured();
            let state = executor.state();
            let value = state
                .files
                .as_deref_mut()
                .unwrap_or(&mut missing)
                .read_value(
                    &mut state.strings,
                    &name.borrow_text(),
                    limit,
                    files::Origin {
                        node_id: o.node_id,
                        span: o.span,
                    },
                )
                .map_err(|f| Fault {
                    kind: super::ErrorKind::Files(Box::new(f)),
                    origin: Some(o),
                    location: None,
                })?;
            Value::String(value)
        }
        O::FileReadBytes { name, max_bytes } => {
            let name = frame.get(*name)?.string()?;
            let limit = frame.get(*max_bytes)?.integer(IntegerType::I64)? as i64;
            let o = origin
                .source()
                .ok_or_else(|| Fault::invalid("file operation lacks source origin"))?;
            let mut missing = files::unconfigured();
            let state = executor.state();
            files::read_array(
                state.files.as_deref_mut().unwrap_or(&mut missing),
                &mut state.arrays,
                &name.borrow_text(),
                limit,
                files::Origin {
                    node_id: o.node_id,
                    span: o.span,
                },
            )
            .map_err(|f| Fault {
                kind: super::ErrorKind::Files(Box::new(f)),
                origin: Some(o),
                location: None,
            })?
        }
        O::ReadLine(value) => {
            let limit = frame.get(*value)?.integer(IntegerType::I64)? as i64;
            let origin = origin
                .source()
                .ok_or_else(|| Fault::invalid("input operation lacks source origin"))?;
            let origin = input::Origin {
                node_id: origin.node_id,
                span: origin.span,
            };
            let state = executor.state();
            let mut missing = input::unconfigured();
            let source = state.input.as_deref_mut().unwrap_or(&mut missing);
            Value::String(
                source
                    .read_value(&mut state.strings, limit, origin)
                    .map_err(|f| Fault {
                        kind: super::ErrorKind::Input(Box::new(f)),
                        origin: Some(mir::SourceOrigin {
                            node_id: origin.node_id,
                            span: origin.span,
                        }),
                        location: None,
                    })?,
            )
        }
        O::Literal(v) => match v {
            mir::Literal::Boolean(v) => Value::Bool(*v),
            mir::Literal::String(v) => {
                let site = origin.source().map_or(0, |s| s.node_id.0);
                Value::String(executor.state().strings.literal(site, v))
            }
            mir::Literal::Integer(v) => {
                let ir::Type::Integer(t) = ty else {
                    return Err(Fault::invalid("integer literal type"));
                };
                Value::Number(Number::Integer(*v, *t))
            }
            mir::Literal::Float(v) => Value::Number(match ty {
                ir::Type::F32 => Number::F32(v.parse().map_err(|_| Fault::invalid("f32 literal"))?),
                ir::Type::F64 => Number::F64(v.parse().map_err(|_| Fault::invalid("f64 literal"))?),
                _ => return Err(Fault::invalid("float literal type")),
            }),
        },
        O::Copy(v) => frame.get(*v)?,
        O::Unary { op, value: v } => value::unary(*op, frame.get(*v)?)?,
        O::Binary { op, left, right } => value::binary(*op, frame.get(*left)?, frame.get(*right)?)?,
        O::ConvertInteger {
            value, from, to, ..
        } => {
            let n = frame.get(*value)?.integer(*from)?;
            if !to.contains(n) {
                return Err(Fault::failure(FailureCode::IntegerConversionOutOfRange));
            }
            Value::Number(Number::Integer(n, *to))
        }
        O::ConvertNumeric {
            value: v,
            from,
            to,
            mode,
            ..
        } => Value::Number(
            numeric::convert_with_mode(frame.get(*v)?.number()?, *from, *to, *mode)
                .map_err(value::numeric_error)?,
        ),
        O::Array(values) => {
            let ir::Type::Array { element, .. } = ty else {
                return Err(Fault::invalid("array result type"));
            };
            Value::Array {
                element: *element.clone(),
                values: frame.arguments(values)?.into(),
            }
        }
        O::Construct { ty, base, fields } => {
            let count = executor
                .types()
                .get(ty.0)
                .ok_or_else(|| Fault::invalid("unknown product"))?
                .fields
                .len();
            let base = if let Some(base) = base {
                let Value::Aggregate { fields, .. } = frame.get(*base)? else {
                    return Err(Fault::invalid("product base"));
                };
                Some(fields)
            } else {
                None
            };
            let mut result =
                value::FieldBuilder::new(&mut executor.state().field_slots, count, base);
            for (id, v) in fields {
                result
                    .set(id.0, frame.get(*v)?)
                    .ok_or_else(|| Fault::invalid("unknown field"))?;
            }
            Value::Aggregate {
                type_id: *ty,
                fields: result
                    .finish()
                    .ok_or_else(|| Fault::invalid("missing field"))?,
            }
        }
        O::Field { base, field, .. } => {
            let Value::Aggregate { fields, .. } = frame.get_ref(*base)? else {
                return Err(Fault::invalid("field of non-product"));
            };
            fields
                .get(field.0)
                .cloned()
                .ok_or_else(|| Fault::invalid("unknown field"))?
        }
        O::Index { base, index } => {
            let base = frame.get_ref(*base)?;
            let index = checked_index(
                frame.get(*index)?.integer(IntegerType::I64)?,
                array_length(base)?,
            )?;
            array_get(base, index)?
        }
        O::Call { .. } => return Err(Fault::invalid("call reached scalar semantics")),
        O::BorrowFixed { source, path } => frame.get_ref(*source)?.borrow_fixed(path)?,
        O::ArrayCapacity(v) => Value::Number(Number::Integer(
            dynamic(frame.get_ref(*v)?)?.capacity() as i128,
            IntegerType::I64,
        )),
        O::ArrayLength(v) => Value::Number(Number::Integer(
            array_length(frame.get_ref(*v)?)? as i128,
            IntegerType::I64,
        )),
        O::StringByteAt { value, index } => {
            let value = frame.get(*value)?.string()?;
            let index = frame.get(*index)?.integer(IntegerType::I64)?;
            let byte = value.byte_at(index);
            Value::Number(Number::Integer(byte, IntegerType::I64))
        }
        O::StringByteLength(v) => Value::Number(Number::Integer(
            frame.get(*v)?.string()?.len() as i128,
            IntegerType::I64,
        )),
        O::StringFromUtf8Bytes { bytes, start, end } => {
            let arr = frame.get(*bytes)?;
            let start = frame.get(*start)?.integer(IntegerType::I64)? as i64;
            let end = frame.get(*end)?.integer(IntegerType::I64)? as i64;
            let result = executor
                .state()
                .strings
                .decode_utf8(&arr, start, end)
                .ok_or_else(|| Fault::invalid("invalid UTF-8 byte range"))?;
            Value::String(result?)
        }
        O::StringConcat { left, right } => Value::String(
            executor
                .state()
                .strings
                .concat(&frame.get(*left)?.string()?, &frame.get(*right)?.string()?)?,
        ),
        O::ArrayReserve {
            array,
            total,
            element_width,
        } => {
            let Value::DynamicArray { element, storage } = frame.get(*array)? else {
                return Err(Fault::invalid("array reserve type"));
            };
            let total = u64::try_from(frame.get(*total)?.integer(IntegerType::I64)?)
                .map_err(|_| Fault::failure(FailureCode::ArrayLengthOutOfRange))?;
            Value::DynamicArray {
                element,
                storage: executor
                    .state()
                    .arrays
                    .reserve(Some(&storage), total, *element_width)?,
            }
        }
        O::ArrayAllocate {
            length,
            element_width,
        } => {
            let ir::Type::DynamicArray { element } = ty else {
                return Err(Fault::invalid("array allocate type"));
            };
            let length = u64::try_from(frame.get(*length)?.integer(IntegerType::I64)?)
                .map_err(|_| Fault::failure(FailureCode::ArrayLengthOutOfRange))?;
            Value::DynamicArray {
                element: *element.clone(),
                storage: executor.state().arrays.allocate(length, *element_width)?,
            }
        }
        O::ArrayReleaseOwner(v) => Value::Bool(
            executor
                .state()
                .arrays
                .release_owner(dynamic(frame.get_ref(*v)?)?)?,
        ),
    })
}
fn dynamic(v: &Value) -> Result<&ArrayValue<Value>> {
    if let Value::DynamicArray { storage, .. } = v {
        Ok(storage)
    } else {
        Err(Fault::invalid("expected dynamic array"))
    }
}
fn array_length(v: &Value) -> Result<usize> {
    match v {
        Value::Array { values, .. } | Value::BorrowedFixed { values, .. } => Ok(values.len()),
        Value::DynamicArray { storage, .. } => Ok(storage.len()),
        _ => Err(Fault::invalid("expected array")),
    }
}
fn checked_index(index: i128, length: usize) -> Result<usize> {
    usize::try_from(index)
        .ok()
        .filter(|i| *i < length)
        .ok_or_else(|| Fault::failure(FailureCode::ArrayIndexOutOfBounds))
}
fn array_get(v: &Value, index: usize) -> Result<Value> {
    match v {
        Value::Array { values, .. } | Value::BorrowedFixed { values, .. } => values
            .get(index)
            .cloned()
            .ok_or_else(|| Fault::invalid("invalid checked index")),
        Value::DynamicArray { storage, .. } => Ok(storage.get(index)?),
        _ => Err(Fault::invalid("expected array")),
    }
}

// 呼出しの検査と戻り先は共有し、各CFGの進行はそれぞれの実行器が扱います。
pub(crate) fn reserve<T>(values: &mut Vec<T>, additional: usize) -> Result<()> {
    values
        .try_reserve(additional)
        .map_err(|_| Fault::failure(FailureCode::AllocationFailed))
}
pub(crate) fn empty_values(len: usize) -> Result<Vec<Option<Value>>> {
    let mut values = Vec::new();
    reserve(&mut values, len)?;
    values.resize_with(len, || None);
    Ok(values)
}
pub(crate) struct ReturnTo<R> {
    pub destination: Option<R>,
    pub location: super::Location,
    pub origin: mir::Origin,
}
impl<R: Copy> ReturnTo<R> {
    pub fn resume(&self, frame: &mut impl Frame<R>, value: Option<Value>) -> Result<()> {
        let result = (|| match (self.destination, value) {
            (Some(id), Some(value)) => {
                value.check(frame.ty(id)?)?;
                frame.set(id, value)
            }
            (None, None) => Ok(()),
            _ => Err(Fault::invalid("call result does not match use")),
        })();
        result.map_err(|e: Fault| e.at(self.location, self.origin))
    }
}
// Report the source call even when the host runs without a depth limit.
// A failure in the operation itself keeps the instruction's diagnostic site.
pub(crate) fn report_origin<R>(
    i: &I<R>,
    origin: mir::Origin,
    caller: Option<mir::SourceOrigin>,
    parent: impl FnOnce() -> Option<mir::SourceOrigin>,
) -> mir::Origin {
    let I::Assign { value, .. } = i else {
        return origin;
    };
    let site = match value {
        O::Task { operation, .. } if operation.inside_poll() => parent(),
        O::Task { .. } | O::Tcp { .. } | O::FfiCall { .. } => caller,
        _ => return origin,
    };
    site.map(mir::Origin::Source).unwrap_or(origin)
}

pub(crate) fn execution_origin<R>(
    i: &I<R>,
    origin: mir::Origin,
    caller: Option<mir::SourceOrigin>,
) -> mir::Origin {
    if matches!(
        i,
        I::Assign {
            value: O::DatabaseRun { .. } | O::MonotonicNs,
            ..
        }
    ) {
        caller.map(mir::Origin::Source).unwrap_or(origin)
    } else {
        origin
    }
}

pub(crate) fn call_site<R: Copy>(instruction: &I<R>) -> Option<(ir::FunctionId, Option<R>, &[R])> {
    match instruction {
        I::Call {
            function,
            arguments,
            ..
        } => Some((*function, None, arguments)),
        I::Assign {
            destination,
            value:
                O::Call {
                    function,
                    arguments,
                    ..
                },
        } => Some((*function, Some(*destination), arguments)),
        _ => None,
    }
}
impl State<'_> {
    pub fn foreign(
        &mut self,
        f: &mir::Function,
        name: &str,
        args: &[Value],
        origin: mir::Origin,
    ) -> Result<Option<Value>> {
        let site = origin
            .source()
            .ok_or_else(|| Fault::invalid("external call requires a source location"))?;
        let counted = self.enter(f, Some(site))?;
        if let Some(trace) = &mut self.trace {
            trace.mir_call(f, origin);
        }
        let result = crate::runtime::ffi::call(
            self.ffi.as_deref_mut(),
            self.trace.as_mut(),
            name,
            &f.return_type,
            args.iter(),
            call::Origin {
                node_id: site.node_id,
                span: site.span,
            },
        );
        self.leave(counted);
        if result.is_ok()
            && let Some(trace) = &mut self.trace
        {
            trace.mir_return(f, origin);
        }
        result.map_err(|e| Fault::failure(FailureCode::Foreign(e)))
    }
    pub fn enter(&mut self, f: &mir::Function, origin: Option<mir::SourceOrigin>) -> Result<bool> {
        let counted = f.id.is_some() && f.lowering.is_none() && self.calls.is_some();
        if counted {
            self.calls
                .as_mut()
                .unwrap()
                .enter(call::Frame {
                    function: f.id.unwrap(),
                    origin: origin.map(|o| call::Origin {
                        node_id: o.node_id,
                        span: o.span,
                    }),
                })
                .map_err(Fault::call_failure)?;
        }
        Ok(counted)
    }
    pub fn leave(&mut self, counted: bool) {
        if counted {
            self.calls.as_mut().unwrap().leave();
        }
    }
    pub fn prepare_frame(&mut self) -> Result<()> {
        #[cfg(test)]
        if let Some(left) = &mut self.fail_frame_after {
            if *left == 0 {
                return Err(Fault::failure(FailureCode::AllocationFailed));
            }
            *left -= 1;
        }
        Ok(())
    }
}
