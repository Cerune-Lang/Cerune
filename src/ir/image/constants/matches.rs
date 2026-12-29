//! Only literal enum constructors, tag tests, payload comparisons and
//! integer results can contribute to a saved constant match. Read the
//! verified helpers as data, including the arms the constructor skips.
use super::*;
use crate::ir::{FunctionDefinition, LoweringKind::*};
use crate::runtime::{numeric::Number, value as runtime};

type Link = (usize, SourceRange);
// A guarded arm binds the same field twice, once for each helper.
type Payload = (usize, SourceRange);

pub(in crate::ir::image) enum Arm {
    Number(i64),
    Call(Link),
}

pub(in crate::ir::image) enum Part {
    Input {
        record: usize,
        fields: HashMap<usize, i64>,
        first: Arm,
    },
    Choice {
        tag: usize,
        guard: Option<Link>,
        yes: Arm,
        no: Arm,
    },
    Bound(Payload, Option<i64>),
    Guard(Payload, BinaryOp, i64),
}

pub(super) fn selected(
    id: usize,
    span: Span,
    records: &[records::Record],
    seen: &mut HashSet<usize>,
    mut read: impl FnMut(usize, &SourceRange, &SourceRange) -> Option<Part>,
) -> Result<i64, &'static str> {
    let range = SourceRange::encode(span)?;
    let mut part = |(id, site): Link| {
        if !seen.insert(id) || site.is_empty() || !range.contains(&site) {
            return Err("invalid constant match reference");
        }
        read(id, &site, &range).ok_or("invalid constant match helper")
    };
    let Part::Input {
        record,
        fields: values,
        first,
    } = part((id, range.clone()))?
    else {
        return Err("expected an enum constructor in a constant match");
    };
    let def = records::get(records, record)?;
    let variants = def
        .variants
        .as_ref()
        .ok_or("expected an enum in a constant match")?;
    let active = values
        .get(&0)
        .and_then(|&v| usize::try_from(v).ok())
        .filter(|&tag| tag < variants.len())
        .ok_or("invalid constant match tag")?;
    let payload = |field, tag: usize| {
        let variant = variants.get(tag).ok_or("invalid constant match tag")?;
        values
            .get(&field)
            .copied()
            .filter(|_| def.payload_variant(field) == Some(variant.as_str()))
            .ok_or("invalid constant match field")
    };
    let number = |n: i64| runtime::Value::Number(Number::Integer(n.into(), IntegerType::I64));
    let mut remaining = (0..variants.len()).collect::<HashSet<_>>();
    let mut result = None;
    let mut next = first;
    // Each arm consumes a distinct helper. Even a malformed chain cannot
    // recurse or expand a shared expression repeatedly.
    loop {
        let choice = match next {
            // The final unguarded arm has no tag test. It must cover
            // exactly one remaining variant.
            Arm::Number(n) if remaining.len() == 1 => return Ok(result.unwrap_or(n)),
            Arm::Number(_) => return Err("invalid final constant match arm"),
            Arm::Call(link) => part(link)?,
        };
        if let Part::Bound((field, _), value) = choice
            && remaining.len() == 1
        {
            let tag = *remaining.iter().next().ok_or("missing final match tag")?;
            return Ok(result.or(value).unwrap_or(payload(field, tag)?));
        }
        let Part::Choice {
            tag,
            guard,
            yes,
            no,
        } = choice
        else {
            return Err("invalid constant match arm");
        };
        if !remaining.contains(&tag) {
            return Err("duplicate constant match arm");
        }
        let mut take = tag == active && result.is_none();
        let guarded = if let Some(link) = guard {
            let Part::Guard(field, op, rhs) = part(link)? else {
                return Err("invalid constant match guard");
            };
            let lhs = payload(field.0, tag)?;
            if take {
                take = runtime::binary(op, number(lhs), number(rhs))
                    .and_then(runtime::Value::boolean)
                    .map_err(|_| "invalid constant comparison")?;
            }
            Some(field)
        } else {
            remaining.remove(&tag);
            None
        };
        let n = match yes {
            Arm::Number(n) if guarded.is_none() => n,
            Arm::Number(_) => return Err("missing guard binding"),
            Arm::Call(link) => {
                let Part::Bound(field, value) = part(link)? else {
                    return Err("invalid constant match result");
                };
                if guarded.is_some_and(|g| g != field) {
                    return Err("constant match guard and result bind different fields");
                }
                value.unwrap_or(payload(field.0, tag)?)
            }
        };
        if take {
            result = Some(n);
        }
        next = no;
    }
}

pub(in crate::ir::image) fn guard_range(
    site: &SourceRange,
    left: &SourceRange,
    right: &SourceRange,
) -> bool {
    site.contains(left) && left.precedes(right) && site.contains(right)
}

fn literal(expr: &Expr) -> Option<i64> {
    match expr.kind {
        ExprKind::Integer(n) if expr.ty == I64 && expr.span.start() < expr.span.end() => {
            i64::try_from(n).ok()
        }
        _ => None,
    }
}

fn returned(s: &Statement) -> Option<&Expr> {
    let StatementKind::Return { value } = &s.kind else {
        return None;
    };
    value.as_ref()
}

fn reads(expr: &Expr, binding: BindingId) -> bool {
    matches!(expr.kind, ExprKind::Variable {id, ..} if id == binding)
}

fn link(expr: &Expr, binding: BindingId) -> Option<Link> {
    let ExprKind::Call {
        function_id,
        arguments,
        ..
    } = &expr.kind
    else {
        return None;
    };
    let [arg] = arguments.as_slice() else {
        return None;
    };
    reads(arg, binding).then_some((function_id.0, SourceRange::encode(expr.span).ok()?))
}

fn arm(expr: &Expr, binding: BindingId) -> Option<Arm> {
    literal(expr)
        .map(Arm::Number)
        .or_else(|| link(expr, binding).map(Arm::Call))
}

pub(in crate::ir::image) fn ir(
    f: &FunctionDefinition,
    records: &[records::Record],
    site: &SourceRange,
    root: &SourceRange,
) -> Option<Part> {
    if SourceRange::encode(f.span).ok()? != *site {
        return None;
    }
    // Field bindings and guard parameters may originate before the
    // guard's own span. All belong to the enclosing initializer.
    let inside = |s| SourceRange::encode(s).is_ok_and(|r| !r.is_empty() && root.contains(&r));
    let mut expressions = f.parameters.iter().all(|p| inside(p.span));
    let mut statements = true;
    crate::ir::visit_body(&f.body, &mut |e| expressions &= inside(e.span), &mut |s| {
        statements &= s.span == f.span
    });
    if !expressions || !statements {
        return None;
    }
    match (f.lowering?, f.parameters.as_slice(), f.body.as_slice()) {
        (MatchBinding, [], [bind, ret]) => {
            let StatementKind::Binding { id, value, .. } = &bind.kind else {
                return None;
            };
            let ExprKind::Construct {
                type_id,
                fields,
                base: None,
                ..
            } = &value.kind
            else {
                return None;
            };
            let constructor = SourceRange::encode(value.span).ok()?;
            if !fields.iter().all(|field| {
                SourceRange::encode(field.value.span)
                    .is_ok_and(|location| constructor.contains(&location))
            }) {
                return None;
            }
            Some(Part::Input {
                record: type_id.0,
                fields: fields
                    .iter()
                    .map(|f| Some((f.id.0, literal(&f.value)?)))
                    .collect::<Option<_>>()?,
                first: arm(returned(ret)?, *id)?,
            })
        }
        (MatchBinding, [capture], [bind, ret]) => {
            let StatementKind::Binding { id, value, .. } = &bind.kind else {
                return None;
            };
            let ExprKind::FieldAccess { field_id, base, .. } = &value.kind else {
                return None;
            };
            if !reads(base, capture.id) || base.span != value.span || capture.span != value.span {
                return None;
            }
            let body = returned(ret)?;
            if body.span != f.span {
                return None;
            }
            let field = (field_id.0, SourceRange::encode(value.span).ok()?);
            if reads(body, *id) {
                Some(Part::Bound(field, None))
            } else if let Some(n) = literal(body) {
                Some(Part::Bound(field, Some(n)))
            } else if let ExprKind::Binary { op, left, right } = &body.kind
                && reads(left, *id)
                && guard_range(
                    site,
                    &SourceRange::encode(left.span).ok()?,
                    &SourceRange::encode(right.span).ok()?,
                )
            {
                Some(Part::Guard(field, *op, literal(right)?))
            } else {
                None
            }
        }
        (MatchSelect, [capture], [branch]) => {
            let StatementKind::If {
                condition,
                then_body,
                else_body,
                ..
            } = &branch.kind
            else {
                return None;
            };
            let ([yes], [no]) = (then_body.as_slice(), else_body.as_slice()) else {
                return None;
            };
            let (test, guard) = match &condition.kind {
                ExprKind::Logical {
                    op: LogicalOp::And,
                    left,
                    right,
                } => (left.as_ref(), Some(link(right, capture.id)?)),
                _ => (condition, None),
            };
            let (binding, _, tag) = records::tag_test(test, records)?;
            if binding != capture.id || test.span != f.span || condition.span != f.span {
                return None;
            }
            Some(Part::Choice {
                tag,
                guard,
                yes: arm(returned(yes)?, binding)?,
                no: arm(returned(no)?, binding)?,
            })
        }
        _ => None,
    }
}
