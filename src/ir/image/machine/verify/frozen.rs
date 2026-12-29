//! A frozen record is constructed in declaration order, including defaults
//! and inactive enum fields. Only an exact copy may use that instruction form.
use super::super::{FieldSlot, SourceRange, Step};
use super::{Body, Op, VmImage};
use crate::ir::image::{Integer, Node, Scalar, VM_CONSTANT_FUNCTIONS, VM_DATA_CONSTANTS, Value};

#[derive(Clone, Copy)]
pub(super) struct Part {
    pub interior: bool,
    // The IR reference and its computed value have different origins.
    pub reference: Option<usize>,
}

// The table pairs the last instruction of each copy with its declaration.
// Read backwards, consuming each literal once. No branch can supply a different
// operand halfway through a copy.
pub(super) fn verify(
    body: &Body,
    image: &VmImage,
    nodes: &mut super::HashSet<usize>,
) -> Result<Vec<Option<Part>>, &'static str> {
    if body.constant_uses.is_empty() {
        return Ok(Vec::new());
    }
    let steps = &body.instructions;
    let mut parts = vec![None; steps.len()];
    if image.vm_format_version < VM_DATA_CONSTANTS {
        return Err("constant copies require VM 49");
    }
    let mut next = steps.len();
    for &(last, index, reference) in body.constant_uses.iter().rev() {
        if reference >= super::super::node_limit(image.vm_format_version)
            || !nodes.insert(reference)
        {
            return Err("invalid VM constant reference");
        }
        if last >= next {
            return Err("misordered constant copies");
        }
        let c = image.constants.get(index).ok_or("missing VM constant")?;
        let (_, span) = steps[last]
            .origin
            .as_ref()
            .ok_or("missing constant use origin")?;
        let mut at = last + 1;
        let integers = image.vm_format_version == VM_CONSTANT_FUNCTIONS;
        let matches = match (&c.frozen, &c.value, &c.array_value) {
            (Some(value), None, None) => copy(value, span, steps, &mut at),
            (None, Some(value), None) if integers => integer(value.op, span, steps, &mut at),
            (None, None, Some(row)) if integers => integer_row(&row.op, span, steps, &mut at),
            _ => return Err("missing VM constant"),
        };
        if span.is_empty() || !matches {
            return Err("VM instructions differ from constant");
        }
        for (offset, part) in parts[at..=last].iter_mut().enumerate() {
            *part = Some(Part {
                interior: offset != 0,
                reference: (at + offset == last).then_some(reference),
            });
        }
        next = at;
    }
    Ok(parts)
}

fn previous<'a>(span: &SourceRange, steps: &'a [Step], at: &mut usize) -> Option<&'a Op> {
    *at = at.checked_sub(1)?;
    let step = &steps[*at];
    (step.origin.as_ref()?.1 == *span).then_some(&step.op)
}

// Integer declarations store the type even for the dedicated i64 push instruction.
fn integer(value: Integer, span: &SourceRange, steps: &[Step], at: &mut usize) -> bool {
    match previous(span, steps, at) {
        Some(Op::I64(n)) => value.ty == Scalar::I64 && value.value == i128::from(*n),
        Some(Op::Integer(n)) => {
            value.ty != Scalar::I64 && value.ty == n.ty && value.value == n.value
        }
        _ => false,
    }
}

fn integer_row(
    values: &[Node<Integer>],
    span: &SourceRange,
    steps: &[Step],
    at: &mut usize,
) -> bool {
    let Some(Op::Array(array)) = previous(span, steps, at) else {
        return false;
    };
    let element = array.element.ir();
    values.len() == array.length
        && values
            .iter()
            .rev()
            .all(|v| v.op.ty.ir() == element && integer(v.op, span, steps, at))
}

fn copy(value: &Node<Value>, span: &SourceRange, steps: &[Step], at: &mut usize) -> bool {
    let Some(op) = previous(span, steps, at) else {
        return false;
    };
    // Compare the compiler spelling first. This bounds the work per use
    // even if an input repeats a reference to a malformed long float string.
    let float_text = crate::ir::builder::float_text;
    match (&value.op, op) {
        (Value::Bool(x), Op::Bool(y)) => x == y,
        (Value::String(x), Op::String(y)) => x == y,
        (Value::I64(x), Op::I64(y)) => x == y,
        (Value::Integer(x), Op::Integer(y)) => x.ty == y.ty && x.value == y.value,
        (Value::F32(s), Op::F32Bits(bits)) => {
            *s == float_text(f32::from_bits(*bits).into())
                && s.parse::<f32>().is_ok_and(|x| x.to_bits() == *bits)
        }
        (Value::F64(s), Op::F64Bits(bits)) => {
            *s == float_text(f64::from_bits(*bits))
                && s.parse::<f64>().is_ok_and(|x| x.to_bits() == *bits)
        }
        (Value::Array { element, values }, Op::Array(a)) => {
            *element == a.element
                && values.len() == a.length
                && values.iter().rev().all(|v| copy(v, span, steps, at))
        }
        (
            Value::Construct {
                record,
                base: None,
                fields,
            },
            Op::Construct {
                record: id,
                has_base: false,
                fields: slots,
            },
        ) => {
            record == id
                && fields.len() == slots.len()
                && fields
                    .iter()
                    .zip(slots)
                    .enumerate()
                    .rev()
                    .all(|(n, (f, slot))| {
                        matches!(slot, FieldSlot::Generated { generated } if *generated == n)
                            && copy(&f.value, span, steps, at)
                    })
        }
        _ => false,
    }
}
