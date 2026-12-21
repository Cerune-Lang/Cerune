//! A generated deep copy starts with a placeholder, then assigns it once
//! for each possible tag. A reader can use the result only after all tests.
use super::*;

#[derive(Default)]
pub(super) struct Copies {
    pub seeds: HashSet<NodeId>,
    pub writes: HashMap<NodeId, Vec<bool>>,
}

impl Copies {
    pub fn inspect(
        program: &Program,
        records: &[records::Record],
        layouts: &[records::Layout],
        mut pending: HashSet<NodeId>,
    ) -> Check<Self> {
        let mut plan = Self::default();
        if !pending.is_empty() {
            for f in &program.function_definitions {
                plan.block(&f.body, records, layouts, &mut pending)?;
            }
            plan.block(&program.statements, records, layouts, &mut pending)?;
            if !pending.is_empty() {
                return Err("enum copy outside an exhaustive tag dispatch");
            }
        }
        Ok(plan)
    }

    fn block(
        &mut self,
        body: &[Statement],
        records: &[records::Record],
        layouts: &[records::Layout],
        pending: &mut HashSet<NodeId>,
    ) -> Check {
        for (i, s) in body.iter().enumerate() {
            match &s.kind {
                S::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    self.block(then_body, records, layouts, pending)?;
                    self.block(else_body, records, layouts, pending)?;
                }
                S::For { body, .. } | S::While { body, .. } => {
                    self.block(body, records, layouts, pending)?
                }
                S::Binding {
                    id: dst,
                    borrowed: false,
                    mutable: true,
                    ty: Type::Named(id),
                    value,
                    ..
                } if records[id.0].variants.is_some()
                    && layouts[id.0].contains_dynamic
                    && variable(value).is_some() =>
                {
                    let Some(S::Binding {
                        id: src,
                        borrowed: true,
                        mutable: false,
                        ..
                    }) = i.checked_sub(1).map(|at| &body[at].kind)
                    else {
                        return Err("missing enum copy source");
                    };
                    let def = &records[id.0];
                    let variants = def.variants.as_ref().ok_or("expected enum variants")?;
                    let arms = body[i + 1..]
                        .get(..variants.len())
                        .ok_or("incomplete enum copy")?;
                    if variable(value) != Some(src.0) {
                        return Err("wrong enum copy source");
                    }
                    self.seeds.insert(s.id);
                    for (tag, arm) in arms.iter().enumerate() {
                        let S::If {
                            condition,
                            then_body,
                            else_body,
                        } = &arm.kind
                        else {
                            return Err("missing enum copy branch");
                        };
                        if !else_body.is_empty()
                            || records::tag_test(condition, records) != Some((*src, id.0, tag))
                        {
                            return Err("invalid enum copy tag");
                        }
                        let Some((last, prefix)) = then_body.split_last() else {
                            return Err("empty enum copy branch");
                        };
                        // Neither a partial copy nor the original alias may escape.
                        let mut read = false;
                        let mut escape = false;
                        crate::ir::visit_body(
                            prefix,
                            &mut |e| read |= variable(e) == Some(dst.0),
                            &mut |s| {
                                escape |= match &s.kind {
                                    S::Assignment { target, .. } => target.id == *dst,
                                    S::Return { .. } | S::Break | S::Continue => true,
                                    _ => false,
                                }
                            },
                        );
                        let S::Assignment { target, value } = &last.kind else {
                            return Err("missing enum copy write");
                        };
                        if read
                            || escape
                            || target.id != *dst
                            || !target.projections.is_empty()
                            || !pending.remove(&value.id)
                        {
                            return Err("invalid enum copy destination");
                        }
                        let E::Construct {
                            fields,
                            base: None,
                            type_id,
                            ..
                        } = &value.kind
                        else {
                            return Err("expected enum copy");
                        };
                        let mut source_fields = Vec::new();
                        for f in fields {
                            if !matches!(f.origin, crate::ir::FieldValueOrigin::Generated { .. }) {
                                return Err("expected generated enum copy");
                            }
                            let direct = match &f.value.kind {
                                E::FieldAccess {
                                    base,
                                    type_id: record,
                                    field_id,
                                    ..
                                } if variable(base) == Some(src.0)
                                    && record == id
                                    && *field_id == f.id =>
                                {
                                    true
                                }
                                E::Variable { id, .. } if id != dst => false,
                                _ => return Err("invalid enum copy operand"),
                            };
                            source_fields.push((f.id.0, direct));
                        }
                        if type_id != id {
                            return Err("wrong enum copy type");
                        }
                        self.writes.insert(
                            value.id,
                            def.copy_transfers(tag, &source_fields, &layouts[id.0])?,
                        );
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
