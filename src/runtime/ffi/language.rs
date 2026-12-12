use super::dynamic::Argument;
use super::{Error, I, N, Origin, Registry, Scalar, Signature};
use crate::{
    bytecode, ir,
    runtime::{numeric::Number, value::Value},
    vm,
};

macro_rules! integers {
    ($($variant:ident),+) => {
        pub(super) fn integer(n:i128, ty:I) -> Result<Scalar,Error> {
            match ty {
                $(I::$variant => n.try_into().map(Scalar::$variant).map_err(|_| Error::SignatureMismatch)),+
            }
        }
        pub(super) fn number(scalar:Scalar) -> Number {
            match scalar {
                $(Scalar::$variant(value)=>Number::Integer(value.into(),I::$variant),)+
                Scalar::F32(n)=>Number::F32(n),
                Scalar::F64(n)=>Number::F64(n),
            }
        }
    }
}
integers!(I8, U8, I16, U16, I32, U32, I64, U64);

use crate::runtime::trace::{Event, Trace};

pub(super) fn dispatch(
    registry: Option<&mut Registry>,
    trace: Option<&mut Trace>,
    name: &str,
    declaration: Option<&Signature>,
    args: Option<&[Scalar]>,
    argument_count: usize,
    origin: Origin,
) -> Result<Option<Scalar>, Error> {
    #[cfg(any(unix, windows))]
    if let Some(registry) = registry {
        let result = registry.checked_call(name, declaration, args, argument_count, origin);
        if let (Some(trace), Some(report)) = (trace, registry.last_report()) {
            trace.record(Event::Ffi(*report));
        }
        return result;
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (registry, name, declaration, args);
    if let Some(trace) = trace {
        trace.record(Event::Ffi(super::Report {
            binding: None,
            argument_count,
            origin,
            outcome: Err(Error::Unconfigured),
        }));
    }
    Err(Error::Unconfigured)
}

fn invoke(
    registry: Option<&mut Registry>,
    trace: Option<&mut Trace>,
    name: &str,
    result: Option<N>,
    arguments: Vec<Scalar>,
    origin: Origin,
) -> Result<Option<Number>, Error> {
    let signature = Signature {
        parameters: arguments.iter().map(Scalar::kind).collect(),
        result,
    };
    dispatch(
        registry,
        trace,
        name,
        Some(&signature),
        Some(&arguments),
        arguments.len(),
        origin,
    )
    .map(|v| v.map(number))
}

pub(crate) fn call<'a>(
    registry: Option<&mut Registry>,
    trace: Option<&mut Trace>,
    name: &str,
    result: &ir::ReturnType,
    arguments: impl Iterator<Item = &'a Value>,
    origin: Origin,
) -> Result<Option<Value>, Error> {
    let result = match result {
        ir::ReturnType::Void => None,
        ir::ReturnType::Value(ir::Type::Integer(t)) => Some(N::Integer(*t)),
        ir::ReturnType::Value(ir::Type::F32) => Some(N::F32),
        ir::ReturnType::Value(ir::Type::F64) => Some(N::F64),
        _ => return Err(Error::SignatureMismatch),
    };
    let args = arguments
        .map(|v| v.scalar().ok_or(Error::SignatureMismatch))
        .collect::<Result<_, _>>()?;
    invoke(registry, trace, name, result, args, origin).map(|v| v.map(Value::Number))
}

pub(crate) fn call_vm(
    registry: Option<&mut Registry>,
    trace: Option<&mut Trace>,
    name: &str,
    result: &bytecode::ReturnType,
    arguments: &[vm::Value],
    origin: Origin,
) -> Result<Option<vm::Value>, Error> {
    let result = match result {
        bytecode::ReturnType::Void => None,
        bytecode::ReturnType::Value(bytecode::Type::Integer(t)) => Some(N::Integer(*t)),
        bytecode::ReturnType::Value(bytecode::Type::F32) => Some(N::F32),
        bytecode::ReturnType::Value(bytecode::Type::F64) => Some(N::F64),
        _ => return Err(Error::SignatureMismatch),
    };
    let args = arguments
        .iter()
        .map(|v| v.scalar().ok_or(Error::SignatureMismatch))
        .collect::<Result<_, _>>()?;
    invoke(registry, trace, name, result, args, origin).map(|v| v.map(vm::Value::numeric))
}
