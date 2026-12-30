//! Match the temporaries, branches and updates generated before a numeric conversion.
use super::*;
use crate::runtime::FailureCode;
use crate::types::{ConversionMode, NumericType};
use aggregates::PrecisionChecks;
use std::collections::VecDeque;

fn branch(
    statement: &Statement,
    span: Span,
) -> Result<(&Expr, &[Statement], &[Statement]), &'static str> {
    if let S::If {
        branch: BranchOrigin::Check,
        condition,
        then_body,
        else_body,
    } = &statement.kind
        && statement.span == span
        && condition.span == span
    {
        return Ok((condition, then_body, else_body));
    }
    Err("invalid conversion check branch")
}

fn scratch<'a>(
    statement: &'a Statement,
    expected: &str,
    span: Span,
) -> Result<(BindingId, &'a Expr), &'static str> {
    if let S::Binding {
        id,
        name,
        mutable: true,
        borrowed: false,
        value,
        ..
    } = &statement.kind
        && name == expected
        && statement.span == span
    {
        return Ok((*id, value));
    }
    Err("invalid conversion temporary")
}

fn update(statement: &Statement, id: BindingId, expected: &mut Expr) -> Check {
    if let S::Assignment { target, value } = &statement.kind
        && target.id == id
        && target.projections.is_empty()
        && statement.span == expected.span
    {
        return same_expression(value, expected);
    }
    Err("invalid conversion temporary update")
}

pub(super) fn check(
    site: &Expr,
    input: &Parameter,
    to: NumericType,
    mode: ConversionMode,
    capture: Option<BindingId>,
    guards: &mut VecDeque<&Statement>,
) -> Check {
    // A function shared with ordinary calls wraps all checks in one if.
    let mut wrapped = if let Some(id) = capture {
        let group = guards.pop_front().ok_or("missing float conversion mode")?;
        let (condition, body, []) = branch(group, site.span)? else {
            return Err("invalid float conversion mode");
        };
        if read(condition) != Some(id) {
            return Err("invalid float conversion mode");
        }
        Some(body.iter())
    } else {
        None
    };
    let mut next = || {
        match &mut wrapped {
            Some(steps) => steps.next(),
            None => guards.pop_front(),
        }
        .ok_or("missing numeric conversion check")
    };
    if let NumericType::Integer(ty) = to {
        for (mut condition, code) in aggregates::float_integer_checks(input, ty, mode, site.span) {
            guard(next()?, None, &mut condition, code, site)?;
        }
    } else {
        precision(site, input, to, next)?;
    }
    if wrapped.is_some_and(|steps| !steps.as_slice().is_empty()) {
        return Err("unused numeric conversion check");
    }
    Ok(())
}

fn precision<'a>(
    site: &Expr,
    input: &Parameter,
    to: NumericType,
    mut next: impl FnMut() -> Result<&'a Statement, &'static str>,
) -> Check {
    let first = next()?;
    let span = site.span;
    let checks =
        |id| aggregates::precision_checks(input, to, id, span).ok_or("unexpected precision check");
    if input.ty == Type::F32 {
        let PrecisionChecks::Widen { mut nan } = checks(BindingId(0))? else {
            return Err("invalid widening conversion");
        };
        return guard(first, None, &mut nan, FailureCode::ConversionNaN, site);
    }
    let second = next()?;
    if matches!(input.ty, Type::Integer(_)) {
        let (id, initial) = scratch(first, "$significand", span)?;
        let S::While { condition, body } = &second.kind else {
            return Err("missing significand loop");
        };
        let [test, assign] = body.as_slice() else {
            return Err("invalid significand loop");
        };
        let PrecisionChecks::Integer {
            mut original,
            mut large,
            mut odd,
            mut half,
        } = checks(id)?
        else {
            return Err("invalid integer precision check");
        };
        if second.span != span {
            return Err("invalid significand loop origin");
        }
        same_expression(initial, &mut original)?;
        same_expression(condition, &mut large)?;
        guard(test, None, &mut odd, FailureCode::ConversionInexact, site)?;
        return update(assign, id, &mut half);
    }

    // NaN stops first. Only finite values need range and precision checks.
    let (nonfinite, [], [range, bind, adjust, exact]) = branch(second, span)? else {
        return Err("invalid finite conversion checks");
    };
    let (id, initial) = scratch(bind, "$bias", span)?;
    let (tiny, [assign], []) = branch(adjust, span)? else {
        return Err("invalid subnormal conversion check");
    };
    let PrecisionChecks::Narrow {
        mut nan,
        mut infinite,
        mut outside,
        mut scaled,
        mut subnormal,
        mut fixed,
        mut inexact,
    } = checks(id)?
    else {
        return Err("invalid narrowing conversion");
    };
    guard(first, None, &mut nan, FailureCode::ConversionNaN, site)?;
    same_expression(nonfinite, &mut infinite)?;
    guard(
        range,
        None,
        &mut outside,
        FailureCode::ConversionOutOfRange,
        site,
    )?;
    same_expression(initial, &mut scaled)?;
    same_expression(tiny, &mut subnormal)?;
    update(assign, id, &mut fixed)?;
    guard(
        exact,
        None,
        &mut inexact,
        FailureCode::ConversionInexact,
        site,
    )
}
