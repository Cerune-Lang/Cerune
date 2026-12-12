use super::{Error, I, N, Origin, Registry, Scalar, Signature};
use crate::{
    bytecode, ir,
    runtime::{numeric::Number, value::Value},
    vm,
};

macro_rules! integers {
    ($($variant:ident),+) => {
        fn integer(n:i128, ty:I) -> Result<Scalar,Error> {
            match ty {
                $(I::$variant => n.try_into().map(Scalar::$variant).map_err(|_| Error::SignatureMismatch)),+
            }
        }
        fn number(scalar:Scalar) -> Number {
            match scalar {
                $(Scalar::$variant(value)=>Number::Integer(value.into(),I::$variant),)+
                Scalar::F32(n)=>Number::F32(n),
                Scalar::F64(n)=>Number::F64(n),
            }
        }
    }
}
integers!(I8, U8, I16, U16, I32, U32, I64, U64);

fn invoke(
    registry: Option<&mut Registry>,
    name: &str,
    result: Option<N>,
    arguments: Vec<Scalar>,
    origin: Origin,
) -> Result<Option<Number>, Error> {
    #[cfg(any(unix, windows))]
    {
        let signature = Signature {
            parameters: arguments.iter().map(Scalar::kind).collect(),
            result,
        };
        registry
            .ok_or(Error::Unconfigured)?
            .call(name, Some(&signature), &arguments, origin)
            .map(|v| v.map(number))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (registry, name, result, arguments, origin);
        Err(Error::Unconfigured)
    }
}

pub(crate) fn call<'a>(
    registry: Option<&mut Registry>,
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
        .map(|v| match v {
            Value::Number(Number::Integer(n, t)) => integer(*n, *t),
            Value::Number(Number::F32(n)) => Ok(Scalar::F32(*n)),
            Value::Number(Number::F64(n)) => Ok(Scalar::F64(*n)),
            _ => Err(Error::SignatureMismatch),
        })
        .collect::<Result<_, _>>()?;
    invoke(registry, name, result, args, origin).map(|v| v.map(Value::Number))
}

pub(crate) fn call_vm(
    registry: Option<&mut Registry>,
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
        .map(|v| match v {
            vm::Value::Integer(n, t) => integer(*n, *t),
            vm::Value::F32(n) => Ok(Scalar::F32(*n)),
            vm::Value::F64(n) => Ok(Scalar::F64(*n)),
            _ => Err(Error::SignatureMismatch),
        })
        .collect::<Result<_, _>>()?;
    invoke(registry, name, result, args, origin).map(|value| {
        value.map(|n| match n {
            Number::Integer(n, t) => vm::Value::Integer(n, t),
            Number::F32(n) => vm::Value::F32(n),
            Number::F64(n) => vm::Value::F64(n),
        })
    })
}
