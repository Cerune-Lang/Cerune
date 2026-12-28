//! Read the expected fragments from declarations, never from saved output.
//! Both readers check all arms, including ones the example never selects.
use super::*;
use StatementKind as S;

pub(in crate::ir::image) enum Part {
    IfTag(usize),
    Text(String),
    Field(usize, ValueType),
    EndArm,
    Newline,
    Return,
}

impl Record {
    pub(in crate::ir::image) fn display_parts(&self, nested: bool) -> Vec<Part> {
        let mut parts = Vec::new();
        if let Some(variants) = &self.variants {
            for (tag, name) in variants.iter().enumerate() {
                parts.push(Part::IfTag(tag));
                parts.push(Part::Text(name.clone()));
                self.write_fields(&mut parts, &format!("${name}$"));
                parts.push(Part::EndArm);
            }
        } else if self.is_tuple() {
            parts.push(Part::Text("(".into()));
            for (i, field) in self.fields.iter().enumerate() {
                if i != 0 {
                    parts.push(Part::Text(", ".into()));
                }
                parts.push(Part::Field(i, field.ty));
            }
            if self.fields.len() == 1 {
                parts.push(Part::Text(",".into()));
            }
            parts.push(Part::Text(")".into()));
        } else {
            self.write_fields(&mut parts, "");
        }
        if !nested {
            parts.push(Part::Newline);
        }
        parts.push(Part::Return);
        parts
    }

    fn write_fields(&self, parts: &mut Vec<Part>, prefix: &str) {
        parts.push(Part::Text("{".into()));
        let mut comma = false;
        for (index, f) in self.fields.iter().enumerate() {
            let Some(name) = f.name.strip_prefix(prefix) else {
                continue;
            };
            if comma {
                parts.push(Part::Text(", ".into()));
            }
            parts.push(Part::Text(format!("{name}: ")));
            parts.push(Part::Field(index, f.ty));
            comma = true;
        }
        parts.push(Part::Text("}".into()));
    }
}

// Ownership lowering can introduce a read immediately before a fragment.
// Only follow immutable bindings whose values are part of that fragment.
fn input<'a>(value: &'a Expr, temps: &mut Vec<(BindingId, &'a Expr)>) -> &'a Expr {
    if let ExprKind::Variable { id, .. } = value.kind
        && let Some((slot, source)) = temps.last().copied()
        && slot == id
    {
        temps.pop();
        return source;
    }
    value
}

fn condition_tag(
    program: &Program,
    records: &[Record],
    expr: &Expr,
) -> Option<(BindingId, usize, usize)> {
    let ExprKind::Call {
        function_id,
        arguments,
        ..
    } = &expr.kind
    else {
        return tag_test(expr, records);
    };
    let [arg] = arguments.as_slice() else {
        return None;
    };
    let ExprKind::Variable { id, .. } = arg.kind else {
        return None;
    };
    let f = &program.function_definitions[function_id.0];
    if f.lowering != Some(crate::ir::LoweringKind::OwnershipExpression) {
        return None;
    }
    let [param] = f.parameters.as_slice() else {
        return None;
    };
    let (ret, assignments) = f.body.split_last()?;
    let S::Return {
        value: Some(result),
    } = &ret.kind
    else {
        return None;
    };
    // Account for each binding so unused work cannot hide in the comparison.
    let mut values = HashMap::new();
    for s in assignments {
        let S::Binding {
            id,
            mutable: false,
            value,
            ..
        } = &s.kind
        else {
            return None;
        };
        values.insert(*id, value);
    }
    let (binding, record, tag) = super::variants::resolve_tag(result, records, |v| match v.kind {
        ExprKind::Variable { id, .. } => values.remove(&id).unwrap_or(v),
        _ => v,
    })?;
    (binding == param.id && values.is_empty()).then_some((id, record, tag))
}

pub(in crate::ir::image) fn check_display(
    program: &Program,
    records: &[Record],
    record: usize,
    parameter: BindingId,
    body: &[Statement],
    nested: bool,
) -> Result<(), &'static str> {
    let mut outer = body.iter();
    let mut arm: Option<std::slice::Iter<Statement>> = None;
    for part in get(records, record)?.display_parts(nested) {
        if matches!(part, Part::EndArm) {
            if !matches!(arm.take(), Some(it) if it.len() == 0) {
                return Err("unexpected enum display fragment");
            }
            continue;
        }
        let iter = arm.as_mut().unwrap_or(&mut outer);
        let mut temps = Vec::new();
        let s = loop {
            let stmt = iter.next().ok_or("incomplete record display")?;
            match &stmt.kind {
                S::Binding {
                    id,
                    mutable: false,
                    borrowed: true,
                    value,
                    ..
                } => temps.push((*id, value)),
                kind => break kind,
            }
        };
        match (part, s) {
            (
                Part::IfTag(tag),
                S::If {
                    condition,
                    then_body,
                    else_body,
                    ..
                },
            ) if else_body.is_empty()
                && condition_tag(program, records, condition) == Some((parameter, record, tag)) =>
            {
                arm = Some(then_body.iter());
            }
            (
                Part::Text(text),
                S::Write {
                    value,
                    quoted: false,
                },
            ) if matches!(&input(value,&mut temps).kind, ExprKind::String(v) if *v == text) => {}
            (Part::Field(index, ty), _) => {
                let value = match (ty, s) {
                    (ValueType::Scalar(t), S::Write { value, quoted })
                        if *quoted == (t == Scalar::String) =>
                    {
                        value
                    }
                    (
                        ValueType::Record { .. } | ValueType::Array(_) | ValueType::Dynamic { .. },
                        S::Call {
                            function_id,
                            arguments,
                            ..
                        },
                    ) if arguments.len() == 1
                        && program.function_definitions[function_id.0].lowering
                            == Some(crate::ir::LoweringKind::AggregateDisplay) =>
                    {
                        &arguments[0]
                    }
                    _ => return Err("wrong record display operation"),
                };
                let ExprKind::FieldAccess {
                    type_id,
                    field_id,
                    base,
                    ..
                } = &input(value, &mut temps).kind
                else {
                    return Err("missing record display field");
                };
                if type_id.0 != record
                    || field_id.0 != index
                    || !matches!(input(base,&mut temps).kind, ExprKind::Variable { id, .. } if id == parameter)
                {
                    return Err("wrong record display field");
                }
            }
            (Part::Newline, S::Print { value }) if matches!(&input(value,&mut temps).kind, ExprKind::String(v) if v.is_empty()) =>
                {}
            (Part::Return, S::Return { value: None }) => {}
            _ => return Err("invalid record display"),
        }
        if !temps.is_empty() {
            return Err("unused record display input");
        }
    }
    if outer.next().is_some() {
        return Err("extra record display statement");
    }
    Ok(())
}
