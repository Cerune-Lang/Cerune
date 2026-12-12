//! 配列のコピーまたは読み取り用の束縛を作り、添字付きの for に展開します。
use crate::{ast::*, source::Span};

pub(crate) struct Expansion {
    pub setup: Vec<Stmt>,
    pub range_check: Option<[Expr; 3]>,
    pub iteration: Stmt,
}

pub(crate) fn expand(statement: &Stmt) -> Expansion {
    let StmtKind::ForEach {
        index,
        element,
        mode,
        value,
        body,
        header_span,
    } = &statement.kind
    else {
        unreachable!("only array iteration is expanded here")
    };
    let span = *header_span;
    // ソースから書けない名前で、別ファイルや入れ子の束縛と衝突させません。
    let suffix = format!("{}_{}", span.source_id().index(), span.start());
    let capture_name = match mode {
        IterationMode::Snapshot => format!("$for_in_snapshot_{suffix}"),
        _ => format!("$for_in_borrow_{suffix}"),
    };
    let cursor = format!("$for_in_cursor_{suffix}");
    let count = format!("$for_in_length_{suffix}");
    let capture = Stmt {
        kind: StmtKind::Binding {
            mutable: false,
            name: capture_name.clone(),
            type_spec: TypeSpec::Infer,
            value: *value.clone(),
        },
        span: value.span,
    };
    let mut setup = vec![capture];
    let length = Expr {
        kind: ExprKind::Call {
            name: "array_len".into(),
            name_span: span,
            arguments: vec![variable(&capture_name, span)],
        },
        span,
    };
    setup.push(bound(&count, length, span));
    let (start, end, range_check) = if let IterationMode::BorrowRange(bounds) = mode {
        let first = format!("$for_in_start_{suffix}");
        let last = format!("$for_in_end_{suffix}");
        setup.push(bound(&first, bounds[0].clone(), bounds[0].span));
        setup.push(bound(&last, bounds[1].clone(), bounds[1].span));
        let start = variable(&first, span);
        let end = variable(&last, span);
        (
            start.clone(),
            end.clone(),
            Some([variable(&count, span), start, end]),
        )
    } else {
        (integer(0, span), variable(&count, span), None)
    };
    let initializer = Stmt {
        kind: StmtKind::Binding {
            mutable: true,
            name: cursor.clone(),
            type_spec: TypeSpec::Infer,
            value: start.clone(),
        },
        span,
    };
    let condition = Expr {
        kind: ExprKind::Binary {
            op: BinaryOp::Less,
            left: Box::new(variable(&cursor, span)),
            right: Box::new(end),
        },
        span,
    };
    let update = Stmt {
        kind: StmtKind::Assignment {
            target: AssignmentTarget {
                name: cursor.clone(),
                name_span: span,
                projections: vec![],
                span,
            },
            value: Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(variable(&cursor, span)),
                    right: Box::new(integer(1, span)),
                },
                span,
            },
        },
        span,
    };
    let mut iteration_body = Vec::new();
    if let Some(index) = index {
        let absolute = variable(&cursor, index.span);
        let relative = if range_check.is_some() {
            Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::Subtract,
                    left: Box::new(absolute),
                    right: Box::new(start),
                },
                span: index.span,
            }
        } else {
            absolute
        };
        iteration_body.push(binding(index, relative));
    }
    iteration_body.push(binding(
        element,
        Expr {
            kind: ExprKind::Index {
                base: Box::new(variable(&capture_name, element.span)),
                index: Box::new(variable(&cursor, element.span)),
            },
            span: element.span,
        },
    ));
    iteration_body.extend(body.clone());
    Expansion {
        setup,
        range_check,
        iteration: Stmt {
            kind: StmtKind::For {
                initializer: Box::new(initializer),
                condition,
                update: Box::new(update),
                body: iteration_body,
            },
            span: statement.span,
        },
    }
}

fn bound(name: &str, value: Expr, span: Span) -> Stmt {
    Stmt {
        kind: StmtKind::Binding {
            mutable: false,
            name: name.into(),
            type_spec: TypeSpec::Explicit(TypeRef {
                kind: TypeRefKind::Named("i64".into()),
                span,
            }),
            value,
        },
        span,
    }
}

fn binding(header: &IterationBinding, value: Expr) -> Stmt {
    Stmt {
        kind: StmtKind::Binding {
            mutable: header.mutable,
            name: header.name.clone(),
            type_spec: header.type_spec.clone(),
            value,
        },
        span: header.span,
    }
}
fn variable(name: &str, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Variable(name.into()),
        span,
    }
}
fn integer(value: usize, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Integer(IntegerLiteral::decimal(value.to_string())),
        span,
    }
}
