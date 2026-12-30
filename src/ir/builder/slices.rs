use super::*;
use crate::source::Span;

fn integer_type() -> Type {
    Type::Integer(IntegerType::I64)
}

pub(super) fn window_type() -> Type {
    Type::Array {
        element: Box::new(integer_type()),
        length: 2,
    }
}

impl Builder<'_> {
    pub(super) fn slice_parameter(&self, name: &str, ty: Type, span: Span) -> Parameter {
        Parameter {
            id: self.allocate_binding_id(),
            borrow: None,
            name: name.into(),
            ty,
            span,
        }
    }

    fn slice_expr(&self, ty: Type, kind: ExprKind, span: Span) -> Expr {
        Expr {
            id: self.allocate_node_id(),
            ty,
            kind,
            span,
        }
    }

    fn read_parameter(&self, p: &Parameter, span: Span) -> Expr {
        self.slice_expr(
            p.ty.clone(),
            ExprKind::Variable {
                id: p.id,
                name: p.name.clone(),
            },
            span,
        )
    }

    pub(super) fn window_for(&self, expr: &Expr) -> Option<&Parameter> {
        match &expr.kind {
            ExprKind::Variable { id, .. } => self.slice_windows.get(id),
            _ => None,
        }
    }

    fn endpoint(&self, window: &Parameter, which: i128, span: Span) -> Expr {
        self.slice_expr(
            integer_type(),
            ExprKind::Index {
                base: Box::new(self.read_parameter(window, span)),
                index: Box::new(self.slice_expr(integer_type(), ExprKind::Integer(which), span)),
            },
            span,
        )
    }

    fn offset(&self, left: Expr, op: BinaryOp, right: Expr, span: Span) -> Expr {
        self.slice_expr(
            integer_type(),
            ExprKind::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            },
            span,
        )
    }

    pub(super) fn window_bounds(&self, window: &Parameter, span: Span) -> (Box<Expr>, Box<Expr>) {
        (
            Box::new(self.endpoint(window, 0, span)),
            Box::new(self.endpoint(window, 1, span)),
        )
    }

    // std:string passes a named binding. Its checked window already holds absolute indices.
    pub(super) fn byte_range(&self, bytes: &Expr, span: Span) -> (Expr, Expr) {
        if let Some(window) = self.window_for(bytes) {
            return (
                self.endpoint(window, 0, span),
                self.endpoint(window, 1, span),
            );
        }
        let binding = self.slice_expr(bytes.ty.clone(), bytes.kind.clone(), bytes.span);
        let start = self.slice_expr(integer_type(), ExprKind::Integer(0), span);
        let end = self.slice_expr(
            integer_type(),
            ExprKind::ArrayLength {
                value: Box::new(binding),
            },
            span,
        );
        (start, end)
    }

    pub(super) fn window_length(&self, window: &Parameter, span: Span) -> Expr {
        self.offset(
            self.endpoint(window, 1, span),
            BinaryOp::Subtract,
            self.endpoint(window, 0, span),
            span,
        )
    }

    fn slice_call(
        &self,
        operation: &str,
        parameters: Vec<Parameter>,
        arguments: Vec<Expr>,
        check: Option<StatementKind>,
        result: Expr,
        span: Span,
    ) -> Expr {
        let mut helpers = self.slice_helpers.borrow_mut();
        let id = FunctionId(self.model.function_definitions.len() + helpers.len());
        let name = format!("$slice_{operation}_{}", id.0);
        let mut body = Vec::new();
        if let Some(kind) = check {
            body.push(Statement {
                id: self.allocate_node_id(),
                kind,
                span,
            });
        }
        let ty = result.ty.clone();
        body.push(Statement {
            id: self.allocate_node_id(),
            kind: StatementKind::Return {
                value: Some(result),
            },
            span,
        });
        helpers.push(FunctionDefinition {
            is_const: false,
            external: None,
            lowering: Some(super::super::LoweringKind::SliceView),
            generic_origin: None,
            id,
            name: name.clone(),
            parameters,
            return_type: ReturnType::Value(ty.clone()),
            body,
            span,
        });
        self.slice_expr(
            ty,
            ExprKind::Call {
                function_id: id,
                function_name: name,
                arguments,
            },
            span,
        )
    }

    // The two bounds are evaluated as arguments before this helper checks them together.
    fn subwindow(&self, parent: Expr, first: Expr, end: Expr, span: Span) -> Expr {
        let window = self.slice_parameter("$window", window_type(), span);
        let lo = self.slice_parameter("$first", integer_type(), span);
        let hi = self.slice_parameter("$end", integer_type(), span);
        let absolute = |p: &Parameter| {
            self.offset(
                self.endpoint(&window, 0, span),
                BinaryOp::Add,
                self.read_parameter(p, span),
                span,
            )
        };
        let result = self.slice_expr(
            window_type(),
            ExprKind::Array(vec![absolute(&lo), absolute(&hi)]),
            span,
        );
        let check = StatementKind::ArrayRangeCheck {
            length: self.window_length(&window, span),
            start: self.read_parameter(&lo, span),
            end: self.read_parameter(&hi, span),
        };
        self.slice_call(
            "range",
            vec![window, lo, hi],
            vec![parent, first, end],
            Some(check),
            result,
            span,
        )
    }

    pub(super) fn borrow_window(
        &self,
        backing: &Expr,
        bounds: Option<&[ast::Expr; 2]>,
        span: Span,
        bindings: &dyn BindingLookup,
    ) -> Result<Expr, Diagnostic> {
        let parent = match self.window_for(backing) {
            Some(window) => self.read_parameter(window, span),
            None => {
                let zero = self.slice_expr(integer_type(), ExprKind::Integer(0), span);
                let length = match &backing.ty {
                    Type::Array { length, .. } => {
                        self.slice_expr(integer_type(), ExprKind::Integer(*length as i128), span)
                    }
                    _ if backing.indexed_path() => self.slice_expr(
                        integer_type(),
                        ExprKind::BorrowedLength { source: backing.id },
                        span,
                    ),
                    _ => {
                        // A field path also contains nodes for its parent bindings.
                        let mut source = backing.clone();
                        let mut node = &mut source;
                        loop {
                            node.id = self.allocate_node_id();
                            let ExprKind::FieldAccess { base, .. } = &mut node.kind else {
                                break;
                            };
                            node = base;
                        }
                        self.slice_expr(
                            integer_type(),
                            ExprKind::ArrayLength {
                                value: Box::new(source),
                            },
                            span,
                        )
                    }
                };
                self.slice_expr(window_type(), ExprKind::Array(vec![zero, length]), span)
            }
        };
        if let Some([first, end]) = bounds {
            let first = self.build_bound(first, bindings)?;
            let end = self.build_bound(end, bindings)?;
            Ok(self.subwindow(parent, first, end, span))
        } else {
            Ok(parent)
        }
    }

    fn build_bound(
        &self,
        bound: &ast::Expr,
        bindings: &dyn BindingLookup,
    ) -> Result<Expr, Diagnostic> {
        self.build_expr(
            bound,
            Some(semantic::Type::Integer(IntegerType::I64)),
            bindings,
        )
    }

    pub(super) fn slice_index(&self, parent: &Parameter, index: Expr, span: Span) -> Expr {
        let window = self.slice_parameter("$window", window_type(), span);
        let subscript = self.slice_parameter("$index", integer_type(), span);
        let check = StatementKind::ArrayIndexCheck {
            length: self.window_length(&window, span),
            index: self.read_parameter(&subscript, span),
        };
        let absolute = self.offset(
            self.endpoint(&window, 0, span),
            BinaryOp::Add,
            self.read_parameter(&subscript, span),
            span,
        );
        self.slice_call(
            "index",
            vec![window, subscript],
            vec![self.read_parameter(parent, span), index],
            Some(check),
            absolute,
            span,
        )
    }

    pub(super) fn build_slice_copy(
        &self,
        arguments: &[ast::Expr],
        span: Span,
        bindings: &dyn BindingLookup,
    ) -> Result<ExprKind, Diagnostic> {
        let source = self.build_expr(&arguments[0], None, bindings)?;
        let bounds = match &arguments[1..] {
            [first, end] => Some((
                Box::new(self.build_bound(first, bindings)?),
                Box::new(self.build_bound(end, bindings)?),
            )),
            [] => None,
            _ => unreachable!("validated array copy argument count"),
        };
        let Some(parent) = self.window_for(&source) else {
            return Ok(ExprKind::ArrayCopy {
                value: Box::new(source),
                range: bounds,
            });
        };
        let mut selected = self.read_parameter(parent, span);
        if let Some((first, end)) = bounds {
            selected = self.subwindow(selected, *first, *end, span);
        }
        let backing = self.slice_parameter("$backing", source.ty.clone(), span);
        let window = self.slice_parameter("$window", window_type(), span);
        let copy = self.slice_expr(
            source.ty.clone(),
            ExprKind::ArrayCopy {
                value: Box::new(self.read_parameter(&backing, span)),
                range: Some(self.window_bounds(&window, span)),
            },
            span,
        );
        Ok(self
            .slice_call(
                "copy",
                vec![backing, window],
                vec![source, selected],
                None,
                copy,
                span,
            )
            .kind)
    }
}
