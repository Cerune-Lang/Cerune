//! A binding ending in ? continues in the success arm of an ordinary match.
//! Names have already been resolved here. Only the compiler-supplied sums
//! can supply the return type, even through an import alias.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Family {
    Result,
    Option,
}

#[derive(Clone, Copy)]
pub(super) struct Target<'a> {
    family: Family,
    output: &'a AppliedType,
}

pub(super) fn target<'a>(
    ty: &'a ReturnTypeRef,
    families: &HashMap<String, Family>,
) -> Option<Target<'a>> {
    let ReturnTypeRef::Value(TypeRef {
        kind: TypeRefKind::Applied(output),
        ..
    }) = ty
    else {
        return None;
    };
    let family = *families.get(&output.name)?;
    let arity = match family {
        Family::Result => 2,
        Family::Option => 1,
    };
    (output.arguments.len() == arity).then_some(Target { family, output })
}

// A generated success arm introduces a scope. Reject duplicates in the
// original block first so that expansion cannot make shadowing legal.
pub(super) fn check_scope<'a, 'b: 'a>(
    body: &'a [Stmt],
    bound: impl Iterator<Item = &'b str>,
) -> Result<(), Diagnostic> {
    let mut names = std::collections::HashSet::<&'a str>::new();
    for n in bound.filter(|n| *n != "_") {
        names.insert(n);
    }
    for stmt in body {
        if let StmtKind::Binding { name, .. } | StmtKind::Propagate { name, .. } = &stmt.kind
            && !names.insert(name.as_str())
        {
            return Err(Diagnostic::new(
                format!("duplicate binding `{name}`"),
                stmt.span,
            ));
        }
    }
    Ok(())
}

pub(super) fn expand(body: &mut Vec<Stmt>, target: Target<'_>) {
    // Move the suffix once for each success branch. A failed branch returns
    // immediately and never evaluates a later initializer or repeats an effect.
    while let Some(i) = body
        .iter()
        .rposition(|s| matches!(s.kind, StmtKind::Propagate { .. }))
    {
        let mut tail = body.split_off(i + 1);
        let stmt = body.pop().unwrap();
        let StmtKind::Propagate {
            mutable,
            name,
            ty,
            value,
            operator,
        } = stmt.kind
        else {
            unreachable!()
        };
        let mut input = target.output.arguments.clone();
        input[0] = ty.clone();
        let name_of = |variant: &str| format!("{}::{variant}", target.output.name);
        let pattern = |field: &str, binding: &str| PatternField {
            name: field.into(),
            name_span: operator,
            binding: binding.into(),
            binding_span: operator,
        };
        let (yes, no, fields, error) = match target.family {
            Family::Option => ("Some", "None", vec![], vec![]),
            Family::Result => {
                let hidden = format!("$error_{name}");
                let field = FieldValue {
                    name: "error".into(),
                    name_span: operator,
                    value: Expr {
                        kind: ExprKind::Variable(hidden.clone()),
                        span: operator,
                    },
                    span: operator,
                    generated: false,
                };
                ("Ok", "Err", vec![pattern("error", &hidden)], vec![field])
            }
        };
        let returned = Expr {
            kind: ExprKind::Construct {
                type_name: name_of(no),
                type_name_span: operator,
                type_arguments: target.output.arguments.clone(),
                base: None,
                fields: error,
            },
            span: operator,
        };
        let fail = MatchArm {
            variant: name_of(no),
            variant_span: operator,
            type_arguments: input.clone(),
            fields,
            body: vec![Stmt {
                kind: StmtKind::Return {
                    value: Some(returned),
                },
                span: operator,
            }],
            guard: None,
            result: None,
            span: operator,
        };
        let hidden = format!("$success_{name}");
        tail.insert(
            0,
            Stmt {
                kind: StmtKind::Binding {
                    mutable,
                    name,
                    type_spec: TypeSpec::Explicit(ty),
                    value: Expr {
                        kind: ExprKind::Variable(hidden.clone()),
                        span: operator,
                    },
                },
                span: stmt.span,
            },
        );
        let success = MatchArm {
            variant: name_of(yes),
            variant_span: operator,
            type_arguments: input,
            fields: vec![pattern("value", &hidden)],
            body: tail,
            guard: None,
            result: None,
            span: operator,
        };
        body.push(Stmt {
            kind: StmtKind::Match {
                value,
                arms: vec![fail, success],
            },
            span: operator,
        });
    }
}
