//! Scalar types crossing the Rust embedding API.
use crate::{
    bytecode::Type,
    ir,
    runtime::{numeric::Number, value::Value},
    types::IntegerType,
    vm,
};

/// Rust から直接渡せる Cerune の型です。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum HostType {
    Bool,
    Integer(IntegerType),
    F32,
    F64,
}

impl HostType {
    pub(super) fn bytecode(ty: &Type) -> Option<Self> {
        Some(match ty {
            Type::Bool => Self::Bool,
            Type::Integer(kind) => Self::Integer(*kind),
            Type::F32 => Self::F32,
            Type::F64 => Self::F64,
            _ => return None,
        })
    }
    pub(super) fn ir(ty: &ir::Type) -> Option<Self> {
        Some(match ty {
            ir::Type::Bool => Self::Bool,
            ir::Type::Integer(kind) => Self::Integer(*kind),
            ir::Type::F32 => Self::F32,
            ir::Type::F64 => Self::F64,
            _ => return None,
        })
    }
}

// Keep the width in the Rust type. Internal integers share i128 storage,
// so validate the range when a result leaves either executor.
macro_rules! host_values {
    ($($kind:ident($rust:ty)),+) => {
        /// 関数の引数と戻り値です。整数は符号と幅を含めて宣言と照合します。
        #[derive(Debug, Clone, Copy, PartialEq)]
        #[non_exhaustive]
        pub enum HostValue {
            Bool(bool),
            $($kind($rust),)+
            F32(f32),
            F64(f64),
        }
        impl HostValue {
            pub fn ty(self) -> HostType {
                match self {
                    Self::Bool(_) => HostType::Bool,
                    $(Self::$kind(_) => HostType::Integer(IntegerType::$kind),)+
                    Self::F32(_) => HostType::F32,
                    Self::F64(_) => HostType::F64,
                }
            }
            pub(super) fn into_ir(self) -> Value {
                match self {
                    Self::Bool(x) => Value::Bool(x),
                    $(Self::$kind(x) => Value::Number(Number::Integer(x.into(), IntegerType::$kind)),)+
                    Self::F32(x) => Value::Number(Number::F32(x)),
                    Self::F64(x) => Value::Number(Number::F64(x)),
                }
            }
            pub(super) fn into_vm(self) -> vm::Value {
                match self {
                    Self::Bool(x) => vm::Value::Bool(x),
                    $(Self::$kind(x) => vm::Value::Integer(x.into(), IntegerType::$kind),)+
                    Self::F32(x) => vm::Value::F32(x),
                    Self::F64(x) => vm::Value::F64(x),
                }
            }
            fn integer(x:i128, ty:IntegerType) -> Option<Self> {
                match ty {
                    $(IntegerType::$kind => x.try_into().ok().map(Self::$kind),)+
                }
            }
        }
    };
}
host_values!(
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64)
);

impl HostValue {
    pub(super) fn from_ir(value: Value) -> Option<Self> {
        match value {
            Value::Bool(x) => Some(Self::Bool(x)),
            Value::Number(Number::Integer(x, ty)) => Self::integer(x, ty),
            Value::Number(Number::F32(x)) => Some(Self::F32(x)),
            Value::Number(Number::F64(x)) => Some(Self::F64(x)),
            _ => None,
        }
    }
    pub(super) fn from_vm(value: vm::Value) -> Option<Self> {
        match value {
            vm::Value::Bool(x) => Some(Self::Bool(x)),
            vm::Value::Integer(x, ty) => Self::integer(x, ty),
            vm::Value::F32(x) => Some(Self::F32(x)),
            vm::Value::F64(x) => Some(Self::F64(x)),
            _ => None,
        }
    }
}
