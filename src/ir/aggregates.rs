//! 複合値の比較・表示とmatch式を、コピー・走査・分岐が見える共通IRへ展開します。
use super::*;
use crate::source::Span;

mod recovery;
pub(in crate::ir) use recovery::{
    PrecisionChecks, float_integer_checks, index_check, integer_checks, integer_conversion_checks,
    negation_check, precision_checks, slice_check,
};

pub(super) fn lower(program: &mut Program) -> Result<(), crate::diagnostic::Diagnostic> {
    lower_after(program, 0)
}

// Image verification already has the first functions in bytecode form.
pub(super) fn lower_after(
    program: &mut Program,
    compiled: usize,
) -> Result<(), crate::diagnostic::Diagnostic> {
    let mut node = 0;
    let mut binding = 0;
    visit_program(
        program,
        &mut |expr| {
            node = node.max(expr.id.0 + 1);
            if let ExprKind::Variable { id, .. } | ExprKind::Let { binding: id, .. } = expr.kind {
                binding = binding.max(id.0 + 1);
            }
        },
        &mut |_| {},
    );
    visit_program(program, &mut |_| {}, &mut |stmt| {
        node_id_max(stmt, &mut binding);
    });
    // 文だけのNodeIdも含めます。
    visit_program(program, &mut |_| {}, &mut |stmt| {
        node = node.max(stmt.id.0 + 1);
    });
    for function in &program.function_definitions {
        for parameter in &function.parameters {
            binding = binding.max(parameter.id.0 + 1);
        }
    }
    let mut lowerer = Lowerer {
        node,
        binding,
        base: compiled + program.function_definitions.len(),
        types: program.type_definitions.clone(),
        functions: Vec::new(),
    };
    lowerer.lower_attempts(program)?;
    let mut lower = |expr: &mut Expr| {
        if matches!(
            expr.kind,
            ExprKind::Let { .. } | ExprKind::Conditional { .. }
        ) {
            expr.kind = lowerer.expression_function(expr.clone()).kind;
        }
        if let ExprKind::Binary { op, left, right } = &expr.kind
            && matches!(
                left.ty,
                Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. }
            )
            && matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
        {
            let call = lowerer.equal(*left.clone(), *right.clone(), expr.span);
            expr.kind = if *op == BinaryOp::Equal {
                call.kind
            } else {
                ExprKind::Unary {
                    op: UnaryOp::Not,
                    value: Box::new(call),
                }
            };
        }
    };
    // Executable expressions (including the compiler's temporary evaluation
    // function) need helpers. Keep the original typed operators alongside
    // frozen constants so image readers can check them as data. A match
    // still uses the existing binding and selection helpers.
    for c in &mut program.constant_definitions {
        let mut has_match = false;
        super::input::visit_expr(&c.initializer, &mut |e| {
            has_match |= matches!(e.kind, ExprKind::Let { .. });
        });
        if has_match {
            visit_expr(&mut c.initializer, &mut |e| {
                // Leave outer if expressions and array comparisons in the
                // initializer for replay. Only match needs saved helpers.
                if matches!(
                    e.kind,
                    ExprKind::Let { .. }
                        | ExprKind::Conditional {
                            syntax: crate::source::SelectionSyntax::Match,
                            ..
                        }
                ) {
                    lower(e);
                }
            });
        }
    }
    visit_executable(program, &mut lower, &mut |_| {});
    visit_program(program, &mut |_| {}, &mut |stmt| {
        if let StatementKind::Print { value } = &stmt.kind
            && matches!(
                value.ty,
                Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. }
            )
        {
            stmt.kind = lowerer.write(value.clone(), stmt.span, true).kind;
        }
    });
    program.function_definitions.extend(lowerer.functions);
    Ok(())
}

fn node_id_max(stmt: &Statement, binding: &mut usize) {
    let id = match &stmt.kind {
        StatementKind::Binding { id, .. } => Some(*id),
        StatementKind::Assignment { target, .. } => Some(target.id),
        _ => None,
    };
    if let Some(id) = id {
        *binding = (*binding).max(id.0 + 1);
    }
}

// ID の収集などでは、定数の初期化式と確定値もたどります。
pub(crate) fn visit_program(
    p: &mut Program,
    expr: &mut impl FnMut(&mut Expr),
    stmt: &mut impl FnMut(&mut Statement),
) {
    for c in &mut p.constant_definitions {
        visit_expr(&mut c.initializer, expr);
        visit_expr(&mut c.value, expr);
    }
    visit_executable(p, expr, stmt);
}

fn visit_executable(
    p: &mut Program,
    expr: &mut impl FnMut(&mut Expr),
    stmt: &mut impl FnMut(&mut Statement),
) {
    for t in &mut p.type_definitions {
        for f in &mut t.fields {
            if let Some(v) = &mut f.default {
                visit_expr(v, expr);
            }
        }
    }
    for f in &mut p.function_definitions {
        visit_body(&mut f.body, expr, stmt);
    }
    visit_body(&mut p.statements, expr, stmt);
}
pub(super) fn visit_body(
    body: &mut [Statement],
    f: &mut impl FnMut(&mut Expr),
    s: &mut impl FnMut(&mut Statement),
) {
    for stmt in body {
        match &mut stmt.kind {
            StatementKind::ArrayInitialize { array, value } => {
                visit_expr(array, f);
                visit_expr(value, f);
            }
            StatementKind::FileWriteNew {
                name: length,
                text: start,
                max_bytes: end,
            }
            | StatementKind::FileWriteBytesNew {
                name: length,
                bytes: start,
                max_bytes: end,
            }
            | StatementKind::ArrayRangeCheck { length, start, end } => {
                visit_expr(length, f);
                visit_expr(start, f);
                visit_expr(end, f);
            }
            StatementKind::ArrayIndexCheck { length, index } => {
                visit_expr(length, f);
                visit_expr(index, f);
            }
            StatementKind::ArrayOpenSlot { value }
            | StatementKind::ArrayRetain { value }
            | StatementKind::ArrayFree { value }
            | StatementKind::StringManage { value, .. }
            | StatementKind::Binding { value, .. }
            | StatementKind::Print { value }
            | StatementKind::Write { value, .. } => visit_expr(value, f),
            StatementKind::Assignment { target, value } => {
                for AssignmentProjection::Index { index, .. }
                | AssignmentProjection::DynamicIndex { index, .. } in &mut target.projections
                {
                    visit_expr(index, f);
                }
                visit_expr(value, f);
            }
            StatementKind::Call { arguments, .. } => {
                for e in arguments {
                    visit_expr(e, f);
                }
            }
            StatementKind::Return { value } => {
                if let Some(v) = value {
                    visit_expr(v, f);
                }
            }
            StatementKind::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                visit_expr(condition, f);
                visit_body(then_body, f, s);
                visit_body(else_body, f, s);
            }
            StatementKind::While { condition, body } => {
                visit_expr(condition, f);
                visit_body(body, f, s);
            }
            StatementKind::For {
                initializer,
                condition,
                update,
                body,
            } => {
                visit_body(std::slice::from_mut(initializer), f, s);
                visit_expr(condition, f);
                visit_body(std::slice::from_mut(update), f, s);
                visit_body(body, f, s);
            }
            StatementKind::Flush | StatementKind::Break | StatementKind::Continue => {}
        }
        s(stmt);
    }
}
// Both ordinary calls and attempt evaluate the selected array before its
// window. Nested calls in a bound refer to their own argument NodeIds.
pub(super) fn bind_borrowed_length(
    window: &mut Expr,
    source: NodeId,
    mut read: impl FnMut() -> Expr,
) {
    visit_expr(window, &mut |expr| {
        if matches!(expr.kind, ExprKind::BorrowedLength { source: id } if id == source) {
            expr.kind = ExprKind::ArrayLength {
                value: Box::new(read()),
            };
        }
    });
}

pub(super) fn visit_expr(expr: &mut Expr, f: &mut impl FnMut(&mut Expr)) {
    match &mut expr.kind {
        ExprKind::Let { value, body, .. } => {
            visit_expr(value, f);
            visit_expr(body, f);
        }
        ExprKind::Conditional {
            condition,
            then_value,
            else_value,
            ..
        } => {
            visit_expr(condition, f);
            visit_expr(then_value, f);
            visit_expr(else_value, f);
        }
        ExprKind::ArrayCopy { value, range }
        | ExprKind::ArrayAppend {
            source: value,
            range,
            ..
        } => {
            visit_expr(value, f);
            if let Some((start, end)) = range {
                visit_expr(start, f);
                visit_expr(end, f);
            }
            if let ExprKind::ArrayAppend { item, .. } = &mut expr.kind {
                visit_expr(item, f);
            }
        }
        ExprKind::StringFromUtf8Bytes { bytes, start, end } => {
            visit_expr(bytes, f);
            visit_expr(start, f);
            visit_expr(end, f);
        }
        ExprKind::ArrayAllocate { length: value, .. }
        | ExprKind::ArrayReleaseOwner { value }
        | ExprKind::Constant { value, .. }
        | ExprKind::ArrayCapacity { value }
        | ExprKind::ArrayLength { value }
        | ExprKind::DatabaseRun { request: value }
        | ExprKind::ProcessRun { request: value }
        | ExprKind::ArgumentGet { index: value }
        | ExprKind::ReadLine { max_bytes: value }
        | ExprKind::StringByteLength { value }
        | ExprKind::ConvertNumeric { value, .. }
        | ExprKind::ConvertInteger { value, .. }
        | ExprKind::Unary { value, .. }
        | ExprKind::FieldAccess { base: value, .. } => visit_expr(value, f),
        ExprKind::ArrayTryPush {
            source: left,
            item: right,
        }
        | ExprKind::ArrayRepeat {
            value: left,
            count: right,
        }
        | ExprKind::StringByteAt {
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
        | ExprKind::ArrayReserve {
            array: left,
            total: right,
            ..
        }
        | ExprKind::StringConcat { left, right }
        | ExprKind::Logical { left, right, .. }
        | ExprKind::Binary { left, right, .. }
        | ExprKind::Index {
            base: left,
            index: right,
        } => {
            visit_expr(left, f);
            visit_expr(right, f);
        }
        ExprKind::Construct { base, fields, .. } => {
            if let Some(v) = base {
                visit_expr(v, f);
            }
            for field in fields {
                visit_expr(&mut field.value, f);
            }
        }
        ExprKind::Array(values)
        | ExprKind::FfiCall {
            arguments: values, ..
        }
        | ExprKind::Task {
            arguments: values, ..
        }
        | ExprKind::Tcp {
            arguments: values, ..
        }
        | ExprKind::Call {
            arguments: values, ..
        } => {
            for v in values {
                visit_expr(v, f);
            }
        }
        _ => {}
    }
    f(expr);
}

impl Lowerer {
    fn length(&mut self, p: &Parameter, span: Span) -> Expr {
        if let Type::Array { length, .. } = p.ty {
            return self.int(length, span);
        }
        let value = self.var(p, span);
        self.expr(
            Type::Integer(IntegerType::I64),
            ExprKind::ArrayLength {
                value: Box::new(value),
            },
            span,
        )
    }
    fn fragment(&mut self, text: &str, span: Span) -> Statement {
        let value = self.expr(Type::String, ExprKind::String(text.into()), span);
        self.stmt(
            StatementKind::Write {
                value,
                quoted: false,
            },
            span,
        )
    }
    fn write(&mut self, value: Expr, span: Span, newline: bool) -> Statement {
        if !matches!(
            value.ty,
            Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. }
        ) {
            let quoted = value.ty == Type::String;
            return self.stmt(StatementKind::Write { value, quoted }, span);
        }
        let ty = value.ty.clone();
        let id = FunctionId(self.base + self.functions.len());
        let name = format!("$display{}", id.0);
        let input = self.param("$value", ty.clone(), span);
        self.functions.push(FunctionDefinition {
            is_const: false,
            external: None,
            lowering: Some(LoweringKind::AggregateDisplay),
            generic_origin: None,
            id,
            name: name.clone(),
            parameters: vec![input.clone()],
            return_type: ReturnType::Void,
            body: vec![],
            span,
        });
        let mut body = Vec::new();
        match ty {
            Type::Array { element, .. } | Type::DynamicArray { element } => {
                body.push(self.fragment("[", span));
                let index = self.param("$index", Type::Integer(IntegerType::I64), span);
                let zero = self.int(0, span);
                let initializer = self.stmt(
                    StatementKind::Binding {
                        borrowed: false,
                        id: index.id,
                        name: index.name.clone(),
                        ty: index.ty.clone(),
                        mutable: true,
                        value: zero,
                    },
                    span,
                );
                let i = self.var(&index, span);
                let limit = self.length(&input, span);
                let condition = self.binary(Type::Bool, BinaryOp::Less, i, limit, span);
                let i = self.var(&index, span);
                let zero = self.int(0, span);
                let nonfirst = self.binary(Type::Bool, BinaryOp::NotEqual, i, zero, span);
                let separator = self.fragment(", ", span);
                let separator = self.stmt(
                    StatementKind::If {
                        branch: crate::ir::BranchOrigin::Condition,
                        condition: nonfirst,
                        then_body: vec![separator],
                        else_body: vec![],
                    },
                    span,
                );
                let base = self.var(&input, span);
                let i = self.var(&index, span);
                let item = self.expr(
                    *element,
                    ExprKind::Index {
                        base: Box::new(base),
                        index: Box::new(i),
                    },
                    span,
                );
                let item = self.write(item, span, false);
                let i = self.var(&index, span);
                let one = self.int(1, span);
                let next = self.binary(index.ty.clone(), BinaryOp::Add, i, one, span);
                let update = self.stmt(
                    StatementKind::Assignment {
                        target: AssignmentTarget {
                            id: index.id,
                            name: index.name,
                            root_ty: index.ty.clone(),
                            ty: index.ty,
                            projections: vec![],
                        },
                        value: next,
                    },
                    span,
                );
                body.push(self.stmt(
                    StatementKind::For {
                        initializer: Box::new(initializer),
                        condition,
                        update: Box::new(update),
                        body: vec![separator, item],
                    },
                    span,
                ));
                body.push(self.fragment("]", span));
            }
            Type::Named(type_id) => {
                let definition = self.types[type_id.0].clone();
                if let Some(variants) = definition.variants {
                    for (tag, variant) in variants.iter().enumerate() {
                        let value = self.var(&input, span);
                        let value = self.field(value, type_id, &definition.fields[0], span);
                        let expected = self.int(tag, span);
                        let condition =
                            self.binary(Type::Bool, BinaryOp::Equal, value, expected, span);
                        let fields: Vec<_> = definition
                            .fields
                            .iter()
                            .filter(|f| f.name.starts_with(&format!("${variant}$")))
                            .cloned()
                            .collect();
                        let mut branch = vec![self.fragment(variant, span)];
                        branch.extend(self.write_fields(type_id, &fields, &input, span));
                        body.push(self.stmt(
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
                    body.extend(self.write_fields(type_id, &definition.fields, &input, span));
                }
            }
            _ => unreachable!(),
        }
        if newline {
            let empty = self.expr(Type::String, ExprKind::String(String::new()), span);
            body.push(self.stmt(StatementKind::Print { value: empty }, span));
        }
        body.push(self.stmt(StatementKind::Return { value: None }, span));
        self.functions[id.0 - self.base].body = body;
        self.stmt(
            StatementKind::Call {
                function_id: id,
                function_name: name,
                arguments: vec![value],
            },
            span,
        )
    }
    fn write_fields(
        &mut self,
        type_id: TypeId,
        fields: &[FieldDefinition],
        input: &Parameter,
        span: Span,
    ) -> Vec<Statement> {
        let tuple = crate::ast::is_tuple_type(&self.types[type_id.0].name);
        let mut body = vec![self.fragment(if tuple { "(" } else { "{" }, span)];
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                body.push(self.fragment(", ", span));
            }
            if !tuple {
                let name = field.name.rsplit('$').next().unwrap();
                body.push(self.fragment(&format!("{name}: "), span));
            }
            let base = self.var(input, span);
            let value = self.field(base, type_id, field, span);
            body.push(self.write(value, span, false));
        }
        if tuple && fields.len() == 1 {
            body.push(self.fragment(",", span));
        }
        body.push(self.fragment(if tuple { ")" } else { "}" }, span));
        body
    }
}

#[derive(Default)]
struct Lowerer {
    node: usize,
    binding: usize,
    base: usize,
    types: Vec<TypeDefinition>,
    functions: Vec<FunctionDefinition>,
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
    fn var(&mut self, p: &Parameter, span: Span) -> Expr {
        self.expr(
            p.ty.clone(),
            ExprKind::Variable {
                id: p.id,
                name: p.name.clone(),
            },
            span,
        )
    }
    fn param(&mut self, name: &str, ty: Type, span: Span) -> Parameter {
        let id = BindingId(self.binding);
        self.binding += 1;
        Parameter {
            borrow: None,
            id,
            name: name.into(),
            ty,
            span,
        }
    }
    fn bool(&mut self, value: bool, span: Span) -> Expr {
        self.expr(Type::Bool, ExprKind::Boolean(value), span)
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
    fn ret(&mut self, value: Expr, span: Span) -> Statement {
        self.stmt(StatementKind::Return { value: Some(value) }, span)
    }
    fn reject_unless(&mut self, equal: Expr, span: Span) -> Statement {
        let condition = self.expr(
            Type::Bool,
            ExprKind::Unary {
                op: UnaryOp::Not,
                value: Box::new(equal),
            },
            span,
        );
        let no = self.bool(false, span);
        let ret = self.ret(no, span);
        self.stmt(
            StatementKind::If {
                branch: crate::ir::BranchOrigin::Condition,
                condition,
                then_body: vec![ret],
                else_body: vec![],
            },
            span,
        )
    }
    fn field(&mut self, base: Expr, type_id: TypeId, field: &FieldDefinition, span: Span) -> Expr {
        self.expr(
            field.ty.clone(),
            ExprKind::FieldAccess {
                type_id,
                field_id: field.id,
                field_name: field.name.clone(),
                base: Box::new(base),
            },
            span,
        )
    }
    fn equal(&mut self, left: Expr, right: Expr, span: Span) -> Expr {
        if !matches!(
            left.ty,
            Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. }
        ) {
            return self.binary(Type::Bool, BinaryOp::Equal, left, right, span);
        }
        let ty = left.ty.clone();
        let id = FunctionId(self.base + self.functions.len());
        let name = format!("$equal{}", id.0);
        let a = self.param("$left", ty.clone(), span);
        let b = self.param("$right", ty.clone(), span);
        self.functions.push(FunctionDefinition {
            is_const: false,
            external: None,
            lowering: Some(LoweringKind::AggregateEquality),
            generic_origin: None,
            id,
            name: name.clone(),
            parameters: vec![a.clone(), b.clone()],
            return_type: ReturnType::Value(Type::Bool),
            body: vec![],
            span,
        });
        let mut body = Vec::new();
        // Array and product checks return early on a mismatch. Each enum arm
        // returns its own result, so only an unknown tag reaches the fallback.
        let fallback = match ty {
            Type::Array { element, .. } | Type::DynamicArray { element } => {
                if matches!(a.ty, Type::DynamicArray { .. }) {
                    let al = self.length(&a, span);
                    let bl = self.length(&b, span);
                    let equal = self.binary(Type::Bool, BinaryOp::Equal, al, bl, span);
                    body.push(self.reject_unless(equal, span));
                }
                let i = self.param("$index", Type::Integer(IntegerType::I64), span);
                let zero = self.int(0, span);
                let initializer = self.stmt(
                    StatementKind::Binding {
                        borrowed: false,
                        id: i.id,
                        name: i.name.clone(),
                        ty: i.ty.clone(),
                        mutable: true,
                        value: zero,
                    },
                    span,
                );
                let index = self.var(&i, span);
                let limit = self.length(&a, span);
                let condition = self.binary(Type::Bool, BinaryOp::Less, index, limit, span);
                let av = self.var(&a, span);
                let index = self.var(&i, span);
                let av = self.expr(
                    *element.clone(),
                    ExprKind::Index {
                        base: Box::new(av),
                        index: Box::new(index),
                    },
                    span,
                );
                let bv = self.var(&b, span);
                let index = self.var(&i, span);
                let bv = self.expr(
                    *element,
                    ExprKind::Index {
                        base: Box::new(bv),
                        index: Box::new(index),
                    },
                    span,
                );
                let equal = self.equal(av, bv, span);
                let check = self.reject_unless(equal, span);
                let index = self.var(&i, span);
                let one = self.int(1, span);
                let next = self.binary(i.ty.clone(), BinaryOp::Add, index, one, span);
                let update = self.stmt(
                    StatementKind::Assignment {
                        target: AssignmentTarget {
                            id: i.id,
                            name: i.name,
                            root_ty: i.ty.clone(),
                            ty: i.ty,
                            projections: vec![],
                        },
                        value: next,
                    },
                    span,
                );
                body.push(self.stmt(
                    StatementKind::For {
                        initializer: Box::new(initializer),
                        condition,
                        update: Box::new(update),
                        body: vec![check],
                    },
                    span,
                ));
                true
            }
            Type::Named(type_id) => {
                let definition = self.types[type_id.0].clone();
                if let Some(variants) = definition.variants {
                    let tag = &definition.fields[0];
                    let av = self.var(&a, span);
                    let av = self.field(av, type_id, tag, span);
                    let bv = self.var(&b, span);
                    let bv = self.field(bv, type_id, tag, span);
                    let equal = self.equal(av, bv, span);
                    body.push(self.reject_unless(equal, span));
                    for (index, variant) in variants.iter().enumerate() {
                        let av = self.var(&a, span);
                        let av = self.field(av, type_id, tag, span);
                        let expected = self.int(index, span);
                        let condition =
                            self.binary(Type::Bool, BinaryOp::Equal, av, expected, span);
                        let fields: Vec<_> = definition
                            .fields
                            .iter()
                            .filter(|f| f.name.starts_with(&format!("${variant}$")))
                            .cloned()
                            .collect();
                        let mut branch = self.fields_equal(type_id, &fields, &a, &b, span);
                        let yes = self.bool(true, span);
                        branch.push(self.ret(yes, span));
                        body.push(self.stmt(
                            StatementKind::If {
                                branch: crate::ir::BranchOrigin::Condition,
                                condition,
                                then_body: branch,
                                else_body: vec![],
                            },
                            span,
                        ));
                    }
                    false
                } else {
                    body.extend(self.fields_equal(type_id, &definition.fields, &a, &b, span));
                    true
                }
            }
            _ => unreachable!(),
        };
        let result = self.bool(fallback, span);
        body.push(self.ret(result, span));
        self.functions[id.0 - self.base].body = body;
        self.expr(
            Type::Bool,
            ExprKind::Call {
                function_id: id,
                function_name: name,
                arguments: vec![left, right],
            },
            span,
        )
    }
    fn fields_equal(
        &mut self,
        type_id: TypeId,
        fields: &[FieldDefinition],
        a: &Parameter,
        b: &Parameter,
        span: Span,
    ) -> Vec<Statement> {
        let mut body = Vec::new();
        for field in fields {
            let av = self.var(a, span);
            let av = self.field(av, type_id, field, span);
            let bv = self.var(b, span);
            let bv = self.field(bv, type_id, field, span);
            let equal = self.equal(av, bv, span);
            body.push(self.reject_unless(equal, span));
        }
        body
    }
}

impl Lowerer {
    // 式の位置を変えず、既存の関数・分岐へ展開します。自由変数は不変のコピーです。
    fn expression_function(&mut self, mut expr: Expr) -> Expr {
        let span = expr.span;
        let bound = if let ExprKind::Let { binding, .. } = expr.kind {
            Some(binding)
        } else {
            None
        };
        let (parameters, captures) = self.capture_parameters(&mut expr, bound);
        let id = FunctionId(self.base + self.functions.len());
        let (prefix, lowering) = match &expr.kind {
            ExprKind::Let { .. } => ("$match_bind", LoweringKind::MatchBinding),
            ExprKind::Conditional {
                syntax: crate::source::SelectionSyntax::If,
                ..
            } => ("$if_value", LoweringKind::IfValue),
            ExprKind::Conditional { .. } => ("$match_select", LoweringKind::MatchSelect),
            _ => unreachable!(),
        };
        let name = format!("{prefix}{}", id.0);
        let body = match expr.kind {
            ExprKind::Let {
                binding,
                name,
                value,
                body,
            } => vec![
                self.stmt(
                    StatementKind::Binding {
                        borrowed: false,
                        id: binding,
                        name,
                        mutable: false,
                        ty: value.ty.clone(),
                        value: *value,
                    },
                    span,
                ),
                self.ret(*body, span),
            ],
            ExprKind::Conditional {
                condition,
                then_value,
                else_value,
                ..
            } => {
                let yes = self.ret(*then_value, span);
                let no = self.ret(*else_value, span);
                vec![self.stmt(
                    StatementKind::If {
                        branch: crate::ir::BranchOrigin::Condition,
                        condition: *condition,
                        then_body: vec![yes],
                        else_body: vec![no],
                    },
                    span,
                )]
            }
            _ => unreachable!(),
        };
        // Allocate argument nodes after the match body to keep existing origins stable.
        let arguments = self.capture_arguments(captures);
        self.functions.push(FunctionDefinition {
            is_const: false,
            external: None,
            lowering: Some(lowering),
            generic_origin: None,
            id,
            name: name.clone(),
            parameters,
            return_type: ReturnType::Value(expr.ty.clone()),
            body,
            span,
        });
        self.expr(
            expr.ty,
            ExprKind::Call {
                function_id: id,
                function_name: name,
                arguments,
            },
            span,
        )
    }
}

impl Lowerer {
    fn capture_parameters(
        &mut self,
        expr: &mut Expr,
        bound: Option<BindingId>,
    ) -> (Vec<Parameter>, Vec<Expr>) {
        // A fixed array can be both read by value and lent as a view in one expression.
        // Create the view at the original binding and pass only its descriptor.
        // Two fields of the same record can have the same element type.
        // Compare the complete read (including its path), ignoring the use site.
        let mut captures: Vec<(Parameter, Expr)> = Vec::new();
        visit_expr(expr, &mut |e| {
            let id = match e.kind {
                ExprKind::Variable { id, .. } | ExprKind::BorrowFixed { id, .. }
                    if Some(id) != bound =>
                {
                    id
                }
                _ => return,
            };
            let p = if let Some((p, _)) = captures
                .iter()
                .find(|(p, read)| p.ty == e.ty && read.kind == e.kind)
            {
                p.clone()
            } else {
                let name = if let ExprKind::BorrowFixed { path, .. } = &e.kind {
                    use std::fmt::Write;
                    let mut name = format!("$capture_view{}", id.0);
                    for field in path {
                        write!(name, "_field{}", field.field_id.0).unwrap();
                    }
                    name
                } else {
                    format!("$capture{}", id.0)
                };
                let p = self.param(&name, e.ty.clone(), e.span);
                captures.push((p.clone(), e.clone()));
                p
            };
            e.kind = ExprKind::Variable {
                id: p.id,
                name: p.name,
            };
        });
        captures.into_iter().unzip()
    }

    fn capture_arguments(&mut self, captures: Vec<Expr>) -> Vec<Expr> {
        captures
            .into_iter()
            .map(|e| self.expr(e.ty, e.kind, e.span))
            .collect()
    }
}
