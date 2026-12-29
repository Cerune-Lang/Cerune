//! Validate every dependency, including skipped operands, before recomputing
//! a data expression. The bounded scalar call check lives in calls.rs.
use super::*;
use crate::ir::{DEFAULT_STRING_HEAP_LIMIT, FieldValueOrigin, builder::float_text};
use crate::runtime::{
    numeric::{self as numbers, Number},
    string_heap::StringHeap,
    value::{self as runtime, Value as V},
};
use ExprKind as E;

pub(super) fn check(
    initializer: &Expr,
    frozen: &Expr,
    references: &mut Vec<(usize, Span)>,
    records: &[records::Record],
) -> Result<(), &'static str> {
    inspect(initializer, references, false, false)?;
    let mut strings = StringHeap::new(DEFAULT_STRING_HEAP_LIMIT);
    let value = evaluate(initializer, &mut strings, records)?;
    if !agrees(&value, frozen) {
        return Err("constant value differs from its initializer");
    }
    Ok(())
}

// Decoder checked the types, field origins and declaration indices. Reject
// operations that are legal at run time but not in a constant expression.
pub(super) fn inspect(
    expr: &Expr,
    references: &mut Vec<(usize, Span)>,
    generated: bool,
    allow_calls: bool,
) -> Result<(), &'static str> {
    let span = expr.span;
    if span.start() >= span.end() {
        return Err("empty constant expression");
    }
    let mut previous = span.start();
    let mut operand = |child: &Expr| {
        if child.span.source_id() != span.source_id()
            || child.span.start() < previous
            || child.span.end() > span.end()
        {
            return Err("invalid constant operand position");
        }
        previous = child.span.end();
        inspect(child, references, false, allow_calls)
    };
    match &expr.kind {
        E::Integer(_) | E::Boolean(_) | E::Float { .. } | E::String(_) => {}
        E::Constant { id, .. } => references.push((*id, span)),
        E::Unary { value, .. }
        | E::ConvertInteger {
            syntax: ConversionSyntax::Explicit | ConversionSyntax::Compact,
            value,
            ..
        }
        | E::ConvertNumeric { value, .. }
        | E::StringByteLength { value }
        | E::FieldAccess { base: value, .. } => operand(value)?,
        E::ArrayLength { value } if matches!(value.ty, Type::Array { .. }) => operand(value)?,
        E::ConvertInteger {
            syntax: ConversionSyntax::StringIndex,
            value,
            ..
        } => {
            let E::StringByteAt { value: text, index } = &value.kind else {
                return Err("missing constant string lookup");
            };
            operand(text)?;
            operand(index)?;
        }
        E::Binary { left, right, .. }
        | E::Logical { left, right, .. }
        | E::StringConcat { left, right }
        | E::Index {
            base: left,
            index: right,
        } => {
            operand(left)?;
            operand(right)?;
        }
        E::Conditional {
            syntax: crate::source::SelectionSyntax::If,
            condition,
            then_value,
            else_value,
        } => {
            operand(condition)?;
            operand(then_value)?;
            operand(else_value)?;
        }
        // The compiler fills unused enum rows with one shared source range.
        E::Array(items) if generated => {
            for item in items {
                if item.span != span {
                    return Err("invalid generated array position");
                }
                inspect(item, references, true, allow_calls)?;
            }
        }
        E::Call { arguments, .. } if allow_calls => {
            for argument in arguments {
                operand(argument)?;
            }
        }
        E::Array(items) => {
            for item in items {
                operand(item)?;
            }
        }
        E::Construct { base, fields, .. } => {
            if let Some(base) = base {
                operand(base)?;
            }
            // Defaults point to the field declaration, possibly in another file.
            for field in fields {
                inspect(
                    &field.value,
                    references,
                    matches!(field.origin, FieldValueOrigin::Generated { .. }),
                    allow_calls,
                )?;
            }
        }
        _ => return Err("unsupported constant expression"),
    }
    Ok(())
}

fn evaluate(
    expr: &Expr,
    strings: &mut StringHeap,
    records: &[records::Record],
) -> Result<V, &'static str> {
    const INVALID: &str = "invalid constant operand";
    let mut eval = |child: &Expr| evaluate(child, strings, records);
    let result = match &expr.kind {
        E::Boolean(b) => V::Bool(*b),
        E::String(s) => V::String(s.clone().into()),
        E::Integer(n) => {
            let Type::Integer(ty) = expr.ty else {
                return Err(INVALID);
            };
            V::Number(Number::Integer(*n, ty))
        }
        E::Float { text } => V::Number(match expr.ty {
            Type::F32 => Number::F32(text.parse().map_err(|_| INVALID)?),
            Type::F64 => Number::F64(text.parse().map_err(|_| INVALID)?),
            _ => return Err(INVALID),
        }),
        E::Constant { value, .. } => eval(value)?,
        E::Unary { op, value } => {
            runtime::unary(*op, eval(value)?).map_err(|_| "invalid constant arithmetic")?
        }
        E::Binary { op, left, right }
            if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
                && matches!(left.ty, Type::Array { .. } | Type::Named(_)) =>
        {
            let same = equal(&eval(left)?, &eval(right)?, records)?;
            V::Bool(if *op == BinaryOp::Equal { same } else { !same })
        }
        E::Binary { op, left, right } => runtime::binary(*op, eval(left)?, eval(right)?)
            .map_err(|_| "invalid constant arithmetic")?,
        E::Conditional {
            syntax: crate::source::SelectionSyntax::If,
            condition,
            then_value,
            else_value,
        } => {
            let test = eval(condition)?.boolean().map_err(|_| INVALID)?;
            eval(if test { then_value } else { else_value })?
        }
        E::Logical { op, left, right } => {
            let test = eval(left)?.boolean().map_err(|_| INVALID)?;
            match (op, test) {
                (LogicalOp::And, false) | (LogicalOp::Or, true) => V::Bool(test),
                _ => eval(right)?,
            }
        }
        E::ConvertInteger {
            from, to, value, ..
        } => {
            let n = eval(value)?.integer(*from).map_err(|_| INVALID)?;
            if !to.contains(n) {
                return Err("constant conversion out of range");
            }
            V::Number(Number::Integer(n, *to))
        }
        E::ConvertNumeric {
            from,
            to,
            value,
            mode,
            ..
        } => {
            let input = eval(value)?.number().map_err(|_| INVALID)?;
            V::Number(
                numbers::convert_with_mode(input, *from, *to, *mode)
                    .map_err(|_| "invalid constant conversion")?,
            )
        }
        E::StringConcat { left, right } => {
            let a = eval(left)?.string().map_err(|_| INVALID)?;
            let b = eval(right)?.string().map_err(|_| INVALID)?;
            let text = strings
                .concat(&a, &b)
                .map_err(|_| "invalid constant concatenation")?;
            strings.manage(&a, false).map_err(|_| INVALID)?;
            strings.manage(&b, false).map_err(|_| INVALID)?;
            V::String(text)
        }
        E::StringByteLength { value } => {
            let text = eval(value)?.string().map_err(|_| INVALID)?;
            V::Number(Number::Integer(text.len() as i128, IntegerType::I64))
        }
        E::StringByteAt { value, index } => {
            let text = eval(value)?.string().map_err(|_| INVALID)?;
            let i = eval(index)?
                .integer(IntegerType::I64)
                .map_err(|_| INVALID)?;
            V::Number(Number::Integer(text.byte_at(i), IntegerType::I64))
        }
        E::Array(items) => {
            let Type::Array { element, .. } = &expr.ty else {
                return Err(INVALID);
            };
            V::Array {
                element: (**element).clone(),
                values: items.iter().map(eval).collect::<Result<_, _>>()?,
            }
        }
        E::ArrayLength { value } => {
            let Type::Array { length, .. } = value.ty else {
                return Err(INVALID);
            };
            // Constant use sites already carry a checked copy. Evaluate other
            // operands even if their static length is known (e.g. [1 / 0]).
            if !matches!(value.kind, E::Constant { .. }) {
                eval(value)?;
            }
            V::Number(Number::Integer(length as i128, IntegerType::I64))
        }
        E::Index { base, index } => {
            let index_of = |i: V| {
                let n = i.integer(IntegerType::I64).map_err(|_| INVALID)?;
                usize::try_from(n).map_err(|_| INVALID)
            };
            const BOUNDS: &str = "constant array index out of range";
            if let E::Constant { value, .. } = &base.kind {
                // A single lookup in a constant table needs only the selected row.
                let E::Array(items) = &value.kind else {
                    return Err(INVALID);
                };
                let i = index_of(eval(index)?)?;
                eval(items.get(i).ok_or(BOUNDS)?)?
            } else {
                let V::Array { values, .. } = eval(base)? else {
                    return Err(INVALID);
                };
                let i = index_of(eval(index)?)?;
                values.get(i).cloned().ok_or(BOUNDS)?
            }
        }
        E::Construct {
            type_id,
            base,
            fields,
            ..
        } => {
            // Evaluate in source order, then store by field ID.
            let mut values = if let Some(base) = base {
                let V::Aggregate { fields, .. } = eval(base)? else {
                    return Err(INVALID);
                };
                fields.into_iter().map(Some).collect::<Vec<_>>()
            } else {
                vec![None; fields.len()]
            };
            for field in fields {
                *values.get_mut(field.id.0).ok_or(INVALID)? = Some(eval(&field.value)?);
            }
            V::Aggregate {
                type_id: *type_id,
                fields: values.into_iter().collect::<Option<_>>().ok_or(INVALID)?,
            }
        }
        E::FieldAccess { field_id, base, .. } => {
            let V::Aggregate { mut fields, .. } = eval(base)? else {
                return Err(INVALID);
            };
            if field_id.0 >= fields.len() {
                return Err(INVALID);
            }
            fields.swap_remove(field_id.0)
        }
        _ => return Err("unsupported constant expression"),
    };
    result.check(&expr.ty).map_err(|_| INVALID)?;
    Ok(result)
}

// Mirror aggregate equality lowering without invoking an image helper.
// Compare scalars with runtime semantics, including NaN and signed zero.
fn equal(left: &V, right: &V, records: &[records::Record]) -> Result<bool, &'static str> {
    const INVALID: &str = "invalid constant comparison";
    let (a, b, active) = match (left, right) {
        (V::Array { values: a, .. }, V::Array { values: b, .. }) => (a.as_ref(), b.as_ref(), None),
        (
            V::Aggregate { type_id, fields: a },
            V::Aggregate {
                type_id: other,
                fields: b,
            },
        ) => {
            if type_id != other {
                return Err(INVALID);
            }
            let def = records::get(records, type_id.0)?;
            let active = if let Some(variants) = &def.variants {
                let tag = |fields: &[V]| {
                    let Some(V::Number(Number::Integer(n, IntegerType::I64))) = fields.first()
                    else {
                        return Err(INVALID);
                    };
                    usize::try_from(*n)
                        .ok()
                        .filter(|&i| i < variants.len())
                        .ok_or(INVALID)
                };
                let index = tag(a)?;
                if index != tag(b)? {
                    return Ok(false);
                }
                Some((def, variants[index].as_str()))
            } else {
                None
            };
            (a.as_slice(), b.as_slice(), active)
        }
        _ => {
            return runtime::binary(BinaryOp::Equal, left.clone(), right.clone())
                .and_then(V::boolean)
                .map_err(|_| INVALID);
        }
    };
    if a.len() != b.len() {
        return Err(INVALID);
    }
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if let Some((def, variant)) = active
            && def.payload_variant(i) != Some(variant)
        {
            continue;
        }
        if !equal(x, y, records)? {
            return Ok(false);
        }
    }
    Ok(true)
}

// A frozen float preserves the sign of zero. The builder writes all NaNs as "nan".
fn agrees(value: &V, frozen: &Expr) -> bool {
    if value.ty() != frozen.ty {
        return false;
    }
    match (value, &frozen.kind) {
        (V::Bool(b), E::Boolean(expected)) => b == expected,
        (V::String(text), E::String(expected)) => &*text.borrow_text() == expected,
        (V::Number(Number::Integer(n, _)), E::Integer(expected)) => n == expected,
        (V::Number(Number::F32(n)), E::Float { text }) => float_text(f64::from(*n)) == *text,
        (V::Number(Number::F64(n)), E::Float { text }) => float_text(*n) == *text,
        (V::Array { values, .. }, E::Array(items)) => {
            values.len() == items.len() && values.iter().zip(items).all(|(v, item)| agrees(v, item))
        }
        // frozen_record has checked each generated field's ID, order and span.
        (
            V::Aggregate { fields: values, .. },
            E::Construct {
                base: None, fields, ..
            },
        ) => {
            values.len() == fields.len()
                && values
                    .iter()
                    .zip(fields)
                    .all(|(v, field)| agrees(v, &field.value))
        }
        _ => false,
    }
}
