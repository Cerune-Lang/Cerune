use super::ir::{Instruction, Module, Origin};
use crate::{
    diagnostic::Diagnostic,
    ir::{Type, TypeId},
    mir::TypeDefinition,
    types::IntegerType,
};

/// Follow the declared field IDs before allowing the machine emitter to use their slots.
pub(super) fn validate(
    types: &[TypeDefinition],
    request: TypeId,
    outcome: TypeId,
) -> Result<(), &'static str> {
    let field = |id: TypeId, name: &str| {
        types
            .get(id.0)
            .and_then(|d| d.fields.iter().find(|(_, n, _)| n == name))
            .map(|(_, _, t)| t)
            .ok_or("missing database field")
    };
    let named = |t: &Type| match t {
        Type::Named(id) => Ok(*id),
        _ => Err("database field requires a named type"),
    };
    let elements = |id, name| match field(id, name)? {
        Type::DynamicArray { element } => named(element),
        _ => Err("database field requires an array of records"),
    };
    let product = |id: TypeId, n| {
        types
            .get(id.0)
            .filter(|d| d.variants.is_none() && d.fields.len() == n)
            .map(|_| ())
            .ok_or("invalid database record fields")
    };
    let integer = Type::Integer(IntegerType::I64);
    let variant = |id: TypeId, variants: &[&str], fields| {
        let d = types.get(id.0).ok_or("missing database enum")?;
        if !d.variants.as_ref().is_some_and(|tags| tags == variants)
            || d.fields.len() != fields
            || field(id, "$tag")? != &integer
        {
            return Err("invalid database enum tags or fields");
        }
        Ok(())
    };
    let scalar = |id, name, ty: &Type| {
        if field(id, name)? == ty {
            Ok(())
        } else {
            Err("invalid database field type")
        }
    };

    product(request, 2)?;
    variant(
        named(field(request, "finish")?)?,
        &["Commit", "Rollback"],
        1,
    )?;
    let statement = elements(request, "statements")?;
    product(statement, 2)?;
    scalar(statement, "sql", &Type::String)?;
    let value = elements(statement, "parameters")?;
    variant(value, &["Null", "Integer", "Real", "Text", "Blob"], 5)?;
    scalar(value, "$Integer$value", &integer)?;
    scalar(value, "$Real$value", &Type::F64)?;
    scalar(value, "$Text$value", &Type::String)?;
    scalar(
        value,
        "$Blob$value",
        &Type::DynamicArray {
            element: Box::new(Type::Integer(IntegerType::U8)),
        },
    )?;

    product(outcome, 4)?;
    variant(
        named(field(outcome, "transaction")?)?,
        &["NotStarted", "Committed", "RolledBack", "Unknown"],
        1,
    )?;
    let result = elements(outcome, "results")?;
    product(result, 1)?;
    let row = elements(result, "rows")?;
    product(row, 1)?;
    if elements(row, "cells")? != value {
        return Err("database result cells must use the parameter value type");
    }
    let failure = named(field(outcome, "failure")?)?;
    scalar(outcome, "rollback_failure", &Type::Named(failure))?;
    product(failure, 6)?;
    scalar(failure, "present", &Type::Bool)?;
    for name in ["phase", "reason", "denied"] {
        scalar(failure, name, &Type::String)?;
    }
    for name in ["statement_index", "sqlite_code"] {
        scalar(failure, name, &integer)?;
    }
    Ok(())
}

pub(super) fn check_machine_support(module: &Module) -> Result<(), Diagnostic> {
    for (code, origins) in module
        .functions
        .iter()
        .map(|f| (&f.instructions, &f.origins))
        .chain([(&module.instructions, &module.origins)])
    {
        if let Some(index) = code
            .iter()
            .position(|i| matches!(i, Instruction::DatabaseRun { .. }))
        {
            let Origin::Source { span, .. } = origins[index] else {
                unreachable!("validated database source origin")
            };
            return Err(Diagnostic::new(
                "native machine code does not yet support db.run",
                span,
            ));
        }
    }
    Ok(())
}
