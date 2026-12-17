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
        let s = &arm
            .as_mut()
            .unwrap_or(&mut outer)
            .next()
            .ok_or("incomplete record display")?
            .kind;
        match (part, s) {
            (
                Part::IfTag(tag),
                S::If {
                    condition,
                    then_body,
                    else_body,
                },
            ) if else_body.is_empty()
                && tag_test(condition, records) == Some((parameter, record, tag)) =>
            {
                arm = Some(then_body.iter());
            }
            (
                Part::Text(text),
                S::Write {
                    value,
                    quoted: false,
                },
            ) if matches!(&value.kind, ExprKind::String(v) if *v == text) => {}
            (Part::Field(index, ty), _) => {
                let value = match (ty, s) {
                    (ValueType::Scalar(t), S::Write { value, quoted })
                        if *quoted == (t == Scalar::String) =>
                    {
                        value
                    }
                    (
                        ValueType::Record { .. } | ValueType::Array(_),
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
                } = &value.kind
                else {
                    return Err("missing record display field");
                };
                if type_id.0 != record
                    || field_id.0 != index
                    || !matches!(base.kind, ExprKind::Variable { id, .. } if id == parameter)
                {
                    return Err("wrong record display field");
                }
            }
            (Part::Newline, S::Print { value }) if matches!(&value.kind, ExprKind::String(v) if v.is_empty()) =>
                {}
            (Part::Return, S::Return { value: None }) => {}
            _ => return Err("invalid record display"),
        }
    }
    if outer.next().is_some() {
        return Err("extra record display statement");
    }
    Ok(())
}
