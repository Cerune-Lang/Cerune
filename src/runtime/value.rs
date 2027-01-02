//! HIR、MIR、SSA で使う値と演算です。Rust の clone は値を保存します。
//! 動的配列の所有数は、各実行器が retain と release の命令に従って更新します。
mod fields;
pub(crate) use fields::{AggregateFields, FieldBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Invalid(&'static str),
    Runtime(crate::runtime::FailureCode),
}
type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub(crate) fn invalid(reason: &'static str) -> Self {
        Self::Invalid(reason)
    }
    pub(crate) fn failure(code: crate::runtime::FailureCode) -> Self {
        Self::Runtime(code)
    }
}
use crate::{
    ir::{self, BinaryOp as B, UnaryOp as U},
    runtime::{
        FailureCode as Code,
        numeric::{self, Number},
        string_heap::StringValue,
    },
    types::{IntegerType, NumericType},
};

#[derive(Debug, Clone)]
pub(crate) enum Value {
    BorrowedFixed {
        element: ir::Type,
        values: std::rc::Rc<[Value]>,
    },
    DynamicArray {
        element: ir::Type,
        storage: crate::runtime::array_heap::ArrayValue<Value>,
    },
    Bool(bool),
    String(StringValue),
    Number(Number),
    Aggregate {
        type_id: ir::TypeId,
        fields: AggregateFields<Value>,
    },
    Array {
        element: ir::Type,
        values: std::rc::Rc<[Value]>,
    },
}
impl Value {
    // Rc::make_mut copies only the rows still shared by another value.
    pub(crate) fn store_at(&mut self, path: &[usize], replacement: Value) -> Result<()> {
        let Some((&index, rest)) = path.split_first() else {
            *self = replacement;
            return Ok(());
        };
        match self {
            Value::Array { values, .. } => std::rc::Rc::make_mut(values)
                .get_mut(index)
                .ok_or_else(|| Error::invalid("invalid checked index"))?
                .store_at(rest, replacement),
            Value::DynamicArray { storage, .. } => {
                if rest.is_empty() {
                    return storage.set(index, replacement).map_err(array_error);
                }
                let mut value = storage.get(index).map_err(array_error)?;
                value.store_at(rest, replacement)?;
                storage.set(index, value).map_err(array_error)
            }
            _ => Err(Error::invalid("invalid array path")),
        }
    }

    pub(crate) fn borrow_fixed(&self, path: &[ir::FixedField]) -> Result<Self> {
        let mut array = self;
        for step in path {
            let Self::Aggregate { type_id, fields } = array else {
                return Err(Error::invalid("fixed array field requires a record"));
            };
            if *type_id != step.type_id {
                return Err(Error::invalid("wrong record for fixed array field"));
            }
            array = fields
                .get(step.field_id.0)
                .ok_or_else(|| Error::invalid("unknown fixed array field"))?;
        }
        match array {
            Self::Array { element, values } => Ok(Self::BorrowedFixed {
                element: element.clone(),
                values: values.clone(),
            }),
            _ => Err(Error::invalid("expected a fixed array binding")),
        }
    }
    pub(crate) fn ty(&self) -> ir::Type {
        match self {
            Self::BorrowedFixed { element, .. } | Self::DynamicArray { element, .. } => {
                ir::Type::DynamicArray {
                    element: Box::new(element.clone()),
                }
            }
            Self::Bool(_) => ir::Type::Bool,
            Self::String(_) => ir::Type::String,
            Self::Number(Number::Integer(_, t)) => ir::Type::Integer(*t),
            Self::Number(Number::F32(_)) => ir::Type::F32,
            Self::Number(Number::F64(_)) => ir::Type::F64,
            Self::Aggregate { type_id, .. } => ir::Type::Named(*type_id),
            Self::Array { element, values } => ir::Type::Array {
                element: Box::new(element.clone()),
                length: values.len(),
            },
        }
    }
    pub(crate) fn check(&self, ty: &ir::Type) -> Result<()> {
        // The value already holds its element type. Check it in place,
        // including nested rows, rather than boxing a copy on every read.
        let valid = match self {
            Self::Array { element, values } => matches!(ty,
                ir::Type::Array { element: expected, length }
                    if element == expected.as_ref() && values.len() == *length),
            Self::DynamicArray { element, .. } | Self::BorrowedFixed { element, .. } => {
                matches!(ty, ir::Type::DynamicArray { element: expected } if element == expected.as_ref())
            }
            _ => &self.ty() == ty,
        };
        if valid {
            Ok(())
        } else {
            Err(Error::invalid("value does not match the IR type"))
        }
    }
    pub(crate) fn boolean(self) -> Result<bool> {
        if let Self::Bool(v) = self {
            Ok(v)
        } else {
            Err(Error::invalid("expected bool"))
        }
    }
    pub(crate) fn integer(self, ty: IntegerType) -> Result<i128> {
        if let Self::Number(Number::Integer(v, t)) = self
            && t == ty
            && t.contains(v)
        {
            Ok(v)
        } else {
            Err(Error::invalid("expected a valid integer"))
        }
    }
    pub(crate) fn string(self) -> Result<StringValue> {
        if let Self::String(v) = self {
            Ok(v)
        } else {
            Err(Error::invalid("expected string"))
        }
    }
    pub(crate) fn text(self) -> Result<String> {
        Ok(match self {
            Self::Bool(v) => v.to_string(),
            Self::String(v) => v.text(),
            Self::Number(Number::Integer(v, _)) => v.to_string(),
            Self::Number(Number::F32(v)) => crate::runtime::float_output::f32(v),
            Self::Number(Number::F64(v)) => crate::runtime::float_output::f64(v),
            _ => {
                return Err(Error::invalid(
                    "aggregate display must use common IR expansion",
                ));
            }
        })
    }
    pub(crate) fn number(self) -> Result<Number> {
        if let Self::Number(v) = self {
            Ok(v)
        } else {
            Err(Error::invalid("expected numeric value"))
        }
    }
}

pub(crate) fn numeric_error(error: numeric::Error) -> Error {
    use numeric::NumericConversionFailure as N;
    match error {
        numeric::Error::NumericConversionFailed { reason, .. } => Error::failure(match reason {
            N::OutOfRange => Code::ConversionOutOfRange,
            N::Inexact => Code::ConversionInexact,
            N::NotFinite => Code::ConversionNotFinite,
            N::NaN => Code::ConversionNaN,
            N::NegativeZero => Code::ConversionNegativeZero,
        }),
        _ => Error::invalid("invalid numeric conversion in IR"),
    }
}

pub(crate) fn unary(op: U, value: Value) -> Result<Value> {
    match (op, value) {
        (U::Not, Value::Bool(v)) => Ok(Value::Bool(!v)),
        (U::BitNot, Value::Number(Number::Integer(v, t))) => Ok(Value::Number(Number::Integer(
            v ^ if t.is_signed() { -1 } else { t.maximum() },
            t,
        ))),
        (U::Negate, Value::Number(Number::Integer(v, t))) if t.is_signed() => {
            if !t.contains(-v) {
                return Err(Error::failure(Code::IntegerOverflow));
            }
            Ok(Value::Number(Number::Integer(-v, t)))
        }
        (U::Negate, Value::Number(Number::F32(v))) => Ok(Value::Number(Number::F32(-v))),
        (U::Negate, Value::Number(Number::F64(v))) => Ok(Value::Number(Number::F64(-v))),
        _ => Err(Error::invalid("invalid unary operator for this type")),
    }
}

pub(crate) fn binary(op: B, left: Value, right: Value) -> Result<Value> {
    right.check(&left.ty())?;
    let comparison = matches!(
        op,
        B::Equal | B::NotEqual | B::Less | B::LessEqual | B::Greater | B::GreaterEqual
    );
    match (left, right) {
        (Value::Bool(a), Value::Bool(b)) if matches!(op, B::Equal | B::NotEqual) => {
            Ok(Value::Bool(compare(op, a, b)?))
        }
        (Value::String(a), Value::String(b)) if matches!(op, B::Equal | B::NotEqual) => {
            Ok(Value::Bool(if op == B::Equal { a == b } else { a != b }))
        }
        (Value::Number(Number::Integer(a, t)), Value::Number(Number::Integer(b, _))) => {
            if comparison {
                return Ok(Value::Bool(compare(op, a, b)?));
            }
            if matches!(op, B::ShiftLeft | B::ShiftRight)
                && (b < 0 || b >= i128::from(t.bit_width()))
            {
                return Err(Error::failure(Code::InvalidShiftCount));
            }
            let result = match op {
                B::Add => a.checked_add(b),
                B::Subtract => a.checked_sub(b),
                B::Multiply => a.checked_mul(b),
                B::Divide => {
                    if b == 0 {
                        return Err(Error::failure(Code::DivisionByZero));
                    }
                    let result = a / b;
                    if !t.contains(result) {
                        return Err(Error::failure(Code::DivisionOverflow));
                    }
                    Some(result)
                }
                B::Remainder => {
                    if b == 0 {
                        return Err(Error::failure(Code::RemainderByZero));
                    }
                    Some(a % b)
                }
                B::BitAnd => Some(a & b),
                B::BitOr => Some(a | b),
                B::BitXor => Some(a ^ b),
                B::Wrapping(op) => Some(op.evaluate(t, a, b)),
                B::ShiftLeft => Some(a << b),
                B::ShiftRight => Some(a >> b),
                _ => return Err(Error::invalid("invalid integer operator")),
            }
            .filter(|v| t.contains(*v))
            .ok_or_else(|| Error::failure(Code::IntegerOverflow))?;
            Ok(Value::Number(Number::Integer(result, t)))
        }
        (Value::Number(Number::F32(a)), Value::Number(Number::F32(b))) => {
            if comparison {
                return Ok(Value::Bool(compare(op, a, b)?));
            }
            Ok(Value::Number(Number::F32(match op {
                B::Add => a + b,
                B::Subtract => a - b,
                B::Multiply => a * b,
                B::Divide => a / b,
                _ => return Err(Error::invalid("invalid floating-point operator")),
            })))
        }
        (Value::Number(Number::F64(a)), Value::Number(Number::F64(b))) => {
            if comparison {
                return Ok(Value::Bool(compare(op, a, b)?));
            }
            Ok(Value::Number(Number::F64(match op {
                B::Add => a + b,
                B::Subtract => a - b,
                B::Multiply => a * b,
                B::Divide => a / b,
                _ => return Err(Error::invalid("invalid floating-point operator")),
            })))
        }
        _ => Err(Error::invalid("invalid binary operator for this type")),
    }
}
fn compare<T: PartialEq + PartialOrd>(op: B, a: T, b: T) -> Result<bool> {
    Ok(match op {
        B::Equal => a == b,
        B::NotEqual => a != b,
        B::Less => a < b,
        B::LessEqual => a <= b,
        B::Greater => a > b,
        B::GreaterEqual => a >= b,
        _ => return Err(Error::invalid("expected comparison")),
    })
}
pub(crate) fn numeric_type(ty: &ir::Type) -> Option<NumericType> {
    match ty {
        ir::Type::Integer(t) => Some(NumericType::Integer(*t)),
        ir::Type::F32 => Some(NumericType::F32),
        ir::Type::F64 => Some(NumericType::F64),
        _ => None,
    }
}

pub(crate) fn write_quoted(output: &mut String, text: &str) {
    output.push('"');
    for ch in text.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\0' => output.push_str("\\0"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            ch if ch < ' ' || ch == '\x7f' => output.push_str(&format!("\\u{{{:02x}}}", ch as u32)),
            _ => output.push(ch),
        }
    }
    output.push('"');
}

use crate::runtime::{FailureCode, array_heap::ArrayError, string_heap::HeapError};
pub(crate) fn array_error(e: ArrayError) -> Error {
    match e {
        ArrayError::AllocationSizeOverflow => Error::failure(FailureCode::AllocationSizeOverflow),
        ArrayError::AllocationLimitExceeded => Error::failure(FailureCode::AllocationLimitExceeded),
        ArrayError::AllocationFailed => Error::failure(FailureCode::AllocationFailed),
        ArrayError::IndexOutOfBounds => Error::failure(FailureCode::ArrayIndexOutOfBounds),
        ArrayError::InvalidOwnership => Error::invalid("invalid array ownership"),
    }
}
pub(crate) fn heap_error(e: HeapError) -> Error {
    match e {
        HeapError::AllocationSizeOverflow => Error::failure(FailureCode::AllocationSizeOverflow),
        HeapError::AllocationLimitExceeded => Error::failure(FailureCode::AllocationLimitExceeded),
        HeapError::AllocationFailed => Error::failure(FailureCode::AllocationFailed),
        HeapError::InvalidStringOwnership => Error::invalid("invalid string ownership"),
    }
}

pub(crate) trait AggregateValue: Sized {
    fn integer(value: i128, ty: IntegerType) -> Self;
    fn boolean(value: bool) -> Self;
    fn aggregate(id: ir::TypeId, fields: Vec<Self>) -> Self;
    fn parts(&mut self) -> (ir::TypeId, &mut [Self]);
}
impl AggregateValue for crate::runtime::value::Value {
    fn integer(value: i128, ty: IntegerType) -> Self {
        Self::Number(crate::runtime::numeric::Number::Integer(value, ty))
    }
    fn boolean(value: bool) -> Self {
        Self::Bool(value)
    }
    fn aggregate(type_id: ir::TypeId, fields: Vec<Self>) -> Self {
        Self::Aggregate {
            type_id,
            fields: AggregateFields::Prepared(fields),
        }
    }
    fn parts(&mut self) -> (ir::TypeId, &mut [Self]) {
        match self {
            Self::Aggregate { type_id, fields } => (*type_id, fields.as_mut_slice()),
            _ => unreachable!("prepared process report aggregate"),
        }
    }
}
impl AggregateValue for crate::vm::Value {
    fn integer(value: i128, ty: IntegerType) -> Self {
        Self::Integer(value, ty)
    }
    fn boolean(value: bool) -> Self {
        Self::Bool(value)
    }
    fn aggregate(type_id: ir::TypeId, fields: Vec<Self>) -> Self {
        Self::Aggregate {
            type_id: type_id.0,
            fields: AggregateFields::Prepared(fields),
        }
    }
    fn parts(&mut self) -> (ir::TypeId, &mut [Self]) {
        match self {
            Self::Aggregate { type_id, fields } => (ir::TypeId(*type_id), fields.as_mut_slice()),
            _ => unreachable!("prepared process report aggregate"),
        }
    }
}

pub(crate) trait IoValue:
    AggregateValue + crate::runtime::array_heap::io_values::ArrayIoValue
{
    fn fields(&self, id: ir::TypeId) -> Option<&[Self]>;
    fn text(&self) -> Option<&StringValue>;
}
impl IoValue for crate::runtime::value::Value {
    fn fields(&self, id: ir::TypeId) -> Option<&[Self]> {
        match self {
            Self::Aggregate { type_id, fields } if *type_id == id => Some(fields),
            _ => None,
        }
    }
    fn text(&self) -> Option<&StringValue> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }
}
impl IoValue for crate::vm::Value {
    fn fields(&self, id: ir::TypeId) -> Option<&[Self]> {
        match self {
            Self::Aggregate { type_id, fields } if *type_id == id.0 => Some(fields),
            _ => None,
        }
    }
    fn text(&self) -> Option<&StringValue> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }
}

#[cfg(test)]
mod fixed_array_tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn array_checks_preserve_element_types_and_fixed_lengths() {
        let row = Value::Array {
            element: ir::Type::Bool,
            values: vec![Value::Bool(true)].into(),
        };
        let grid = Value::Array {
            element: row.ty(),
            values: vec![row.clone(), row.clone()].into(),
        };
        let dynamic = Value::DynamicArray {
            element: row.ty(),
            storage: crate::runtime::array_heap::ArrayHeap::new(0)
                .allocate(0, 1)
                .unwrap(),
        };
        let arrays = [
            row.clone(),
            row.borrow_fixed(&[]).unwrap(),
            grid.clone(),
            grid.borrow_fixed(&[]).unwrap(),
            dynamic,
        ];
        let different_length = ir::Type::Array {
            element: Box::new(ir::Type::Bool),
            length: 2,
        };
        for value in &arrays {
            let actual = value.ty();
            for ty in arrays
                .iter()
                .map(Value::ty)
                .chain([different_length.clone(), ir::Type::Bool])
            {
                assert_eq!(
                    value.check(&ty).is_ok(),
                    actual == ty,
                    "{actual:?} vs {ty:?}"
                );
            }
        }
    }

    #[test]
    fn writing_a_shared_row_detaches_once_and_preserves_other_rows() {
        let row = Value::Array {
            element: ir::Type::Bool,
            values: vec![Value::Bool(false)].into(),
        };
        let mut grid = Value::Array {
            element: row.ty(),
            values: vec![row.clone(), row].into(),
        };
        let saved = grid.clone();
        fn rows(grid: &Value) -> &[Value] {
            let Value::Array { values, .. } = grid else {
                panic!()
            };
            values
        }
        grid.store_at(&[1, 0], Value::Bool(true)).unwrap();
        assert!(matches!(rows(&rows(&saved)[1])[0], Value::Bool(false)));
        assert!(matches!(rows(&rows(&grid)[1])[0], Value::Bool(true)));
        assert_eq!(
            rows(&rows(&saved)[0]).as_ptr(),
            rows(&rows(&grid)[0]).as_ptr()
        );
        let root = rows(&grid).as_ptr();
        let changed = rows(&rows(&grid)[1]).as_ptr();
        grid.store_at(&[1, 0], Value::Bool(false)).unwrap();
        assert_eq!(root, rows(&grid).as_ptr());
        assert_eq!(changed, rows(&rows(&grid)[1]).as_ptr());
    }

    #[test]
    fn a_field_view_shares_only_the_selected_array() {
        let left: Rc<[Value]> = vec![Value::Bool(false)].into();
        let right: Rc<[Value]> = vec![Value::Bool(true)].into();
        let pair = Value::Aggregate {
            type_id: ir::TypeId(0),
            fields: AggregateFields::Shared(
                [&left, &right]
                    .map(|values| Value::Array {
                        element: ir::Type::Bool,
                        values: values.clone(),
                    })
                    .into(),
            ),
        };
        let field = ir::FixedField {
            type_id: ir::TypeId(0),
            field_id: ir::FieldId(1),
            field_name: "right".into(),
        };
        let Value::BorrowedFixed { values, .. } = pair.borrow_fixed(&[field]).unwrap() else {
            panic!()
        };
        assert!(Rc::ptr_eq(&values, &right));
        assert_eq!(Rc::strong_count(&left), 2);
        assert_eq!(Rc::strong_count(&right), 3);
    }

    #[test]
    fn a_borrow_shares_fixed_element_storage_and_an_owned_write_detaches() {
        let mut original: Rc<[Value]> = vec![Value::Bool(true)].into();
        let source = Value::Array {
            element: ir::Type::Bool,
            values: original.clone(),
        };
        let Value::BorrowedFixed { values, .. } = source.borrow_fixed(&[]).unwrap() else {
            panic!()
        };
        assert!(Rc::ptr_eq(&values, &original));
        Rc::make_mut(&mut original)[0] = Value::Bool(false);
        assert!(matches!(values[0], Value::Bool(true)));
        assert!(matches!(original[0], Value::Bool(false)));
    }
}
