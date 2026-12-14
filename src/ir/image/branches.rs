use super::*;

impl Decoder<'_> {
    pub(super) fn branch(
        &mut self,
        body: Vec<Node<Operation>>,
        result: Option<Scalar>,
    ) -> Result<Vec<Statement>, &'static str> {
        let statements = body
            .into_iter()
            .map(|s| self.statement(s, result))
            .collect::<Result<Vec<_>, _>>()?;
        for s in &statements {
            if let StatementKind::Binding { id, .. } = &s.kind {
                self.bindings.remove(id);
            }
        }
        Ok(statements)
    }
}

pub(super) fn returns(body: &[Statement]) -> bool {
    body.iter().any(|s| match &s.kind {
        StatementKind::Return { .. } => true,
        StatementKind::If {
            then_body,
            else_body,
            ..
        } => returns(then_body) && returns(else_body),
        _ => false,
    })
}
