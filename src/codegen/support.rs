pub(super) use crate::ir::string_usage::first_string_span;

pub(super) fn string_heap_limit(program: &crate::ir::Program) -> Option<u64> {
    program
        .function_definitions
        .iter()
        .any(|f| {
            matches!(
                f.lowering,
                Some(crate::ir::LoweringKind::OwnershipExpression)
            )
        })
        .then_some(program.string_heap_limit)
}

pub(super) fn first_flush_span(program: &crate::ir::Program) -> Option<crate::source::Span> {
    fn body(ss: &[crate::ir::Statement]) -> Option<crate::source::Span> {
        use crate::ir::StatementKind as S;
        ss.iter().find_map(|s| match &s.kind {
            S::Flush => Some(s.span),
            S::If {
                then_body,
                else_body,
                ..
            } => body(then_body).or_else(|| body(else_body)),
            S::While { body: b, .. } | S::For { body: b, .. } => body(b),
            _ => None,
        })
    }
    body(&program.statements).or_else(|| {
        program
            .function_definitions
            .iter()
            .find_map(|f| body(&f.body))
    })
}

pub(super) fn reject_arguments(
    program: &crate::ir::Program,
    backend: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    if let Some(span) = program.first_argument_span() {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} program arguments are not supported yet"),
            span,
        ));
    }
    Ok(())
}

pub(super) fn reject_files(
    program: &crate::ir::Program,
    backend: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    if let Some(span) = program.first_file_span() {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} file I/O is not supported yet"),
            span,
        ));
    }
    Ok(())
}

pub(super) fn reject_tcp(
    program: &crate::ir::Program,
    backend: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    if let Some((operation, span)) = first_tcp(program) {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} does not yet support tcp.{operation}"),
            span,
        ));
    }
    Ok(())
}

pub(super) fn first_tcp(
    program: &crate::ir::Program,
) -> Option<(&'static str, crate::source::Span)> {
    program.first_tcp_call()
}

pub(super) fn reject_process(
    program: &crate::ir::Program,
    backend: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    if let Some(span) = program.first_process_span() {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} subprocess execution is not supported yet"),
            span,
        ));
    }
    Ok(())
}

pub(super) fn reject_executor_calls(
    program: &crate::ir::Program,
    backend: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    if let Some(span) = program.first_clock_span() {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} cannot read a monotonic clock yet"),
            span,
        ));
    }
    reject_tasks_and_ffi(program, backend)
}

pub(super) fn reject_tasks_and_ffi(
    program: &crate::ir::Program,
    backend: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    if let Some(span) = program.first_task_span() {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} cannot execute asynchronous tasks yet"),
            caller_site(
                program,
                |k| matches!(k, crate::ir::ExprKind::Task { .. }),
                false,
            )
            .unwrap_or(span),
        ));
    }
    if let Some(span) = program.first_ffi_span() {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} cannot call registered C functions yet"),
            caller_site(
                program,
                |k| matches!(k, crate::ir::ExprKind::FfiCall { .. }),
                true,
            )
            .unwrap_or(span),
        ));
    }
    Ok(())
}

// Called only after a route rejects a program. Imports retain unused functions,
// so the first primitive in HIR can be e.g. send even if the user only polls.
// Follow calls within the defining file (poll -> status, ownership helpers)
// and prefer a call from the importing file. Keep the original diagnostic
// location when the module is only imported for its types.
fn caller_site(
    program: &crate::ir::Program,
    primitive: impl Fn(&crate::ir::ExprKind) -> bool,
    include_extern: bool,
) -> Option<crate::source::Span> {
    use crate::ir::{ExprKind, FunctionId, StatementKind, visit_body};

    let functions = &program.function_definitions;
    let mut callers = vec![Vec::new(); functions.len()];
    let mut affected = vec![false; functions.len()];
    let mut pending = Vec::new();
    let mut sites = Vec::new();
    for (caller, body) in functions
        .iter()
        .map(|f| (Some(f), f.body.as_slice()))
        .chain(std::iter::once((None, program.statements.as_slice())))
    {
        let mut direct = include_extern && caller.is_some_and(|f| f.external.is_some());
        let mut calls = Vec::new();
        let mut statements = Vec::new();
        visit_body(
            body,
            &mut |e| {
                direct |= primitive(&e.kind);
                if let ExprKind::Call { function_id, .. } = e.kind {
                    calls.push((function_id, e.span));
                }
            },
            &mut |s| {
                if let StatementKind::Call { function_id, .. } = s.kind {
                    statements.push((function_id, s.span));
                }
            },
        );
        if let Some(f) = caller
            && direct
        {
            pending.push(f.id);
        }
        for (id, span) in calls.into_iter().chain(statements) {
            let Some(callee) = functions.get(id.0) else {
                continue;
            };
            if include_extern && callee.external.is_some() {
                sites.push((id, span));
            } else if let Some(f) = caller
                && f.span.source_id() == callee.span.source_id()
            {
                callers[id.0].push(f.id);
            } else if callee.lowering.is_none() {
                sites.push((id, span));
            }
        }
    }
    while let Some(FunctionId(i)) = pending.pop() {
        if i < affected.len() && !std::mem::replace(&mut affected[i], true) {
            pending.extend_from_slice(&callers[i]);
        }
    }
    sites
        .into_iter()
        .filter_map(|(id, span)| affected[id.0].then_some(span))
        .min_by_key(|s| (s.source_id(), s.start()))
}
