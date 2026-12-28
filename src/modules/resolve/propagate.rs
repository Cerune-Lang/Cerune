//! Resolve each typed ? into a single evaluation and a failure branch.
//! The following statements stay in their original scope.
use super::*;
use crate::sums::{match_binding, payload_access, tag_equals};

#[derive(Clone, Copy)]
pub(super) enum Family {
    Option,
    Result,
}

impl Family {
    fn variants(self) -> (&'static str, &'static str) {
        match self {
            Self::Option => ("Some", "None"),
            Self::Result => ("Ok", "Err"),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Target<'a> {
    family: Family,
    output: &'a AppliedType,
    failure_tag: usize,
}

pub(super) fn target<'a>(
    ty: &'a ReturnTypeRef,
    families: &HashMap<String, (Family, &[VariantDefinition])>,
) -> Option<Target<'a>> {
    let ReturnTypeRef::Value(TypeRef {
        kind: TypeRefKind::Applied(output),
        ..
    }) = ty
    else {
        return None;
    };
    let &(family, variants) = families.get(&output.name)?;
    let arity = match family {
        Family::Result => 2,
        Family::Option => 1,
    };
    let (_, failure) = family.variants();
    let failure_tag = variants.iter().position(|v| v.name == failure)?;
    (output.arguments.len() == arity).then_some(Target {
        family,
        output,
        failure_tag,
    })
}

pub(super) fn expand(body: &mut Vec<Stmt>, target: Target<'_>) {
    if !body.iter().any(|s| {
        matches!(
            s.kind,
            StmtKind::Propagate { .. }
                | StmtKind::TupleBinding {
                    operator: Some(_),
                    ..
                }
        )
    }) {
        return;
    }
    let (success, failure) = target.family.variants();
    for (index, stmt) in std::mem::take(body).into_iter().enumerate() {
        let (mutable, name, pattern, ty, value, operator) = match stmt.kind {
            StmtKind::Propagate {
                mutable,
                name,
                ty,
                value,
                operator,
            } => (mutable, name, None, ty, value, operator),
            StmtKind::TupleBinding {
                mutable,
                pattern,
                operator: Some(operator),
                type_spec: TypeSpec::Explicit(ty),
                value,
            } => {
                // Keep temporary names stable when formatting moves the operator.
                // The operator span still identifies each branch in the source.
                let name = format!("$tuple_{index}");
                (mutable, name, Some(pattern), ty, value, operator)
            }
            _ => {
                body.push(stmt);
                continue;
            }
        };
        let capture = format!("$match_{name}");
        let mut input = target.output.clone();
        input.arguments[0] = ty.clone();
        let input_ty = TypeRef {
            kind: TypeRefKind::Applied(Box::new(input)),
            span: operator,
        };
        body.push(match_binding(capture.clone(), input_ty, value));

        let mut failed = Vec::new();
        let mut fields = Vec::new();
        if let Family::Result = target.family {
            let error = format!("$error_{name}");
            failed.push(match_binding(
                error.clone(),
                target.output.arguments[1].clone(),
                payload_access(&capture, failure, "error", operator),
            ));
            fields.push(FieldValue {
                name: "error".into(),
                name_span: operator,
                value: Expr {
                    kind: ExprKind::Variable(error),
                    span: operator,
                },
                span: operator,
                generated: false,
            });
        }
        let returned = Expr {
            kind: ExprKind::Construct {
                type_name: format!("{}::{failure}", target.output.name),
                type_name_span: operator,
                type_arguments: target.output.arguments.clone(),
                base: None,
                fields,
            },
            span: operator,
        };
        failed.push(Stmt {
            kind: StmtKind::Return {
                value: Some(returned),
            },
            span: operator,
        });
        body.push(Stmt {
            kind: StmtKind::If {
                condition: tag_equals(&capture, target.failure_tag, operator),
                then_body: failed,
                else_body: vec![],
            },
            span: operator,
        });

        // Keep both the immutable pattern value and the user's (possibly
        // mutable) copy alive to block exit, as in the explicit match.
        let hidden = format!("$success_{name}");
        body.push(match_binding(
            hidden.clone(),
            ty.clone(),
            payload_access(&capture, success, "value", operator),
        ));
        let value = Expr {
            kind: ExprKind::Variable(hidden),
            span: operator,
        };
        let type_spec = TypeSpec::Explicit(ty);
        let kind = match pattern {
            Some(pattern) => StmtKind::TupleBinding {
                mutable,
                pattern,
                operator: None,
                type_spec,
                value,
            },
            None => StmtKind::Binding {
                mutable,
                name,
                type_spec,
                value,
            },
        };
        body.push(Stmt {
            kind,
            span: stmt.span,
        });
    }
}
