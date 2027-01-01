//! Source constructors write the tag, the selected fields in source order,
//! then zeros for the other variants. Generated attempt results use declaration
//! order. Check both forms in the IR and on the VM operand stack.
use super::*;
use crate::runtime::FailureCode;

// The checks in ir::aggregates::recovery can emit these Stop codes.
pub(in crate::ir::image) fn failure_code(name: &str) -> Option<FailureCode> {
    use FailureCode::*;
    [
        IntegerOverflow,
        DivisionByZero,
        DivisionOverflow,
        RemainderByZero,
        InvalidShiftCount,
        IntegerConversionOutOfRange,
        ConversionOutOfRange,
        ConversionInexact,
        ConversionNotFinite,
        ConversionNaN,
        ConversionNegativeZero,
        ArrayIndexOutOfBounds,
        ArrayRangeOutOfBounds,
    ]
    .into_iter()
    .find(|code| code.name() == name)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ir::image) enum Fact {
    Unknown,
    // A checked difference used as a length, never as a variant tag.
    ZeroLength,
    EmptyArray,
    // A deep copy of a dynamic record field allocates length(source) - 0.
    ArrayLength,
    CopyLength,
    CopiedArray,
    // Only a literal i64 can be a tag. For other types zero denotes a
    // literal false, empty string, positive zero or all-zero fixed array.
    Literal(usize),
    StopCode,
    // A checked Stop constructor or the error forwarded from a protected call.
    CapturedStop,
    // An all-generated product used only to fill an inactive payload.
    Fill,
}

impl Fact {
    pub(in crate::ir::image) fn difference(left: Self, right: Self) -> Self {
        match (left, right) {
            (Self::ArrayLength, Self::Literal(0)) => Self::CopyLength,
            (Self::Literal(a), Self::Literal(b)) if a == b => Self::ZeroLength,
            _ => Self::Unknown,
        }
    }

    pub(in crate::ir::image) fn allocation(count: Self) -> Self {
        match count {
            Self::CopyLength => Self::CopiedArray,
            Self::Literal(0) | Self::ZeroLength => Self::EmptyArray,
            _ => Self::Unknown,
        }
    }

    pub(in crate::ir::image) fn integer(n: i128) -> Self {
        usize::try_from(n).map_or(Self::Unknown, Self::Literal)
    }

    pub(in crate::ir::image) fn zero(yes: bool) -> Self {
        if yes { Self::Literal(0) } else { Self::Unknown }
    }

    pub(in crate::ir::image) fn string(s: &str) -> Self {
        if s.is_empty() {
            Self::Literal(0)
        } else if failure_code(s).is_some() {
            Self::StopCode
        } else {
            Self::Unknown
        }
    }

    pub(in crate::ir::image) fn projection(
        records: &[Record],
        record: usize,
        field: usize,
        stop: usize,
    ) -> Self {
        if field == 2 && attempt::result(records, record, stop) {
            Self::CapturedStop
        } else {
            Self::Unknown
        }
    }
}

impl Decoder<'_> {
    // Binding ids are unique. The decoder also checks scope on every read.
    pub(in crate::ir::image) fn fact(&self, e: &Expr) -> Fact {
        match &e.kind {
            ExprKind::Integer(n) => Fact::integer(*n),
            ExprKind::Binary {
                op: BinaryOp::Subtract,
                left,
                right,
            } if e.ty == I64 => Fact::difference(self.fact(left), self.fact(right)),
            ExprKind::ArrayLength { value } if matches!(value.ty, Type::DynamicArray { .. }) => {
                Fact::ArrayLength
            }
            ExprKind::ArrayAllocate { length, .. } => Fact::allocation(self.fact(length)),
            ExprKind::Float { text } => Fact::zero(text.parse::<f64>() == Ok(0.0)),
            ExprKind::Boolean(b) => Fact::zero(!b),
            ExprKind::String(s) => Fact::string(s),
            ExprKind::FieldAccess {
                type_id, field_id, ..
            } => self.stop.map_or(Fact::Unknown, |stop| {
                Fact::projection(self.records, type_id.0, field_id.0, stop)
            }),
            ExprKind::Array(items) => {
                Fact::zero(items.iter().all(|v| self.fact(v) == Fact::Literal(0)))
            }
            ExprKind::Variable { id, .. } => self
                .temporary_values
                .get(id)
                .copied()
                .unwrap_or(Fact::Unknown),
            ExprKind::Construct { .. } => self
                .construct_values
                .get(&e.id)
                .copied()
                .unwrap_or(Fact::Unknown),
            _ => Fact::Unknown,
        }
    }
}

pub(in crate::ir::image) struct Input {
    pub id: usize,
    pub generated: bool,
    pub default: bool,
    pub fact: Fact,
}

fn captured_stop(inputs: &[Input], site: &SourceRange) -> Result<Fact, &'static str> {
    let [code, node, file, start, end] = inputs else {
        return Err("incomplete generated Stop");
    };
    if code.fact != Fact::StopCode
        || !matches!(node.fact, Fact::Literal(id) if id < ir_node_limit(IR_STOP_CAPTURE))
        || site.is_empty()
        || file.fact != Fact::Literal(site.file_id())
        || start.fact != Fact::Literal(site.start as usize)
        || end.fact != Fact::Literal(site.end as usize)
    {
        return Err("invalid generated Stop code or location");
    }
    Ok(Fact::CapturedStop)
}

fn captured_result(inputs: &[Input]) -> Result<Fact, &'static str> {
    let [tag, value, error] = inputs else {
        return Err("incomplete generated Result");
    };
    match (tag.fact, value.fact, error.fact) {
        (Fact::Literal(0), value, Fact::Fill) if value != Fact::Fill => Ok(Fact::Unknown),
        (Fact::Literal(1), Fact::Literal(0), Fact::CapturedStop) => Ok(Fact::Unknown),
        _ => Err("invalid generated Result payload"),
    }
}

// Generated for both a guarded match and a display branch.
pub(in crate::ir::image) fn tag_test(
    expr: &Expr,
    records: &[Record],
) -> Option<(BindingId, usize, usize)> {
    resolve_tag(expr, records, std::convert::identity)
}

pub(super) fn resolve_tag<'a>(
    expr: &'a Expr,
    records: &[Record],
    mut resolve: impl FnMut(&'a Expr) -> &'a Expr,
) -> Option<(BindingId, usize, usize)> {
    let expr = resolve(expr);
    let ExprKind::Binary {
        op: BinaryOp::Equal,
        left,
        right,
    } = &expr.kind
    else {
        return None;
    };
    let left = resolve(left);
    let right = resolve(right);
    let ExprKind::FieldAccess {
        type_id,
        field_id: FieldId(0),
        base,
        ..
    } = &left.kind
    else {
        return None;
    };
    let base = resolve(base);
    let ExprKind::Variable { id, .. } = base.kind else {
        return None;
    };
    let ExprKind::Integer(n) = right.kind else {
        return None;
    };
    if [left.span, right.span, base.span]
        .iter()
        .any(|&span| span != expr.span)
    {
        return None;
    }
    let tag = usize::try_from(n).ok()?;
    records.get(type_id.0)?.variants.as_ref()?.get(tag)?;
    Some((id, type_id.0, tag))
}

impl Record {
    pub(in crate::ir::image) fn has_array_payload(&self) -> bool {
        self.variants.is_some()
            && self
                .field_types()
                .any(|ty| matches!(ty, ValueType::Dynamic { .. }))
    }

    // In declaration order the tag and inactive fields come straight from
    // the guarded input. Each active field comes from a separate local.
    pub(in crate::ir::image) fn copy_transfers(
        &self,
        tag: usize,
        fields: &[(usize, bool)],
        layout: &Layout,
    ) -> Result<Vec<bool>, &'static str> {
        let name = self
            .variants
            .as_ref()
            .and_then(|names| names.get(tag))
            .ok_or("unknown enum copy tag")?;
        if fields.len() != self.fields.len() {
            return Err("incomplete enum copy");
        }
        let mut transfers = Vec::new();
        for (i, &(index, direct)) in fields.iter().enumerate() {
            let active = self.payload_variant(i) == Some(name);
            if index != i || direct == active {
                return Err("wrong field in enum copy");
            }
            if layout.managed_fields.binary_search(&i).is_ok() {
                transfers.push(active);
            }
        }
        Ok(transfers)
    }

    pub(super) fn check_variants(
        &self,
        references: &generics::References,
    ) -> Result<(), &'static str> {
        let Some(names) = &self.variants else {
            if self.fields.iter().any(|f| f.name.starts_with('$')) {
                return Err("enum field in product");
            }
            return Ok(());
        };
        if names.is_empty()
            || !self
                .fields
                .first()
                .is_some_and(|f| f.name == "$tag" && f.ty == Scalar::I64.into())
        {
            return Err("missing enum variants or tag");
        }
        if self.is_function_value() {
            check_candidate_count(names.len())?;
            if self.fields[0].span != self.span || names.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err("invalid function value tag or candidate order");
            }
            // The frontend enumerates targets by name. Capture numbers
            // restart at zero for each closure, even across modules.
            let mut field = 1;
            for name in names {
                validate_name(name)?;
                if !closure_name(name) {
                    if name == "main" || (name.contains('$') && !references.contains(name)) {
                        return Err("invalid function value candidate");
                    }
                    continue;
                }
                let first = field;
                while self.payload_variant(field) == Some(name) {
                    let f = &self.fields[field];
                    if !matches!(f.ty, ValueType::Scalar(_))
                        || f.span.is_empty()
                        || f.name != format!("${}$$capture_{}", name, field - first)
                        || (field > first && !self.fields[field - 1].span.precedes(&f.span))
                    {
                        return Err("invalid closure capture field");
                    }
                    field += 1;
                }
            }
            if field != self.fields.len() {
                return Err("capture field outside its closure");
            }
            return Ok(());
        }
        let mut order = HashMap::new();
        for (tag, name) in names.iter().enumerate() {
            validate_name(name)?;
            if name.contains('$') || order.insert(name.as_str(), tag).is_some() {
                return Err("invalid or duplicate variant");
            }
        }
        let mut last = 0;
        for f in &self.fields[1..] {
            let (owner, name) = f
                .name
                .strip_prefix('$')
                .and_then(|n| n.split_once('$'))
                .ok_or("invalid payload field")?;
            let tag = *order.get(owner).ok_or("unknown variant")?;
            if tag < last || name.is_empty() || name.contains('$') {
                return Err("invalid payload declaration order or name");
            }
            last = tag;
        }
        Ok(())
    }

    pub(in crate::ir::image) fn check_fields(
        &self,
        base: bool,
        inputs: &[Input],
        copies_arrays: bool,
        capture: Option<(&[Record], usize, usize, &SourceRange)>,
    ) -> Result<Fact, &'static str> {
        if self.is_tuple() && (base || inputs.iter().enumerate().any(|(i, field)| field.id != i)) {
            return Err("tuple fields must be initialized in order");
        }
        let mut seen = HashSet::new();
        // A copy inherits omitted fields. A fresh value evaluates explicit
        // fields first, then the remaining defaults in declaration order.
        let mut last_default = None;
        for input in inputs {
            self.field(input.id)?;
            if input.default {
                if base
                    || self.fields[input.id].default.is_none()
                    || last_default.is_some_and(|last| last >= input.id)
                {
                    return Err("invalid field default order or base");
                }
                last_default = Some(input.id);
            } else if last_default.is_some() {
                return Err("explicit field after default");
            }
            if !seen.insert(input.id) {
                return Err("duplicate field initializer");
            }
        }
        if !base && seen.len() != self.fields.len() {
            return Err("incomplete record");
        }
        let generated = !base
            && !inputs.is_empty()
            && inputs
                .iter()
                .enumerate()
                .all(|(i, x)| x.id == i && x.generated && !x.default);
        let zero_fill = generated
            && inputs
                .iter()
                .all(|x| matches!(x.fact, Fact::Literal(0) | Fact::EmptyArray | Fact::Fill));
        // Only a verified attempt return can generate an active field.
        // In particular Ok(0) looks just like an inactive, zero-filled Result.
        if generated && let Some((records, record, stop, site)) = capture {
            if record == stop && !zero_fill {
                return captured_stop(inputs, site);
            }
            if attempt::result(records, record, stop) {
                return captured_result(inputs);
            }
        }
        let Some(names) = &self.variants else {
            if zero_fill {
                return Ok(Fact::Fill);
            }
            // Deep copies rebuild every field in declaration order. Ownership
            // verification separately requires a transfer for each managed input.
            if copies_arrays
                && generated
                && inputs
                    .iter()
                    .enumerate()
                    .all(|(i, x)| match self.fields[i].ty {
                        ValueType::Dynamic { .. } => x.fact == Fact::CopiedArray,
                        _ => x.fact != Fact::Fill,
                    })
            {
                return Ok(Fact::Unknown);
            }
            if inputs.iter().any(|i| i.generated || i.fact == Fact::Fill) {
                return Err("unexpected generated product field");
            }
            return Ok(Fact::Unknown);
        };
        let Some((
            Input {
                id: 0,
                generated: true,
                default: false,
                fact: Fact::Literal(tag),
            },
            fields,
        )) = inputs.split_first()
        else {
            return Err("expected an enum tag with a known integer value");
        };
        if base {
            return Err("enum with base copy");
        }
        let variant = names.get(*tag).ok_or("unknown enum tag")?;
        let prefix = format!("${variant}$");
        let mut last_inactive = 0;
        for input in fields {
            if self.fields[input.id].name.starts_with(&prefix) {
                if zero_fill {
                    return Ok(Fact::Fill);
                }
                if input.generated || input.fact == Fact::Fill || last_inactive != 0 {
                    return Err("invalid active enum field");
                }
            } else {
                if !input.generated
                    || !matches!(input.fact, Fact::Literal(0) | Fact::EmptyArray | Fact::Fill)
                    || input.id <= last_inactive
                {
                    return Err("invalid inactive enum field");
                }
                last_inactive = input.id;
            }
        }
        Ok(Fact::zero(zero_fill))
    }
}
