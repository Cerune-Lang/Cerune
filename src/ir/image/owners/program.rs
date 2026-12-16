//! Walk typed IR directly. The executor never needs bytecode to load an image.
use super::*;
use crate::ir::{
    AssignmentProjection, ExprKind as E, FunctionDefinition, ReturnType, StatementKind as S,
};

type Check<T = ()> = Result<T, &'static str>;

pub(in crate::ir::image) fn verify(program: &Program) -> Check {
    let functions = &program.function_definitions;
    let mut reads = HashMap::new();
    crate::ir::visit_program(
        program,
        &mut |expr| {
            if let Some(id) = variable(expr) {
                *reads.entry(id).or_insert(0usize) += 1;
            }
        },
        &mut |_| {},
    );
    for f in functions {
        let helper = Helper::encode(f.lowering)?;
        let types = f
            .parameters
            .iter()
            .map(|p| ValueType::from_ir(&p.ty))
            .collect::<Check<Vec<_>>>()?;
        let result = match &f.return_type {
            ReturnType::Void => None,
            ReturnType::Value(ty) => Some(ValueType::from_ir(ty)?),
        };
        Helper::check(f.id.0, &f.name, helper, result, &types)?;
        if helper == Some(Helper::Replace) {
            let [release, ret] = f.body.as_slice() else {
                return Err("invalid replacement body");
            };
            if !matches!(&release.kind, S::StringManage { retain: false, value } if variable(value) == Some(f.parameters[0].id.0))
                || !matches!(&ret.kind, S::Return { value: Some(value) } if variable(value) == Some(f.parameters[1].id.0))
            {
                return Err("invalid replacement operands");
            }
        }
        let mut state = Owners::default();
        for p in &f.parameters {
            if p.ty == Type::String {
                state.parameter(p.id.0, helper == Some(Helper::Expression));
            }
        }
        let frame = Frame {
            reads: &reads,
            functions,
            helper: helper.map(|_| f.id.0),
        };
        if frame.block(&mut state, &f.body, None)? {
            state.finish(false)?;
        }
    }
    let mut state = Owners::default();
    Frame {
        reads: &reads,
        functions,
        helper: None,
    }
    .block(&mut state, &program.statements, None)?;
    state.finish(false)
}

fn variable(e: &Expr) -> Option<usize> {
    match e.kind {
        E::Variable { id, .. } => Some(id.0),
        _ => None,
    }
}

struct Frame<'a> {
    reads: &'a HashMap<usize, usize>,
    functions: &'a [FunctionDefinition],
    helper: Option<usize>,
}

impl Frame<'_> {
    fn call(&self, state: &mut Owners, id: usize, args: &[Expr]) -> Check {
        let f = &self.functions[id]; // The decoder already checked arity and types.
        for arg in args {
            self.expr(state, arg)?;
        }
        state.call(
            self.helper,
            id,
            Helper::encode(f.lowering)?,
            args.iter().filter(|a| a.ty == Type::String).count(),
            f.return_type == ReturnType::Value(Type::String),
        )
    }

    fn expr(&self, state: &mut Owners, e: &Expr) -> Check {
        if matches!(&e.ty, Type::Array { element, .. } if **element == Type::String) {
            return Err("string arrays require element ownership checks");
        }
        match &e.kind {
            E::String(_) => state.literal(),
            E::Variable { id, .. } if e.ty == Type::String => state.read(id.0)?,
            E::Variable { .. } | E::Boolean(_) | E::Integer(_) | E::Float { .. } => {}
            E::Call {
                function_id,
                arguments,
                ..
            } => self.call(state, function_id.0, arguments)?,
            E::StringConcat { left, right } => {
                self.expr(state, left)?;
                self.expr(state, right)?;
                state.concat()?;
            }
            E::StringByteLength { value } => {
                self.expr(state, value)?;
                state.inspect()?;
            }
            E::ConvertInteger { value, .. } if matches!(value.kind, E::StringByteAt { .. }) => {
                self.lookup(state, value)?
            }
            E::Array(items) => {
                for item in items {
                    self.expr(state, item)?;
                }
            }
            E::Unary { value, .. } | E::ArrayLength { value } => self.expr(state, value)?,
            E::Index { base, index } => {
                self.expr(state, base)?;
                self.expr(state, index)?;
            }
            E::Binary { left, right, .. } => {
                self.expr(state, left)?;
                self.expr(state, right)?;
                if left.ty == Type::String {
                    state.inspect()?;
                    state.inspect()?;
                }
            }
            E::Logical { left, right, .. } => {
                self.expr(state, left)?;
                let mut branch = state.clone();
                self.expr(&mut branch, right)?;
                state.merge(&branch)?;
            }
            _ => return Err("unsupported expression in string ownership check"),
        }
        Ok(())
    }

    fn lookup(&self, state: &mut Owners, expr: &Expr) -> Check {
        let E::StringByteAt { value, index } = &expr.kind else {
            return Err("missing string byte lookup");
        };
        self.expr(state, value)?;
        self.expr(state, index)?;
        state.inspect()
    }

    fn iteration(
        &self,
        state: &mut Owners,
        condition: &Expr,
        body: &[Statement],
        update: Option<&Statement>,
    ) -> Check {
        let header = state.clone();
        self.expr(state, condition)?;
        let mut after = state.clone();
        if self.block(&mut after, body, Some(state))? {
            after.loop_edge(state)?;
        }
        if let Some(update) = update {
            let mut step = state.clone();
            self.block(&mut step, std::slice::from_ref(update), None)?;
            step.loop_edge(&header)?;
        }
        state.loop_edge(&header)
    }

    // False means control left this block via return, break or continue.
    fn block(
        &self,
        state: &mut Owners,
        body: &[Statement],
        loop_state: Option<&Owners>,
    ) -> Check<bool> {
        let mut live = true;
        let mut lookup = None;
        for s in body {
            // A negative lookup is an internal sentinel. Its only consumer is
            // the checked conversion, possibly after releasing the input text.
            if lookup.is_some() && !matches!(s.kind, S::StringManage { retain: false, .. }) {
                let S::Binding {
                    value,
                    mutable: false,
                    borrowed: false,
                    ..
                } = &s.kind
                else {
                    return Err("missing byte check");
                };
                let E::ConvertInteger { value: raw, .. } = &value.kind else {
                    return Err("invalid byte check");
                };
                if lookup.take()
                    != Some((variable(raw).ok_or("expected byte temporary")?, value.span))
                {
                    return Err("mismatched byte check");
                }
                continue;
            }
            // Lowering appends lexical cleanup even after a terminating statement.
            // The bytecode writer omits this unreachable suffix.
            if !live {
                if matches!(&s.kind, S::StringManage { retain: false, value } if variable(value).is_some())
                {
                    continue;
                }
                return Err("unexpected statement after transfer");
            }
            if let Some(slot) = state.pending()
                && !matches!(&s.kind, S::StringManage { retain: true, value } if variable(value) == Some(slot))
            {
                return Err("missing string retain");
            }
            match &s.kind {
                S::Binding {
                    id,
                    borrowed,
                    mutable,
                    value,
                    ..
                } => {
                    if *borrowed && *mutable {
                        return Err("mutable read binding");
                    }
                    if matches!(value.kind, E::StringByteAt { .. }) {
                        if *borrowed || *mutable || self.reads.get(&id.0) != Some(&1) {
                            return Err("invalid byte temporary");
                        }
                        self.lookup(state, value)?;
                        lookup = Some((id.0, value.span));
                        continue;
                    }
                    self.expr(state, value)?;
                    if value.ty == Type::String {
                        state.bind(id.0, *borrowed)?;
                    }
                }
                S::Assignment { target, value } => {
                    for part in &target.projections {
                        let AssignmentProjection::Index { index, .. } = part else {
                            return Err("unsupported projection");
                        };
                        self.expr(state, index)?;
                    }
                    self.expr(state, value)?;
                    if value.ty == Type::String {
                        if !target.projections.is_empty() {
                            return Err("unsupported string element assignment");
                        }
                        state.bind(target.id.0, false)?;
                    }
                }
                S::StringManage { retain, value } => {
                    state.read(variable(value).ok_or("expected a string variable")?)?;
                    state.manage(*retain)?;
                }
                S::Print { value } => {
                    self.expr(state, value)?;
                    if value.ty == Type::String {
                        state.inspect()?;
                    }
                }
                S::Call {
                    function_id,
                    arguments,
                    ..
                } => self.call(state, function_id.0, arguments)?,
                S::Return { value } => {
                    if let Some(e) = value {
                        self.expr(state, e)?;
                    }
                    state.finish(value.as_ref().is_some_and(|v| v.ty == Type::String))?;
                    live = false;
                }
                S::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    self.expr(state, condition)?;
                    let mut other = state.clone();
                    let yes = self.block(state, then_body, loop_state)?;
                    let no = self.block(&mut other, else_body, loop_state)?;
                    if !yes {
                        *state = other;
                    } else if no {
                        state.merge(&other)?;
                    }
                    live = yes || no;
                }
                S::While { condition, body } => self.iteration(state, condition, body, None)?,
                S::For {
                    initializer,
                    condition,
                    body,
                    update,
                } => {
                    self.block(state, std::slice::from_ref(initializer.as_ref()), None)?;
                    self.iteration(state, condition, body, Some(update))?;
                }
                S::Break | S::Continue => {
                    state.loop_edge(loop_state.ok_or("missing string loop state")?)?;
                    live = false;
                }
                _ => return Err("unsupported statement in string ownership check"),
            }
        }
        if lookup.is_some() {
            return Err("unchecked byte temporary");
        }
        if state.pending().is_some() {
            return Err("missing string retain");
        }
        Ok(live)
    }
}

impl Owners {
    fn loop_edge(&self, header: &Self) -> Check {
        if header.clone().merge(self)? {
            return Err("borrowed string expired in loop");
        }
        Ok(())
    }
}
