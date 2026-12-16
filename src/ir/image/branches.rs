use super::*;

impl Decoder<'_> {
    pub(super) fn loop_body(
        &mut self,
        body: Vec<Node<Operation>>,
        result: Option<ValueType>,
    ) -> Result<Vec<Statement>, &'static str> {
        let outer = std::mem::replace(&mut self.in_loop, true);
        let statements = self.branch(body, result);
        self.in_loop = outer;
        statements
    }

    pub(super) fn for_loop(
        &mut self,
        initializer: Node<Operation>,
        condition: Node<Value>,
        update: Node<Operation>,
        body: Vec<Node<Operation>>,
        result: Option<ValueType>,
    ) -> Result<StatementKind, &'static str> {
        if !matches!(
            initializer.op,
            Operation::Bind { .. } | Operation::Assign { .. }
        ) || !matches!(update.op, Operation::Assign { .. })
        {
            return Err("invalid for clause");
        }
        let initializer = Box::new(self.statement(initializer, result)?);
        let condition = self.typed_value(condition, Scalar::Bool)?;
        // The update can read the initializer but never a binding in the body.
        let update = Box::new(self.statement(update, result)?);
        let body = self.loop_body(body, result)?;
        if let StatementKind::Binding { id, .. } = &initializer.kind {
            self.bindings.remove(id);
        }
        Ok(StatementKind::For {
            initializer,
            condition,
            update,
            body,
        })
    }

    pub(super) fn branch(
        &mut self,
        body: Vec<Node<Operation>>,
        result: Option<ValueType>,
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
