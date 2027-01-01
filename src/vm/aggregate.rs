//! VM records, enum payloads and function values.
use super::{BytecodeProgram, Type, Value, VmErrorKind, VmResult};
use crate::bytecode::ConstructField;
use std::rc::Rc;

// A bytecode load can share immutable fields. I/O allocates a Vec before
// the external operation and hands its completed result to the VM as-is.
#[derive(Debug, Clone)]
pub(crate) enum AggregateFields {
    Shared(Rc<[Value]>),
    Prepared(Vec<Value>),
}

impl std::ops::Deref for AggregateFields {
    type Target = [Value];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Shared(fields) => fields,
            Self::Prepared(fields) => fields,
        }
    }
}

impl AggregateFields {
    pub(crate) fn as_mut_slice(&mut self) -> &mut [Value] {
        match self {
            Self::Shared(fields) => Rc::make_mut(fields),
            Self::Prepared(fields) => fields,
        }
    }

    pub(super) fn into_field(self, index: usize) -> Value {
        match self {
            Self::Shared(values) => values[index].clone(),
            Self::Prepared(mut values) => values.swap_remove(index),
        }
    }
}

fn put_in_declaration_order(
    type_id: usize,
    fields: &[ConstructField],
    values: &mut [Value],
    positions: &mut Vec<usize>,
) -> VmResult<()> {
    // Each destination points to its source on the operand stack.
    positions.clear();
    positions.resize(fields.len(), usize::MAX);
    for (source, field) in fields.iter().enumerate() {
        positions[field.field_id] = source;
    }
    if let Some(id) = positions.iter().position(|&source| source == usize::MAX) {
        return Err(VmErrorKind::InvalidField {
            type_id,
            field_id: id,
        });
    }
    // Follow each permutation cycle once, marking settled positions.
    for first in 0..values.len() {
        let mut dest = first;
        loop {
            let source = std::mem::replace(&mut positions[dest], dest);
            if source == first {
                break;
            }
            values.swap(dest, source);
            dest = source;
        }
    }
    Ok(())
}

pub(super) fn construct(
    program: &BytecodeProgram,
    type_id: usize,
    fields: &[ConstructField],
    has_base: bool,
    stack: &mut Vec<Value>,
    positions: &mut Vec<usize>,
) -> VmResult<Value> {
    let definition = program
        .type_definitions
        .get(type_id)
        .ok_or(VmErrorKind::InvalidType { type_id })?;
    let invalid = |field_id| VmErrorKind::InvalidField { type_id, field_id };
    // Expressions have already run in source order. Check from the top of the
    // stack so a malformed instruction reports the same first error as pop.
    let mut top = stack.iter().rev();
    let complete = fields.len() == definition.fields.len();
    let mut ordered = complete;
    for (index, field) in fields.iter().enumerate().rev() {
        let value = top.next().ok_or(VmErrorKind::StackUnderflow)?;
        let id = field.field_id;
        let expected = definition.fields.get(id).ok_or_else(|| invalid(id))?;
        value.check_type(&expected.ty)?;
        ordered &= id == index;
    }

    let start = (stack.len() - fields.len())
        .checked_sub(usize::from(has_base))
        .ok_or(VmErrorKind::StackUnderflow)?;
    if !has_base && complete && !ordered {
        put_in_declaration_order(type_id, fields, &mut stack[start..], positions)?;
        ordered = true;
    }
    let mut inputs = stack.drain(start..);
    let base = if has_base {
        match inputs.next().ok_or(VmErrorKind::StackUnderflow)? {
            Value::Aggregate {
                type_id: id,
                fields,
            } if id == type_id => Some(fields),
            other => {
                return Err(VmErrorKind::TypeMismatch {
                    expected: Type::Named(type_id),
                    actual: other.ty(),
                });
            }
        }
    } else {
        None
    };

    let fields = match base {
        // Take the operands in place when source and declaration order agree.
        None if ordered => AggregateFields::Shared(inputs.collect()),
        Some(mut result) if result.len() == definition.fields.len() => {
            if !fields.is_empty() {
                let dest = result.as_mut_slice();
                for (field, value) in fields.iter().zip(inputs).rev() {
                    dest[field.field_id] = value;
                }
            }
            result
        }
        // A mismatched base can supply only the declared fields it contains.
        inherited => {
            let mut by_id = vec![None; definition.fields.len()];
            for (field, value) in fields.iter().zip(inputs).rev() {
                by_id[field.field_id] = Some(value);
            }
            if let Some(original) = inherited {
                for (slot, value) in by_id.iter_mut().zip(original.iter()) {
                    if slot.is_none() {
                        *slot = Some(value.clone());
                    }
                }
            }
            if let Some(id) = by_id.iter().position(Option::is_none) {
                return Err(invalid(id));
            }
            AggregateFields::Shared(by_id.into_iter().map(Option::unwrap).collect())
        }
    };
    Ok(Value::Aggregate { type_id, fields })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::FieldOrigin;
    use crate::runtime::value::AggregateValue;

    fn field(field_id: usize) -> ConstructField {
        ConstructField {
            field_id,
            origin: FieldOrigin::Explicit,
        }
    }

    fn pair() -> BytecodeProgram {
        crate::compile_to_bytecode(
            "type Pair { a: bool, b: bool } p: Pair = Pair { a: true, b: false }; print(p.a);",
        )
        .unwrap()
    }

    #[test]
    fn bytecode_loads_share_fields_until_a_record_is_updated() {
        let p = pair();
        let mut scratch = Vec::new();
        let mut stack = vec![Value::Bool(false), Value::Bool(true)];
        let original = construct(
            &p,
            0,
            &[field(1), field(0)],
            false,
            &mut stack,
            &mut scratch,
        )
        .unwrap();
        let Value::Aggregate {
            fields: initial, ..
        } = &original
        else {
            panic!()
        };
        stack.push(original.clone());
        let Value::Aggregate { fields: loaded, .. } = &stack[0] else {
            panic!()
        };
        assert!(std::ptr::eq(&**initial, &**loaded));
        stack.push(Value::Bool(true));
        let updated = construct(&p, 0, &[field(1)], true, &mut stack, &mut scratch).unwrap();
        let Value::Aggregate { fields, .. } = updated else {
            panic!()
        };
        assert!(matches!(
            &**initial,
            [Value::Bool(true), Value::Bool(false)]
        ));
        assert!(matches!(&*fields, [Value::Bool(true), Value::Bool(true)]));
        assert!(stack.is_empty());
    }

    #[test]
    fn io_transfers_prepared_storage_and_only_supplies_declared_fields() {
        let p = pair();
        let fields = vec![Value::Bool(true)];
        let start = fields.as_ptr();
        let mut base = Value::aggregate(crate::ir::TypeId(0), fields);
        assert_eq!(start, base.parts().1.as_ptr());
        let mut stack = vec![base.clone()];
        assert_eq!(
            construct(&p, 0, &[], true, &mut stack, &mut vec![]).unwrap_err(),
            VmErrorKind::InvalidField {
                type_id: 0,
                field_id: 1
            }
        );
        let mut stack = vec![base, Value::Bool(false)];
        let completed = construct(&p, 0, &[field(1)], true, &mut stack, &mut vec![]).unwrap();
        let mut stack = vec![Value::aggregate(
            crate::ir::TypeId(0),
            vec![Value::Bool(true), Value::Bool(false), Value::Bool(true)],
        )];
        let trimmed = construct(&p, 0, &[], true, &mut stack, &mut vec![]).unwrap();
        for value in [completed, trimmed] {
            let Value::Aggregate { fields, .. } = value else {
                panic!()
            };
            assert!(matches!(&*fields, [Value::Bool(true), Value::Bool(false)]));
        }
    }

    #[test]
    fn four_field_orders_preserve_values_and_report_the_first_missing_field() {
        let p = crate::compile_to_bytecode(
            "type Row { a:i64, b:i64, c:i64, d:i64 }
             r: Row = Row { a:1, b:2, c:3, d:4 }; print(r.d);",
        )
        .unwrap();
        let mut scratch = Vec::new();
        // All 24 permutations plus the 232 orders containing a duplicate.
        for n in 0..256usize {
            let order = [
                field(n % 4),
                field(n / 4 % 4),
                field(n / 16 % 4),
                field(n / 64),
            ];
            let mut stack = vec![Value::Bool(true)];
            stack.extend(
                order
                    .iter()
                    .map(|f| Value::Integer(f.field_id as i128, crate::types::IntegerType::I64)),
            );
            let result = construct(&p, 0, &order, false, &mut stack, &mut scratch);
            if let Some(field_id) = (0..4).find(|id| order.iter().all(|f| f.field_id != *id)) {
                assert_eq!(
                    result.unwrap_err(),
                    VmErrorKind::InvalidField {
                        type_id: 0,
                        field_id
                    }
                );
            } else {
                let Value::Aggregate { fields, .. } = result.unwrap() else {
                    panic!()
                };
                assert!(matches!(stack.as_slice(), [Value::Bool(true)]));
                assert_eq!(fields.len(), 4);
                for (id, value) in fields.iter().enumerate() {
                    assert!(matches!(value, Value::Integer(n, _) if *n == id as i128));
                }
            }
        }
    }

    #[test]
    fn a_bad_constructor_reports_the_first_error_from_the_stack_top() {
        let p = pair();
        // The invalid field is checked only when both operands exist.
        let both = [field(2), field(1)];
        for (mut stack, expected) in [
            (vec![Value::Bool(true)], VmErrorKind::StackUnderflow),
            (
                vec![Value::Bool(true), Value::Bool(false)],
                VmErrorKind::InvalidField {
                    type_id: 0,
                    field_id: 2,
                },
            ),
        ] {
            assert_eq!(
                construct(&p, 0, &both, false, &mut stack, &mut vec![]).unwrap_err(),
                expected
            );
        }
    }
}
