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
            span,
        ));
    }
    if let Some(span) = program.first_ffi_span() {
        return Err(crate::diagnostic::Diagnostic::new(
            format!("{backend} cannot call registered C functions yet"),
            span,
        ));
    }
    Ok(())
}
