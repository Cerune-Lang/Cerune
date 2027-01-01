//! 所有の処理を通常の束縛・関数・分岐に展開し、生成先ごとの差を防ぎます。
use super::aggregates::{bind_borrowed_length, visit_expr, visit_program};
use super::*;
use std::collections::HashSet;
mod arrays;

// A module such as std:env can allocate even when the user only calls arg_count.
// These expressions can introduce owners even in a program without arrays.
fn creates_owner(kind: &ExprKind) -> bool {
    matches!(
        kind,
        ExprKind::ArrayAllocate { .. }
            | ExprKind::StringConcat { .. }
            | ExprKind::StringFromUtf8Bytes { .. }
            | ExprKind::ArgumentGet { .. }
            | ExprKind::ReadLine { .. }
            | ExprKind::DatabaseRun { .. }
            | ExprKind::FfiCall { .. }
            | ExprKind::Task { .. }
            | ExprKind::Tcp { .. }
            | ExprKind::ProcessRun { .. }
            | ExprKind::FileReadText { .. }
            | ExprKind::FileReadBytes { .. }
    )
}

// A const fn is evaluated once with just its callees, then lowered again in
// the complete program. The same array operations must survive both passes,
// even if an unrelated function or the initializer allocates strings.
fn constant_bodies(program: &Program, compiled: usize, initializer: bool) -> HashSet<FunctionId> {
    let functions = &program.function_definitions;
    let mut pending: Vec<_> = functions
        .iter()
        .filter(|f| f.is_const || (initializer && f.lowering == Some(LoweringKind::MatchBinding)))
        .collect();
    // A match in a const fn argument also has helpers of its own. Like
    // the function, they must not change when the caller creates a queue.
    for c in &program.constant_definitions {
        if c.evaluation_steps.is_some() {
            super::input::visit_expr(&c.initializer, &mut |e| {
                if let ExprKind::Call { function_id, .. } = e.kind
                    && let Some(i) = function_id.0.checked_sub(compiled)
                    && let Some(f) = functions.get(i)
                    && f.lowering == Some(LoweringKind::MatchBinding)
                {
                    pending.push(f);
                }
            });
        }
    }
    let mut bodies = HashSet::new();
    while let Some(f) = pending.pop() {
        if !bodies.insert(f.id) {
            continue;
        }
        super::visit_body(
            &f.body,
            &mut |e| {
                if let ExprKind::Call { function_id, .. } = &e.kind
                    && let Some(i) = function_id.0.checked_sub(compiled)
                    && let Some(callee) = functions.get(i)
                    && matches!(
                        callee.lowering,
                        Some(
                            LoweringKind::IfValue
                                | LoweringKind::AggregateEquality
                                | LoweringKind::MatchBinding
                                | LoweringKind::MatchSelect
                        )
                    )
                {
                    pending.push(callee);
                }
            },
            &mut |_| {},
        );
    }
    bodies
}

// A protected numeric operation returns only numbers and a literal Stop.
// Keep the operands, check and return together. A local array_copy still needs
// its ordinary allocation and a release on every exit from the function.
fn direct_attempt(f: &FunctionDefinition) -> bool {
    use ExprKind as E;
    use StatementKind as S;
    let capture = f.lowering == Some(LoweringKind::StopCapture);
    if !capture
        && f.parameters
            .last()
            .is_none_or(|p| p.name != "$capture_failures")
    {
        return false;
    }
    fn plain(ty: &Type) -> bool {
        match ty {
            Type::Array { element, .. } => plain(element),
            Type::Integer(_) | Type::Bool | Type::F32 | Type::F64 => true,
            _ => false,
        }
    }
    let array = |ty: &Type| matches!(ty, Type::DynamicArray { element } if plain(element));
    if !f
        .parameters
        .iter()
        .all(|p| plain(&p.ty) || ((capture || p.borrow.is_some()) && array(&p.ty)))
    {
        return false;
    }
    // A copy in a nested block or in an operand needs the full lexical
    // ownership pass so its storage is available again at the next operand.
    let copies: HashSet<_> = f
        .body
        .iter()
        .filter_map(|s| match &s.kind {
            S::Binding {
                borrowed: false,
                value,
                ..
            } if f.lowering.is_none()
                && matches!(value.kind, E::ArrayCopy { range: None, .. })
                && array(&value.ty) =>
            {
                Some(value.id)
            }
            _ => None,
        })
        .collect();
    let mut values = true;
    let mut locals = true;
    super::visit_body(
        &f.body,
        &mut |e| {
            values &= match &e.kind {
                E::Variable { .. } => {
                    plain(&e.ty) || array(&e.ty) || matches!(e.ty, Type::Named(_))
                }
                E::String(_) => true,
                E::Construct {
                    base: None, fields, ..
                } => fields
                    .iter()
                    .all(|f| matches!(f.origin, FieldValueOrigin::Generated { .. })),
                E::ArrayCopy { .. } => copies.contains(&e.id),
                E::Call { .. } | E::FieldAccess { .. } => true,
                E::Integer(_)
                | E::Float { .. }
                | E::Boolean(_)
                | E::Unary { .. }
                | E::Binary { .. }
                | E::Logical { .. }
                | E::ArrayLength { .. }
                | E::Array(_)
                | E::Constant { .. }
                | E::Index { .. }
                | E::ConvertInteger { .. }
                | E::ConvertNumeric { .. } => plain(&e.ty),
                _ => false,
            };
        },
        &mut |s| {
            locals &= match &s.kind {
                S::Binding {
                    ty,
                    borrowed,
                    name,
                    value,
                    ..
                } => {
                    plain(ty)
                        || (*borrowed && array(ty))
                        || copies.contains(&value.id)
                        || (name == "$operand"
                            && matches!(ty, Type::Named(_))
                            && matches!(value.kind, E::Call { .. }))
                }
                S::Assignment { target, .. } => plain(&target.ty),
                S::While { .. } | S::For { .. } => copies.is_empty(),
                _ => true,
            };
        },
    );
    values && locals
}

// Check every intermediate value. A boolean comparison can consume two strings,
// and even a parameter that is never read may need to be released at return.
fn can_skip_ownership(f: &FunctionDefinition, in_constant: bool, types: &[TypeDefinition]) -> bool {
    let plain = |mut ty: &Type| {
        if in_constant {
            while let Type::Array { element, .. } = ty {
                ty = element;
            }
        }
        if in_constant
            && let Type::Named(id) = ty
            && matches!(
                f.lowering,
                Some(LoweringKind::MatchBinding | LoweringKind::MatchSelect)
            )
        {
            let def = &types[id.0];
            return def.variants.is_some()
                && def
                    .fields
                    .iter()
                    .all(|field| matches!(field.ty, Type::Integer(_)));
        }
        matches!(ty, Type::Integer(_) | Type::Bool | Type::F32 | Type::F64)
    };
    if !f.parameters.iter().all(|p| plain(&p.ty))
        || matches!(&f.return_type, ReturnType::Value(ty) if !plain(ty))
    {
        return false;
    }

    // A read-only table of scalars has nothing to retain or release. Keep
    // the original index and its operands even if another function allocates.
    let mut plain_values = true;
    let mut uses_array = false;
    let mut local_array = false;
    let mut mutable_array = false;
    super::visit_body(
        &f.body,
        &mut |e| {
            if !in_constant && matches!(&e.ty, Type::Array { element, .. } if plain(element)) {
                uses_array = true;
            } else {
                plain_values &= plain(&e.ty);
            }
            plain_values &= !creates_owner(&e.kind);
        },
        &mut |s| {
            if let StatementKind::Binding {
                ty: Type::Array { .. },
                mutable,
                ..
            } = &s.kind
            {
                local_array = true;
                mutable_array |= *mutable;
            }
        },
    );
    // Keep generated helpers and expression-only constant initializers on
    // their existing paths. Saved images replay the latter instruction by instruction.
    plain_values && (!uses_array || (f.lowering.is_none() && local_array && !mutable_array))
}

pub(super) fn lower(program: &mut Program, transfers: HashSet<BindingId>) {
    lower_program(program, transfers, 0, false, false)
}

// Both the source evaluator and a saved initializer use an isolated program.
// At replay the reader has already checked the first compiled functions.
pub(super) fn lower_initializer(program: &mut Program, compiled: usize, calls_managed: bool) {
    lower_program(program, HashSet::new(), compiled, true, calls_managed)
}

fn lower_program(
    program: &mut Program,
    transfers: HashSet<BindingId>,
    compiled: usize,
    initializer: bool,
    calls_managed: bool,
) {
    // The standalone evaluation, the complete program and replay must all
    // emit the same retain/release instructions. On replay the callees are
    // already compiled, so only the reader can tell us about the values they handle.
    let mut needed = calls_managed
        || program.first_dynamic_array_span().is_some()
        || super::constant_usage::Values::required(program)
            != super::constant_usage::Values::Scalars;
    let mut node = 0;
    let mut binding = 0;
    visit_program(
        program,
        &mut |e| {
            needed |= creates_owner(&e.kind);
            node = node.max(e.id.0 + 1);
            if let ExprKind::Variable { id, .. } = e.kind {
                binding = binding.max(id.0 + 1);
            }
        },
        &mut |_| {},
    );
    if !needed {
        return;
    }
    visit_program(program, &mut |_| {}, &mut |s| {
        node = node.max(s.id.0 + 1);
        if let StatementKind::Binding { id, .. } = s.kind {
            binding = binding.max(id.0 + 1);
        }
    });
    for f in &program.function_definitions {
        for p in &f.parameters {
            binding = binding.max(p.id.0 + 1);
        }
    }
    let mut l = Lowerer {
        direct_attempts: program
            .function_definitions
            .iter()
            .filter(|f| direct_attempt(f))
            .map(|f| f.id)
            .collect(),
        transfers,
        node,
        binding,
        base: compiled + program.function_definitions.len(),
        arguments: std::iter::repeat_n(ArgumentOwnership::Owned, compiled)
            .chain(
                program
                    .function_definitions
                    .iter()
                    .map(FunctionDefinition::argument_ownership),
            )
            .collect(),
        types: program.type_definitions.clone(),
        functions: vec![],
        managers: vec![],
        scopes: vec![],
        loops: vec![],
    };
    let constants = constant_bodies(program, compiled, initializer);
    for f in &mut program.function_definitions {
        if l.direct_attempts.contains(&f.id) {
            l.attempt_body(&mut f.body, &mut Vec::new());
            continue;
        }
        // A single call forwards the prepared values and slice windows.
        // The tag owns nothing, and the result already belongs to the caller.
        if f.direct_dispatch()
            || can_skip_ownership(f, constants.contains(&f.id), &program.type_definitions)
        {
            continue;
        }
        // 利用者の関数は準備済みの所有を受け取ります。入口で再度保持しません。
        // 比較・表示・matchの生成関数は、呼び出し中だけ引数を借ります。
        // Every arm built by Signature::dispatch calls exactly one target.
        // The dispatcher keeps the tag and its captures (parameter zero).
        // Forward each remaining argument with its incoming ownership and slice window.
        if f.lowering == Some(LoweringKind::FunctionDispatch) {
            l.transfers
                .extend(f.parameters.iter().skip(1).map(|p| p.id));
        }
        let ownership = &l.arguments[f.id.0];
        l.scopes.push(
            f.parameters
                .iter()
                .enumerate()
                .filter(|(i, p)| !ownership.borrows(*i) && !l.transfers.contains(&p.id))
                .map(|(_, p)| p.clone())
                .collect(),
        );
        let mut body = l.body(std::mem::take(&mut f.body));
        l.cleanup(0, &mut body);
        l.scopes.pop();
        f.body = body;
    }
    program.statements = l.body(std::mem::take(&mut program.statements));
    program.function_definitions.extend(l.functions);
}
// 借用した値か、読み取り後に解放する一時的な所有値かを区別します。
struct ReadValue {
    value: Expr,
    owned: bool,
}
struct Lowerer {
    direct_attempts: HashSet<FunctionId>,
    transfers: HashSet<BindingId>,
    node: usize,
    binding: usize,
    base: usize,
    arguments: Vec<ArgumentOwnership>,
    types: Vec<TypeDefinition>,
    functions: Vec<FunctionDefinition>,
    managers: Vec<(Type, bool, FunctionId, String)>,
    scopes: Vec<Vec<Parameter>>,
    loops: Vec<usize>,
}
impl Lowerer {
    fn expr(&mut self, ty: Type, kind: ExprKind, span: Span) -> Expr {
        let id = NodeId(self.node);
        self.node += 1;
        Expr { id, ty, kind, span }
    }
    fn stmt(&mut self, kind: StatementKind, span: Span) -> Statement {
        let id = NodeId(self.node);
        self.node += 1;
        Statement { id, kind, span }
    }
    fn param(&mut self, ty: Type, span: Span) -> Parameter {
        let id = BindingId(self.binding);
        self.binding += 1;
        Parameter {
            borrow: None,
            id,
            name: format!("$owned{}", id.0),
            ty,
            span,
        }
    }
    fn var(&mut self, p: &Parameter) -> Expr {
        self.expr(
            p.ty.clone(),
            ExprKind::Variable {
                id: p.id,
                name: p.name.clone(),
            },
            p.span,
        )
    }
    fn copy(&mut self, value: &Expr) -> Expr {
        let mut value = value.clone();
        visit_expr(&mut value, &mut |e| {
            e.id = NodeId(self.node);
            self.node += 1;
        });
        value
    }
    fn int(&mut self, value: usize, span: Span) -> Expr {
        self.expr(
            Type::Integer(IntegerType::I64),
            ExprKind::Integer(value as i128),
            span,
        )
    }
    fn binary(&mut self, ty: Type, op: BinaryOp, left: Expr, right: Expr, span: Span) -> Expr {
        self.expr(
            ty,
            ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
            span,
        )
    }
    fn field(&mut self, base: Expr, id: TypeId, f: &FieldDefinition) -> Expr {
        let span = base.span;
        self.expr(
            f.ty.clone(),
            ExprKind::FieldAccess {
                type_id: id,
                field_id: f.id,
                field_name: f.name.clone(),
                base: Box::new(base),
            },
            span,
        )
    }
    fn bind(&mut self, value: Expr, mutable: bool, body: &mut Vec<Statement>) -> Parameter {
        self.bind_value(value, mutable, false, body)
    }
    fn bind_read(&mut self, value: Expr, body: &mut Vec<Statement>) -> Parameter {
        self.bind_value(value, false, true, body)
    }
    fn bind_value(
        &mut self,
        value: Expr,
        mutable: bool,
        borrowed: bool,
        body: &mut Vec<Statement>,
    ) -> Parameter {
        let mut p = self.param(value.ty.clone(), value.span);
        if borrowed {
            p.name = format!("$read{}", p.id.0);
        }
        body.push(self.stmt(
            StatementKind::Binding {
                borrowed,
                id: p.id,
                mutable,
                name: p.name.clone(),
                ty: p.ty.clone(),
                value,
            },
            p.span,
        ));
        p
    }
    fn target(p: &Parameter) -> AssignmentTarget {
        AssignmentTarget {
            id: p.id,
            name: p.name.clone(),
            root_ty: p.ty.clone(),
            projections: vec![],
            ty: p.ty.clone(),
        }
    }
    fn owns(&self, ty: &Type) -> bool {
        match ty {
            Type::String | Type::DynamicArray { .. } => true,
            Type::Array { element, length } => *length != 0 && self.owns(element),
            Type::Named(id) => self.types[id.0].fields.iter().any(|f| self.owns(&f.ty)),
            _ => false,
        }
    }
    fn function(
        &mut self,
        kind: LoweringKind,
        parameters: Vec<Parameter>,
        ret: ReturnType,
        span: Span,
    ) -> (FunctionId, String) {
        let id = FunctionId(self.base + self.functions.len());
        let name = format!("$ownership{}", id.0);
        self.functions.push(FunctionDefinition {
            is_const: false,
            external: None,
            lowering: Some(kind),
            generic_origin: None,
            id,
            name: name.clone(),
            parameters,
            return_type: ret,
            body: vec![],
            span,
        });
        (id, name)
    }
    // 管理関数は保持／解放を本文に直接生成し、入口・出口の管理を重ねません。
    fn manage(&mut self, value: Expr, retain: bool, body: &mut Vec<Statement>) {
        if !self.owns(&value.ty) {
            return;
        }
        let span = value.span;
        if value.ty == Type::String {
            body.push(self.stmt(StatementKind::StringManage { value, retain }, span));
            return;
        }
        let ty = value.ty.clone();
        let found = self
            .managers
            .iter()
            .find(|(t, r, _, _)| *t == ty && *r == retain)
            .cloned();
        let (id, name) = if let Some((_, _, id, name)) = found {
            (id, name)
        } else {
            let p = self.param(ty.clone(), span);
            let (id, name) = self.function(
                if retain {
                    LoweringKind::OwnershipRetain
                } else {
                    LoweringKind::OwnershipRelease
                },
                vec![p.clone()],
                ReturnType::Void,
                span,
            );
            self.managers.push((ty.clone(), retain, id, name.clone()));
            let mut b = vec![];
            match ty {
                Type::DynamicArray { element } => {
                    let value = self.var(&p);
                    if retain {
                        b.push(self.stmt(StatementKind::ArrayRetain { value }, span));
                    } else {
                        let condition = self.expr(
                            Type::Bool,
                            ExprKind::ArrayReleaseOwner {
                                value: Box::new(value),
                            },
                            span,
                        );
                        let value = self.var(&p);
                        let length = self.length(value);
                        let mut cleanup = vec![];
                        self.array_loop(
                            length,
                            true,
                            span,
                            |this, index| {
                                let base = this.var(&p);
                                let value = this.expr(
                                    *element,
                                    ExprKind::Index {
                                        base: Box::new(base),
                                        index: Box::new(index),
                                    },
                                    span,
                                );
                                let mut statements = vec![];
                                this.manage(value, false, &mut statements);
                                statements
                            },
                            &mut cleanup,
                        );
                        let value = self.var(&p);
                        cleanup.push(self.stmt(StatementKind::ArrayFree { value }, span));
                        b.push(self.stmt(
                            StatementKind::If {
                                branch: crate::ir::BranchOrigin::Condition,
                                condition,
                                then_body: cleanup,
                                else_body: vec![],
                            },
                            span,
                        ));
                    }
                }
                Type::Array { element, length } => {
                    let start = self.int(if retain { 0 } else { length }, span);
                    let index = self.param(Type::Integer(IntegerType::I64), span);
                    let initializer = self.stmt(
                        StatementKind::Binding {
                            borrowed: false,
                            id: index.id,
                            mutable: true,
                            name: index.name.clone(),
                            ty: index.ty.clone(),
                            value: start,
                        },
                        span,
                    );
                    let i = self.var(&index);
                    let limit = self.int(if retain { length } else { 0 }, span);
                    let condition = self.binary(
                        Type::Bool,
                        if retain {
                            BinaryOp::Less
                        } else {
                            BinaryOp::Greater
                        },
                        i,
                        limit,
                        span,
                    );
                    let i = self.var(&index);
                    let one = self.int(1, span);
                    let next = self.binary(
                        index.ty.clone(),
                        if retain {
                            BinaryOp::Add
                        } else {
                            BinaryOp::Subtract
                        },
                        i,
                        one,
                        span,
                    );
                    let update = self.stmt(
                        StatementKind::Assignment {
                            target: Self::target(&index),
                            value: next,
                        },
                        span,
                    );
                    let base = self.var(&p);
                    let mut i = self.var(&index);
                    if !retain {
                        let one = self.int(1, span);
                        i = self.binary(index.ty.clone(), BinaryOp::Subtract, i, one, span);
                    }
                    let item = self.expr(
                        *element,
                        ExprKind::Index {
                            base: Box::new(base),
                            index: Box::new(i),
                        },
                        span,
                    );
                    let mut loop_body = vec![];
                    self.manage(item, retain, &mut loop_body);
                    b.push(self.stmt(
                        StatementKind::For {
                            initializer: Box::new(initializer),
                            condition,
                            update: Box::new(update),
                            body: loop_body,
                        },
                        span,
                    ));
                }
                Type::Named(type_id) => {
                    let def = self.types[type_id.0].clone();
                    if let Some(variants) = def.variants {
                        for (tag, variant) in variants.iter().enumerate() {
                            let base = self.var(&p);
                            let tag_value = self.field(base, type_id, &def.fields[0]);
                            let expected = self.int(tag, span);
                            let condition =
                                self.binary(Type::Bool, BinaryOp::Equal, tag_value, expected, span);
                            let fields: Vec<_> = def
                                .fields
                                .iter()
                                .filter(|f| f.name.starts_with(&format!("${variant}$")))
                                .cloned()
                                .collect();
                            let mut branch = vec![];
                            self.manage_fields(&p, type_id, fields, retain, &mut branch);
                            b.push(self.stmt(
                                StatementKind::If {
                                    branch: crate::ir::BranchOrigin::Condition,
                                    condition,
                                    then_body: branch,
                                    else_body: vec![],
                                },
                                span,
                            ));
                        }
                    } else {
                        self.manage_fields(&p, type_id, def.fields, retain, &mut b);
                    }
                }
                _ => unreachable!(),
            }
            b.push(self.stmt(StatementKind::Return { value: None }, span));
            self.functions[id.0 - self.base].body = b;
            (id, name)
        };
        body.push(self.stmt(
            StatementKind::Call {
                function_id: id,
                function_name: name,
                arguments: vec![value],
            },
            span,
        ));
    }
    fn manage_fields(
        &mut self,
        p: &Parameter,
        id: TypeId,
        mut fields: Vec<FieldDefinition>,
        retain: bool,
        body: &mut Vec<Statement>,
    ) {
        if !retain {
            fields.reverse();
        }
        for f in fields {
            let base = self.var(p);
            let value = self.field(base, id, &f);
            self.manage(value, retain, body);
        }
    }
    fn cleanup(&mut self, from: usize, body: &mut Vec<Statement>) {
        let values: Vec<_> = self.scopes[from..]
            .iter()
            .rev()
            .flat_map(|s| s.iter().rev().cloned())
            .collect();
        for p in values {
            let value = self.var(&p);
            self.manage(value, false, body);
        }
    }
    fn transferred(&self, value: &Expr) -> bool {
        matches!(&value.kind, ExprKind::Variable { id, .. } if self.transfers.contains(id))
    }

    // Capture mode uses a scalar or a pair of offsets on success. Both
    // variants carry a static Stop code. Ordinary callers can project the
    // successful value directly when every argument is a read or a literal.
    fn direct_attempt_value(&self, value: &Expr) -> bool {
        use ExprKind as E;
        let call = match &value.kind {
            E::FieldAccess {
                base,
                field_id: FieldId(1),
                ..
            } => base.as_ref(),
            _ => value,
        };
        let E::Call {
            function_id,
            arguments,
            ..
        } = &call.kind
        else {
            return false;
        };
        if !self.direct_attempts.contains(function_id) {
            return false;
        }
        if call.id == value.id {
            return arguments
                .iter()
                .all(|e| matches!(e.kind, E::Variable { .. } | E::BorrowFixed { .. }));
        }
        let mut simple = true;
        for arg in arguments {
            super::input::visit_expr(arg, &mut |e| {
                simple &= matches!(
                    e.kind,
                    E::Variable { .. }
                        | E::BorrowFixed { .. }
                        | E::Array(_)
                        | E::ArrayLength { .. }
                        | E::Integer(_)
                        | E::Boolean(_)
                        | E::Float { .. }
                );
            });
        }
        simple
    }

    fn attempt_body(&mut self, body: &mut Vec<Statement>, arrays: &mut Vec<Parameter>) {
        use StatementKind as S;
        for mut s in std::mem::take(body) {
            match &mut s.kind {
                S::Binding {
                    id,
                    name,
                    ty,
                    value,
                    ..
                } if matches!(value.kind, ExprKind::ArrayCopy { .. }) => {
                    *value = self.wrap(value.clone());
                    arrays.push(Parameter {
                        id: *id,
                        name: name.clone(),
                        ty: ty.clone(),
                        span: s.span,
                        borrow: None,
                    });
                }
                S::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    self.attempt_body(then_body, arrays);
                    self.attempt_body(else_body, arrays);
                }
                S::Return { value: Some(value) } if !arrays.is_empty() => {
                    // A successful return may read the array. Evaluate it once
                    // before releasing the owner. Error returns need only the Stop.
                    if matches!(value.kind, ExprKind::Call { .. }) {
                        let result = self.bind(value.clone(), false, body);
                        *value = self.var(&result);
                    }
                    for array in arrays.iter().rev() {
                        let a = self.var(array);
                        self.manage(a, false, body);
                    }
                }
                _ => {}
            }
            body.push(s);
        }
    }

    fn prepare_transfer(&mut self, value: &mut Expr, out: &mut Vec<Statement>) {
        if self.transferred(value) {
            return;
        }
        // Evaluate the selected call before cleaning up its captures. Wrapping
        // the call would turn forwarded arguments into loans and copy them again.
        if let ExprKind::Call { arguments, .. } = &value.kind
            && arguments.iter().any(|arg| self.transferred(arg))
        {
            *value = self.owned(value.clone(), out);
            return;
        }
        let evaluated = self.wrap(value.clone());
        let p = self.bind(evaluated, false, out);
        *value = self.var(&p);
    }

    // 式を値を返す関数にすることで、while/for条件の評価位置を保ちます。
    fn wrap(&mut self, mut value: Expr) -> Expr {
        if self.direct_attempt_value(&value) {
            return value;
        }
        let span = value.span;
        let ty = value.ty.clone();
        // Capture a fixed-array loan at its source so the helper receives only the view.
        // Two fields of the same record can have the same element type.
        // Compare the complete read (including its path), ignoring the use site.
        let mut captures: Vec<(Parameter, Expr)> = Vec::new();
        visit_expr(&mut value, &mut |e| {
            if !matches!(
                e.kind,
                ExprKind::Variable { .. } | ExprKind::BorrowFixed { .. }
            ) {
                return;
            }
            let parameter = if let Some((p, _)) = captures
                .iter()
                .find(|(p, read)| p.ty == e.ty && read.kind == e.kind)
            {
                p.clone()
            } else {
                let p = self.param(e.ty.clone(), e.span);
                captures.push((p.clone(), e.clone()));
                p
            };
            e.kind = ExprKind::Variable {
                id: parameter.id,
                name: parameter.name,
            };
        });
        let (parameters, mut arguments): (Vec<_>, Vec<_>) = captures.into_iter().unzip();
        let (id, name) = self.function(
            LoweringKind::OwnershipExpression,
            parameters,
            ReturnType::Value(ty.clone()),
            span,
        );
        let mut body = vec![];
        let result = self.owned(value, &mut body);
        body.push(self.stmt(
            StatementKind::Return {
                value: Some(result),
            },
            span,
        ));
        self.functions[id.0 - self.base].body = body;
        for argument in &mut arguments {
            argument.id = NodeId(self.node);
            self.node += 1;
        }
        self.expr(
            ty,
            ExprKind::Call {
                function_id: id,
                function_name: name,
                arguments,
            },
            span,
        )
    }
    // 束縛の読み取りでは所有を増やしません。一時値はconsumer後に解放します。
    fn read(&mut self, mut value: Expr, body: &mut Vec<Statement>) -> ReadValue {
        if self.direct_attempt_value(&value) {
            return ReadValue {
                value: self.owned(value, body),
                owned: true,
            };
        }
        let mut parent = None;
        match &mut value.kind {
            ExprKind::BorrowFixed { .. }
            | ExprKind::Variable { .. }
            | ExprKind::Constant { .. }
            | ExprKind::Boolean(_)
            | ExprKind::String(_)
            | ExprKind::Integer(_)
            | ExprKind::Float { .. } => {}
            ExprKind::FieldAccess { base, .. } => {
                let read = self.read(*base.clone(), body);
                **base = self.copy(&read.value);
                parent = Some(read);
            }
            ExprKind::Index { base, index } => {
                let read = self.read(*base.clone(), body);
                **base = self.copy(&read.value);
                **index = self.owned(*index.clone(), body);
                parent = Some(read);
            }
            _ => {
                return ReadValue {
                    value: self.owned(value, body),
                    owned: true,
                };
            }
        }
        let owned = parent.as_ref().is_some_and(|p| p.owned);
        let p = if owned {
            self.bind(value, false, body)
        } else {
            self.bind_read(value, body)
        };
        if let Some(parent) = parent.filter(|p| p.owned) {
            // 一時的な複合値からの抽出は、選んだ値を保持してから元を解放します。
            // 無関係なフィールドの寿命は延ばさず、次のオペランドの予算を保ちます。
            let selected = self.var(&p);
            self.manage(selected, true, body);
            self.manage(parent.value, false, body);
        }
        ReadValue {
            value: self.var(&p),
            owned,
        }
    }
    // Only a borrowed array precedes a window. Resolve its length after
    // selecting the array and before evaluating either bound.
    fn call_arguments(
        &mut self,
        arguments: &mut [Expr],
        callee: Option<FunctionId>,
        mut evaluate: impl FnMut(&mut Self, &mut Expr, bool),
    ) {
        let mut args = arguments.iter_mut().enumerate().peekable();
        while let Some((i, arg)) = args.next() {
            let borrowed = callee.is_none_or(|id| self.arguments[id.0].borrows(i));
            if borrowed && self.transferred(arg) {
                continue;
            }
            let selected =
                (borrowed && matches!(arg.ty, Type::DynamicArray { .. }) && arg.indexed_path())
                    .then_some(arg.id);
            evaluate(self, arg, borrowed);
            if let Some(source) = selected
                && let Some((_, window)) = args.peek_mut()
            {
                bind_borrowed_length(window, source, || self.copy(arg));
            }
        }
    }

    fn owned(&mut self, mut value: Expr, body: &mut Vec<Statement>) -> Expr {
        if self.direct_attempt_value(&value) {
            let result = self.bind(value, false, body);
            return self.var(&result);
        }
        let span = value.span;
        if matches!(
            value.kind,
            ExprKind::Variable { .. }
                | ExprKind::Constant { .. }
                | ExprKind::FieldAccess { .. }
                | ExprKind::Index { .. }
        ) {
            let read = self.read(value, body);
            if read.owned {
                return read.value;
            }
            return self.copy_owned(read.value, body);
        }
        if let ExprKind::ArrayRepeat { value: seed, count } = value.kind {
            let seed = self.read(*seed, body);
            let count = self.owned(*count, body);
            let input = self.copy(&seed.value);
            let result = self.repeat(input, count, span, body);
            if seed.owned {
                self.manage(seed.value, false, body);
            }
            return result;
        }
        if let ExprKind::ArrayTryPush { source, item } = value.kind {
            return self.try_push(*source, *item, span, body);
        }
        if let ExprKind::ArrayAppend {
            source,
            range,
            item,
        } = value.kind
        {
            let source = self.read(*source, body);
            let range =
                range.map(|(start, end)| (self.owned(*start, body), self.owned(*end, body)));
            let item = self.read(*item, body);
            let input = self.copy(&source.value);
            let tail = self.copy(&item.value);
            let result = self.copy_array(input, range, Some(tail), span, body);
            if item.owned {
                self.manage(item.value, false, body);
            }
            if source.owned {
                self.manage(source.value, false, body);
            }
            return result;
        }
        if let ExprKind::ArrayCopy {
            value: source,
            range,
        } = value.kind
        {
            let source = self.read(*source, body);
            let range =
                range.map(|(start, end)| (self.owned(*start, body), self.owned(*end, body)));
            let input = self.copy(&source.value);
            let result = self.copy_array(input, range, None, span, body);
            if source.owned {
                self.manage(source.value, false, body);
            }
            return result;
        }
        if let ExprKind::Logical { op, left, right } = value.kind {
            let left = self.owned(*left, body);
            let result = self.bind(left, true, body);
            let mut condition = self.var(&result);
            if op == LogicalOp::Or {
                condition = self.expr(
                    Type::Bool,
                    ExprKind::Unary {
                        op: UnaryOp::Not,
                        value: Box::new(condition),
                    },
                    span,
                );
            }
            let mut branch = vec![];
            let right = self.owned(*right, &mut branch);
            branch.push(self.stmt(
                StatementKind::Assignment {
                    target: Self::target(&result),
                    value: right,
                },
                span,
            ));
            body.push(self.stmt(
                StatementKind::If {
                    branch: crate::ir::BranchOrigin::Condition,
                    condition,
                    then_body: branch,
                    else_body: vec![],
                },
                span,
            ));
            return self.var(&result);
        }
        let fresh = creates_owner(&value.kind)
            || matches!(
                value.kind,
                ExprKind::Call { .. } | ExprKind::Array(_) | ExprKind::Construct { base: None, .. }
            );
        #[derive(Clone, Copy)]
        enum OperandUse {
            Read,
            Transfer,
            TemporaryCopy,
        }
        use OperandUse::{Read, TemporaryCopy, Transfer};
        let mut children = vec![];
        let mut child =
            |e: &mut Expr, usage: OperandUse, this: &mut Self, body: &mut Vec<Statement>| {
                *e = match usage {
                    Transfer if this.transferred(e) => return,
                    Transfer | TemporaryCopy => {
                        let value = this.owned(e.clone(), body);
                        children.push((this.copy(&value), usage));
                        value
                    }
                    Read => {
                        let read = this.read(e.clone(), body);
                        if read.owned {
                            children.push((this.copy(&read.value), Read));
                        }
                        read.value
                    }
                };
            };
        match &mut value.kind {
            ExprKind::StringFromUtf8Bytes { bytes, start, end } => {
                child(bytes, Read, self, body);
                child(start, Read, self, body);
                child(end, Read, self, body);
            }
            ExprKind::ArrayCapacity { value }
            | ExprKind::ArrayLength { value }
            | ExprKind::DatabaseRun { request: value }
            | ExprKind::ProcessRun { request: value }
            | ExprKind::ArgumentGet { index: value }
            | ExprKind::ReadLine { max_bytes: value }
            | ExprKind::StringByteLength { value }
            | ExprKind::ConvertNumeric { value, .. }
            | ExprKind::ConvertInteger { value, .. }
            | ExprKind::Unary { value, .. } => child(value, Read, self, body),
            ExprKind::StringByteAt {
                value: left,
                index: right,
            }
            | ExprKind::FileReadText {
                name: left,
                max_bytes: right,
            }
            | ExprKind::FileReadBytes {
                name: left,
                max_bytes: right,
            }
            | ExprKind::StringConcat { left, right }
            | ExprKind::Binary { left, right, .. } => {
                child(left, Read, self, body);
                child(right, Read, self, body);
            }
            ExprKind::Construct { base, fields, .. } => {
                if let Some(base) = base {
                    child(base, TemporaryCopy, self, body);
                }
                for f in fields {
                    child(
                        &mut f.value,
                        if base.is_none() {
                            Transfer
                        } else {
                            TemporaryCopy
                        },
                        self,
                        body,
                    );
                }
            }
            ExprKind::Array(values) => {
                for v in values {
                    child(v, Transfer, self, body);
                }
            }
            ExprKind::Task { arguments, .. } | ExprKind::Tcp { arguments, .. } => {
                for v in arguments {
                    child(v, Read, self, body);
                }
            }
            ExprKind::FfiCall { arguments, .. } => {
                self.call_arguments(arguments, None, |this, v, _| child(v, Read, this, body));
            }
            ExprKind::Call {
                function_id,
                arguments,
                ..
            } => {
                self.call_arguments(arguments, Some(*function_id), |this, v, borrowed| {
                    child(v, if borrowed { Read } else { Transfer }, this, body);
                });
            }
            ExprKind::Let { .. } | ExprKind::Conditional { .. } => {
                unreachable!("aggregate lowering precedes ownership")
            }
            _ => {}
        }
        let p = self.bind(value, false, body);
        if !fresh {
            let v = self.var(&p);
            self.manage(v, true, body);
        }
        // 引数や新しい複合値へ渡した所有は、ここで重ねて解放しません。
        for (value, usage) in children.into_iter().rev() {
            if !matches!(usage, Transfer) {
                self.manage(value, false, body);
            }
        }
        self.var(&p)
    }
    fn replace(&mut self, old: Expr, new: Expr) -> Expr {
        if !self.owns(&new.ty) {
            return new;
        }
        let span = new.span;
        let ty = new.ty.clone();
        let a = self.param(ty.clone(), span);
        let b = self.param(ty.clone(), span);
        let (id, name) = self.function(
            LoweringKind::OwnershipReplace,
            vec![a.clone(), b.clone()],
            ReturnType::Value(ty.clone()),
            span,
        );
        let mut body = vec![];
        let old_value = self.var(&a);
        self.manage(old_value, false, &mut body);
        let result = self.var(&b);
        body.push(self.stmt(
            StatementKind::Return {
                value: Some(result),
            },
            span,
        ));
        self.functions[id.0 - self.base].body = body;
        self.expr(
            ty,
            ExprKind::Call {
                function_id: id,
                function_name: name,
                arguments: vec![old, new],
            },
            span,
        )
    }
    fn body(&mut self, source: Vec<Statement>) -> Vec<Statement> {
        self.scopes.push(vec![]);
        let mut out = vec![];
        for s in source {
            self.statement(s, &mut out);
        }
        self.cleanup(self.scopes.len() - 1, &mut out);
        self.scopes.pop();
        out
    }
    fn statement(&mut self, mut s: Statement, out: &mut Vec<Statement>) {
        let span = s.span;
        match &mut s.kind {
            StatementKind::ArrayOpenSlot { .. }
            | StatementKind::ArrayInitialize { .. }
            | StatementKind::ArrayRetain { .. }
            | StatementKind::ArrayFree { .. } => {
                unreachable!("array storage statements are generated after ownership expansion")
            }
            // A lexical array loan reads an existing owner. Only the owner's scope releases it.
            StatementKind::Binding {
                borrowed: true,
                value,
                ..
            } => {
                if value.indexed_path() {
                    let selected = self.read(value.clone(), out);
                    debug_assert!(!selected.owned);
                    *value = selected.value;
                }
            }
            StatementKind::ArrayIndexCheck { .. } | StatementKind::ArrayRangeCheck { .. } => {}
            StatementKind::Binding {
                id,
                name,
                ty,
                value,
                ..
            } => {
                *value = self.wrap(value.clone());
                if self.transfers.contains(id) {
                    // The caller of a returned value or the deferred callee
                    // releases it. The enclosing block must not release it again.
                    out.push(s);
                    return;
                }
                self.scopes.last_mut().unwrap().push(Parameter {
                    borrow: None,
                    id: *id,
                    name: name.clone(),
                    ty: ty.clone(),
                    span,
                });
            }
            StatementKind::Assignment {
                value:
                    Expr {
                        kind: ExprKind::ArrayReserve { total, .. },
                        ..
                    },
                ..
            } => {
                // The reservation passes ownership of the existing elements to its result.
                **total = self.wrap((**total).clone());
            }
            StatementKind::Assignment { target, value } => {
                let mut old = self.expr(
                    target.root_ty.clone(),
                    ExprKind::Variable {
                        id: target.id,
                        name: target.name.clone(),
                    },
                    span,
                );
                for AssignmentProjection::Index {
                    index,
                    element,
                    span,
                    ..
                }
                | AssignmentProjection::DynamicIndex {
                    index,
                    element,
                    span,
                } in &mut target.projections
                {
                    let evaluated = self.wrap(index.clone());
                    let p = self.bind(evaluated, false, out);
                    *index = self.var(&p);
                    let i = self.var(&p);
                    old = self.expr(
                        element.clone(),
                        ExprKind::Index {
                            base: Box::new(old),
                            index: Box::new(i),
                        },
                        *span,
                    );
                    // 各段階の範囲検査を、次の添字や右辺より先に実行します。借用一時値です。
                    let checked = self.copy(&old);
                    self.bind(checked, false, out);
                }
                let new = self.wrap(value.clone());
                *value = self.replace(old, new);
            }
            StatementKind::FileWriteNew {
                name,
                text,
                max_bytes,
            }
            | StatementKind::FileWriteBytesNew {
                name,
                bytes: text,
                max_bytes,
            } => {
                let mut owners = vec![];
                for operand in [name, text, max_bytes] {
                    let read = self.read(operand.clone(), out);
                    if read.owned {
                        owners.push(self.copy(&read.value));
                    }
                    *operand = read.value;
                }
                out.push(s);
                for owner in owners.into_iter().rev() {
                    self.manage(owner, false, out);
                }
                return;
            }
            StatementKind::Print { value } | StatementKind::Write { value, .. } => {
                let read = self.read(value.clone(), out);
                *value = self.copy(&read.value);
                out.push(s);
                if read.owned {
                    self.manage(read.value, false, out);
                }
                return;
            }
            StatementKind::Call {
                function_id,
                arguments,
                ..
            } => {
                let mut owners = vec![];
                self.call_arguments(arguments, Some(*function_id), |this, a, borrowed| {
                    if borrowed {
                        let read = this.read(a.clone(), out);
                        if read.owned {
                            owners.push(this.copy(&read.value));
                        }
                        *a = read.value;
                    } else {
                        this.prepare_transfer(a, out);
                    }
                });
                out.push(s);
                for value in owners.into_iter().rev() {
                    self.manage(value, false, out);
                }
                return;
            }
            StatementKind::Return { value } => {
                if let Some(v) = value {
                    self.prepare_transfer(v, out);
                }
                self.cleanup(0, out);
            }
            StatementKind::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                *condition = self.wrap(condition.clone());
                *then_body = self.body(std::mem::take(then_body));
                *else_body = self.body(std::mem::take(else_body));
            }
            StatementKind::While { condition, body } => {
                *condition = self.wrap(condition.clone());
                self.loops.push(self.scopes.len());
                *body = self.body(std::mem::take(body));
                self.loops.pop();
            }
            StatementKind::For {
                initializer,
                condition,
                update,
                body,
            } => {
                self.scopes.push(vec![]);
                let mut init = vec![];
                self.statement(*initializer.clone(), &mut init);
                assert_eq!(
                    init.len(),
                    1,
                    "for initializer is a binding or scalar assignment"
                );
                **initializer = init.pop().unwrap();
                *condition = self.wrap(condition.clone());
                let mut updates = vec![];
                self.statement(*update.clone(), &mut updates);
                assert_eq!(updates.len(), 1, "for update is a scalar assignment");
                **update = updates.pop().unwrap();
                self.loops.push(self.scopes.len());
                *body = self.body(std::mem::take(body));
                self.loops.pop();
                out.push(s);
                self.cleanup(self.scopes.len() - 1, out);
                self.scopes.pop();
                return;
            }
            StatementKind::Flush => {}
            StatementKind::Break | StatementKind::Continue => {
                self.cleanup(*self.loops.last().unwrap(), out)
            }
            StatementKind::StringManage { .. } => unreachable!("ownership is lowered once"),
        }
        out.push(s);
    }
}
