//! A single candidate needs no tag branch. Check both forms of the generated
//! call before trusting its argument order or treating it as a helper.
use super::*;
use crate::ir::LoweringKind;

type Check<T = ()> = Result<T, &'static str>;

fn generated_at(f: &FunctionDefinition, site: Span) -> bool {
    let mut expressions_match = true;
    crate::ir::visit_body(
        &f.body,
        &mut |e| expressions_match &= e.span == site,
        &mut |_| {},
    );
    !f.is_const
        && site.start() < site.end()
        && f.span == site
        && f.parameters
            .iter()
            .all(|p| p.borrow.is_none() && p.span == site)
        && f.body.iter().all(|s| s.span == site)
        && expressions_match
}

fn binding<'a>(s: &'a Statement, prefix: &str, read: bool) -> Check<(BindingId, &'a Expr)> {
    let StatementKind::Binding {
        id,
        mutable: false,
        borrowed,
        name,
        value,
        ..
    } = &s.kind
    else {
        return Err("expected immutable dispatch temporary");
    };
    let suffix = name
        .strip_prefix(prefix)
        .ok_or("unexpected dispatch temporary")?;
    if *borrowed != read
        || !suffix
            .parse::<usize>()
            .is_ok_and(|n| n.to_string() == suffix)
    {
        return Err("invalid dispatch temporary");
    }
    Ok((*id, value))
}

fn reads(e: &Expr, id: BindingId) -> bool {
    matches!(e.kind, ExprKind::Variable { id: source, .. } if source == id)
}

fn returned(s: &Statement) -> Check<&Expr> {
    match &s.kind {
        StatementKind::Return { value: Some(value) } => Ok(value),
        _ => Err("missing dispatch return"),
    }
}

fn ownership_helper(f: &FunctionDefinition, span: Span) -> bool {
    f.lowering == Some(LoweringKind::OwnershipExpression)
        && f.name == format!("$ownership{}", f.id.0)
        && generated_at(f, span)
}

fn stored_result(body: &[Statement]) -> Check<&Expr> {
    let [bound, ret] = body else {
        return Err("invalid dispatch result body");
    };
    let (id, value) = binding(bound, "$owned", false)?;
    if !reads(returned(ret)?, id) {
        return Err("wrong dispatch result");
    }
    Ok(value)
}

// The ownership pass wraps the tag read in a helper. It may only forward
// its own argument through one borrowed read and one immutable copy.
fn tag_copy(helper: &FunctionDefinition, tag: &Parameter) -> Check {
    let [p] = helper.parameters.as_slice() else {
        return Err("invalid dispatch tag parameter");
    };
    let [borrow, copy, ret] = helper.body.as_slice() else {
        return Err("invalid dispatch tag body");
    };
    let (read_id, source) = binding(borrow, "$read", true)?;
    let (copy_id, value) = binding(copy, "$owned", false)?;
    if !ownership_helper(helper, tag.span)
        || p.name != format!("$owned{}", p.id.0)
        || p.ty != tag.ty
        || !reads(source, p.id)
        || !reads(value, read_id)
        || !reads(returned(ret)?, copy_id)
    {
        return Err("invalid dispatch tag copy");
    }
    Ok(())
}

fn zero_arg_call<'a>(
    call: &Expr,
    dispatch: &FunctionDefinition,
    functions: &'a [FunctionDefinition],
) -> Check<&'a Expr> {
    let ExprKind::Call {
        function_id,
        arguments,
        ..
    } = &call.kind
    else {
        return Err("missing zero-argument dispatch helper");
    };
    let helper = functions
        .get(function_id.0)
        .ok_or("unknown dispatch helper")?;
    if !arguments.is_empty()
        || !helper.parameters.is_empty()
        || !ownership_helper(helper, dispatch.span)
        || helper.return_type != dispatch.return_type
    {
        return Err("invalid zero-argument dispatch helper");
    }
    stored_result(&helper.body)
}

pub(super) fn check(
    f: &FunctionDefinition,
    functions: &[FunctionDefinition],
    records: &[records::Record],
    ownership_expanded: bool,
) -> Check {
    let Some((tag, inputs)) = f.parameters.split_first() else {
        return Err("missing function tag");
    };
    let ReturnType::Value(result) = &f.return_type else {
        return Err("dispatch must return a value");
    };
    if !generated_at(f, f.span)
        || f.parameters
            .iter()
            .enumerate()
            .any(|(i, p)| p.name != format!("$arg_{i}"))
    {
        return Err("invalid dispatch declaration");
    }

    let resolve = |id: FunctionId| functions.get(id.0).ok_or("unknown dispatch function");
    let (first, tail) = f.body.split_first().ok_or("empty dispatch")?;
    let (_, init) = binding(first, "$match", false)?;
    let call = match (&init.kind, tail) {
        (ExprKind::Variable { id, .. }, [ret]) if !ownership_expanded && *id == tag.id => {
            returned(ret)?
        }
        (
            ExprKind::Call {
                function_id,
                arguments,
                ..
            },
            body,
        ) if matches!(arguments.as_slice(), [arg] if reads(arg, tag.id)) => {
            tag_copy(resolve(*function_id)?, tag)?;
            let call = stored_result(body)?;
            // With no arguments to transfer, prepare_transfer wraps the call
            // in a second ownership helper at the same invoke site.
            if inputs.is_empty() {
                zero_arg_call(call, f, functions)?
            } else {
                call
            }
        }
        _ => return Err("invalid dispatch body"),
    };
    let ExprKind::Call {
        function_id,
        arguments,
        ..
    } = &call.kind
    else {
        return Err("expected a call to the named function");
    };
    // Decoder::call checks the ID and types. Require the original parameter
    // bindings in order, even when several arguments have the same type.
    let target = resolve(*function_id)?;
    if target.lowering.is_some()
        || target.name.starts_with('$')
        || target.name == "main"
        || target.return_type != f.return_type
        || target.parameters.len() != inputs.len()
        || arguments.len() != inputs.len()
        || target
            .parameters
            .iter()
            .zip(inputs)
            .any(|(p, input)| p.borrow.is_some() || p.ty != input.ty)
        || arguments.iter().zip(inputs).any(|(a, p)| !reads(a, p.id))
    {
        return Err("invalid dispatch target or argument order");
    }
    let params = f
        .parameters
        .iter()
        .map(|p| ValueType::from_ir(&p.ty))
        .collect::<Check<Vec<_>>>()?;
    owners::check_dispatch(
        &params,
        Some(ValueType::from_ir(result)?),
        records,
        &target.name,
    )
}
