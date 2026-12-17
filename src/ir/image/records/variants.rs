//! Every enum constructor writes the tag, explicit payload in source order,
//! then zeros for the other variants. Check the same facts at an IR constructor
//! and on the VM operand stack. No user function can supply an inactive value.
use super::*;
const MAX_VARIANTS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ir::image) enum Fact {
    Unknown,
    // Only a literal i64 can be a tag. For other types zero denotes a
    // literal false, empty string, positive zero or all-zero fixed array.
    Literal(u8),
    // An all-generated product used only to fill an inactive payload.
    Fill,
}

impl Fact {
    pub(in crate::ir::image) fn integer(n: i128) -> Self {
        u8::try_from(n).map_or(Self::Unknown, Self::Literal)
    }

    pub(in crate::ir::image) fn zero(yes: bool) -> Self {
        if yes { Self::Literal(0) } else { Self::Unknown }
    }

    pub(super) fn of(e: &Expr) -> Self {
        match &e.kind {
            ExprKind::Integer(n) => Self::integer(*n),
            ExprKind::Float { text } => Self::zero(text.parse::<f64>() == Ok(0.0)),
            ExprKind::Boolean(b) => Self::zero(!b),
            ExprKind::String(s) => Self::zero(s.is_empty()),
            ExprKind::Array(items) => {
                Self::zero(items.iter().all(|item| Self::of(item) == Self::Literal(0)))
            }
            ExprKind::Construct {
                base: None, fields, ..
            } => Self::zero(fields.iter().all(|f| {
                matches!(f.origin, FieldValueOrigin::Generated { .. })
                    && Self::of(&f.value) == Self::Literal(0)
            })),
            _ => Self::Unknown,
        }
    }
}

pub(in crate::ir::image) struct Input {
    pub id: usize,
    pub generated: bool,
    pub fact: Fact,
}

// Generated for both a guarded match and a display branch.
pub(in crate::ir::image) fn tag_test(
    expr: &Expr,
    records: &[Record],
) -> Option<(BindingId, usize, usize)> {
    let ExprKind::Binary {
        op: BinaryOp::Equal,
        left,
        right,
    } = &expr.kind
    else {
        return None;
    };
    let ExprKind::FieldAccess {
        type_id,
        field_id: FieldId(0),
        base,
        ..
    } = &left.kind
    else {
        return None;
    };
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
    pub(super) fn check_variants(&self) -> Result<(), &'static str> {
        let Some(names) = &self.variants else {
            if self.fields.iter().any(|f| f.name.starts_with('$')) {
                return Err("enum field in product");
            }
            return Ok(());
        };
        if names.len() > MAX_VARIANTS {
            return Err("images support at most 64 variants per enum");
        }
        if names.is_empty()
            || !self
                .fields
                .first()
                .is_some_and(|f| f.name == "$tag" && f.ty == Scalar::I64.into())
        {
            return Err("missing enum variants or tag");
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
    ) -> Result<Fact, &'static str> {
        let mut seen = HashSet::new();
        for input in inputs {
            self.field(input.id)?;
            if !seen.insert(input.id) {
                return Err("duplicate field initializer");
            }
        }
        if !base && seen.len() != self.fields.len() {
            return Err("incomplete record");
        }
        let zero_fill = !base
            && !inputs.is_empty()
            && inputs.iter().enumerate().all(|(i, x)| {
                x.id == i && x.generated && matches!(x.fact, Fact::Literal(0) | Fact::Fill)
            });
        let Some(names) = &self.variants else {
            if zero_fill {
                return Ok(Fact::Fill);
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
                fact: Fact::Literal(tag),
            },
            fields,
        )) = inputs.split_first()
        else {
            // Ownership lowering can store even an integer tag in a temporary.
            // The readers can currently verify only the literal itself.
            return Err(
                "enum images require a literal tag and cannot yet use ownership temporaries",
            );
        };
        if base {
            return Err("enum with base copy");
        }
        let variant = names.get(*tag as usize).ok_or("unknown enum tag")?;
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
                    || !matches!(input.fact, Fact::Literal(0) | Fact::Fill)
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
