//! 明示指定または値引数から決めた型と配列長で、通常の関数を生成します。
use crate::{
    ast::*,
    diagnostic::Diagnostic,
    source::{SourceKind, SourceMap, Span},
    types::IntegerType,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};

mod callable;
pub(crate) use callable::{
    CallableMode, Input as CallableInput, check_callable_value, check_slice_element, dispatch_name,
    has_borrowed_inputs, signature_name,
};
mod infer;
mod tuples;
mod types;

#[derive(Debug, Clone, Default)]
pub(crate) struct Applications {
    pub(crate) types: HashMap<String, (String, Vec<TypeRef>)>,
    pub(crate) functions: HashMap<String, callable::Signature>,
    // Diagnostics use the declaring module. Specialization keys keep the resolved name.
    pub(crate) standard_types: HashMap<String, String>,
}

// The same specialized type can occur many times inside another type.
// Bound expansion so a diagnostic on nested pairs stays readable.
pub(crate) fn display_name(applications: &Applications, name: &str, at: Span) -> String {
    fn expand(env: &Applications, name: &str, local: &str, remaining: &mut usize) -> String {
        if let Some(sig) = env.functions.get(name) {
            let count = sig.inputs.len() + 1;
            if count > *remaining {
                return "…".into();
            }
            *remaining -= count;
            return sig.render(|n| expand(env, n, local, remaining));
        }
        let Some((template, args)) = env.types.get(name) else {
            if let Some(display) = env.standard_types.get(name) {
                return display.clone();
            }
            return name.strip_prefix(local).unwrap_or(name).to_owned();
        };
        if args.len() > *remaining {
            return "…".into();
        }
        *remaining -= args.len();
        applied_spelling(template, args, &mut |n| expand(env, n, local, remaining))
    }
    let local = if at.source_id() == crate::source::SourceId::ANONYMOUS {
        String::new()
    } else {
        crate::modules::qualified_name(at.source_id(), "")
    };
    expand(applications, name, &local, &mut 64)
}

pub(crate) struct Lowered {
    pub type_origins: Vec<(String, GenericOrigin)>,
    pub program: Program,
    pub origins: Vec<(String, GenericOrigin)>,
    pub types: Vec<TypeRef>,
    pub array_length_uses: Vec<crate::array_lengths::LengthUse>,
}
impl Lowered {
    pub fn context(&self, error: Diagnostic) -> Diagnostic {
        self.context_for(error, None)
    }

    // All specializations share the template's source range. When checking a
    // body, identify the one that failed by its concrete function name.
    pub(crate) fn context_for(&self, error: Diagnostic, function: Option<&str>) -> Diagnostic {
        let Some(span) = error.primary_span() else {
            return error;
        };
        let notes: Vec<_> = self
            .origins
            .iter()
            .filter(|(name, _)| function.is_none_or(|f| name == f))
            .map(|(_, origin)| {
                let action = if origin.calls[0].function_value {
                    "taken as a function value"
                } else {
                    "called"
                };
                (action, origin)
            })
            .chain(self.type_origins.iter().map(|(_, origin)| ("used", origin)))
            .filter(|(_, o)| {
                o.definition.source_id() == span.source_id()
                    && o.definition.start() <= span.start()
                    && span.end() <= o.definition.end()
            })
            .map(|(action, o)| {
                let call = o.calls[0].span;
                format!(
                    "{}::<{}> {action} at source={} bytes={}..{}",
                    o.template,
                    o.arguments.join(", "),
                    call.source_id().index(),
                    call.start(),
                    call.end()
                )
            })
            .collect();
        if notes.is_empty() {
            error
        } else {
            Diagnostic::new(
                format!(
                    "{}; generic instantiations: {}",
                    error.message(),
                    notes.join("; ")
                ),
                span,
            )
        }
    }
    pub fn validate_arguments(
        &self,
        model: &crate::semantic::SemanticModel,
    ) -> Result<(), Diagnostic> {
        for ty in &self.types {
            model.resolve_type_ref(ty)?;
        }
        Ok(())
    }
}
// Validate the protected syntax during ordinary semantic checks, before an emitter is selected.
fn check_protected_expression(expr: &Expr) -> Result<(), Diagnostic> {
    match &expr.kind {
        ExprKind::Boolean(_)
        | ExprKind::String(_)
        | ExprKind::Integer(_)
        | ExprKind::Float { .. }
        | ExprKind::Variable(_) => Ok(()),
        ExprKind::Call { arguments, .. } => {
            arguments.iter().try_for_each(check_protected_expression)
        }
        ExprKind::Convert { value, .. } => check_protected_expression(value),
        ExprKind::BorrowSlice(slice) => {
            fn check_path(expr: &Expr) -> Result<(), Diagnostic> {
                match &expr.kind {
                    ExprKind::FieldAccess { base, .. } => check_path(base),
                    ExprKind::Index { base, index } => {
                        check_path(base)?;
                        check_protected_expression(index)
                    }
                    _ => check_protected_expression(expr),
                }
            }
            check_path(&slice.source)?;
            if let Some(bounds) = &slice.bounds {
                bounds.iter().try_for_each(check_protected_expression)?;
            }
            Ok(())
        }
        ExprKind::Array(elements) => elements.iter().try_for_each(check_protected_expression),
        ExprKind::Index { base, index } => {
            check_protected_expression(base)?;
            check_protected_expression(index)
        }
        ExprKind::Conditional {
            condition,
            then_value,
            else_value,
            ..
        } => {
            check_protected_expression(condition)?;
            check_protected_expression(then_value)?;
            check_protected_expression(else_value)
        }
        ExprKind::Unary { value, .. } => check_protected_expression(value),
        ExprKind::Binary { left, right, .. } | ExprKind::Logical { left, right, .. } => {
            check_protected_expression(left)?;
            check_protected_expression(right)
        }
        _ => Err(Diagnostic::new(
            "attempt currently supports numeric and boolean expressions, calls, array reads and numeric conversions",
            expr.span,
        )),
    }
}

pub(crate) fn check_parameters<'a>(
    parameters: &'a [GenericParameter],
    globals: &HashSet<&str>,
) -> Result<HashSet<&'a str>, Diagnostic> {
    let mut seen = HashSet::new();
    for p in parameters {
        if !seen.insert(p.name.as_str())
            || globals.contains(p.name.as_str())
            || Type::from_name(&p.name).is_some()
            || is_builtin_function(&p.name)
            || matches!(p.name.as_str(), "infer" | "convert")
        {
            return Err(Diagnostic::new(
                format!("conflicting generic parameter {}", p.name),
                p.span,
            ));
        }
    }
    Ok(seen)
}
pub(crate) fn lower(
    program: &Program,
    sources: &SourceMap,
) -> Result<(Lowered, Applications), Diagnostic> {
    // parser::parse also feeds the public AST API directly, without a module loader.
    let local;
    let program = if program
        .items
        .iter()
        .any(|i| matches!(i, Item::TypeAlias(_)))
    {
        local = crate::modules::resolve_local_aliases(program.clone())?;
        &local
    } else {
        program
    };
    let mut templates = HashMap::new();
    let mut functions = HashMap::new();
    let mut evidence = infer::Evidence::default();
    evidence.scopes.push(HashMap::new());
    let globals: HashSet<_> = program
        .items
        .iter()
        .filter_map(|i| match i {
            Item::FunctionDefinition(d) => Some(d.name.as_str()),
            Item::ConstantDefinition(d) => Some(d.name.as_str()),
            Item::TypeDefinition(d) => Some(d.name.as_str()),
            _ => None,
        })
        .collect();
    let mut declared_types = HashMap::new();
    for item in &program.items {
        if let Item::TypeDefinition(d) = item {
            if declared_types.insert(d.name.as_str(), d).is_some() {
                return Err(Diagnostic::new(
                    format!("duplicate type `{}`", d.name),
                    d.name_span,
                ));
            }
            let source = d.name_span.source_id();
            if let Some(file) = sources.get(source)
                && let SourceKind::Standard { identifier, .. } = file.kind()
                && let Some(name) = sources.slice(d.name_span)
                && d.name == crate::modules::qualified_name(source, name)
            {
                evidence
                    .applications
                    .standard_types
                    .insert(d.name.clone(), format!("{identifier}::{name}"));
            }
            if !d.generic_parameters.is_empty() {
                check_parameters(&d.generic_parameters, &globals)?;
                if let Some(variants) = &d.variants {
                    crate::sums::validate_variants(variants, d.span)?;
                } else {
                    let mut seen = HashSet::new();
                    for field in &d.fields {
                        if !seen.insert(&field.name) {
                            return Err(Diagnostic::new(
                                format!("duplicate field `{}` in type `{}`", field.name, d.name),
                                field.name_span,
                            ));
                        }
                    }
                }
            }
        }
        if let Item::FunctionDefinition(d) = item {
            let header = FunctionHeader {
                external: d.external.is_some(),
                generic_parameters: &d.generic_parameters,
                parameters: Cow::Borrowed(&d.parameters),
                return_type: Cow::Borrowed(&d.return_type),
            };
            if functions.insert(d.name.as_str(), header).is_some() {
                return Err(Diagnostic::new(
                    format!("duplicate function {}", d.name),
                    d.name_span,
                ));
            }
            if d.generic_parameters.is_empty() {
                continue;
            }
            if d.name == "main"
                || is_builtin_function(&d.name)
                || Type::from_name(&d.name).is_some()
            {
                return Err(Diagnostic::new(
                    format!(
                        "a function with reserved name `{}` cannot have generic parameters",
                        d.name
                    ),
                    d.name_span,
                ));
            }
            let seen = check_parameters(&d.generic_parameters, &globals)?;
            let mut parameters = HashSet::new();
            for p in &d.parameters {
                if seen.contains(p.name.as_str()) || !parameters.insert(&p.name) {
                    return Err(Diagnostic::new(
                        format!("conflicting function parameter {}", p.name),
                        p.name_span,
                    ));
                }
            }
            templates.insert(d.name.as_str(), d);
        }
    }
    // A record may be declared after its first use. Check every signature,
    // including generic functions that are never instantiated, in source order.
    for item in &program.items {
        let Item::FunctionDefinition(d) = item else {
            continue;
        };
        for p in d.parameters.iter().filter(|p| p.borrow.is_some()) {
            if matches!(p.type_ref.kind, TypeRefKind::DynamicArray { .. }) {
                continue;
            }
            if !declared_record(&p.type_ref, &declared_types, None)
                && !d.generic_parameters.iter().any(|g| {
                    p.type_ref.is_named(&g.name)
                        && matches!(g.constraint, Some((TypeConstraint::Record, _)))
                })
            {
                return Err(Diagnostic::new(
                    "borrowed slice parameters use [T]. You can also borrow a named record",
                    p.type_ref.span,
                ));
            }
        }
    }
    let mut expander = Expander {
        tuples: tuples::Tuples::default(),
        result_type: None,
        callables: callable::Callables::default(),
        functions,
        evidence,
        source: crate::array_lengths::Input { program, sources },
        declared_types,
        type_keys: HashMap::new(),
        type_pending: VecDeque::new(),
        type_origins: Vec::new(),
        templates,
        origins: Vec::new(),
        types: Vec::new(),
        array_length_uses: Vec::new(),
        keys: HashMap::new(),
        active: Vec::new(),
        pending: VecDeque::new(),
        substitutions: HashMap::new(),
    };
    let mut output = program.clone();
    output.items.retain(|i| match i {
        Item::FunctionDefinition(d) => d.generic_parameters.is_empty(),
        Item::TypeDefinition(d) => d.generic_parameters.is_empty(),
        _ => true,
    });
    // Forward calls need the same concrete type as calls after the definition.
    // Resolve nested tuples and callbacks before comparing inferred arguments.
    for item in &mut output.items {
        if let Item::FunctionDefinition(d) = item {
            if let ReturnTypeRef::Value(ty) = &mut d.return_type {
                expander.ty(ty)?;
                expander
                    .evidence
                    .result(&d.name, &d.return_type, &HashMap::new());
            }
            // Applied types get concrete names such as $tuple_0. Both the
            // declaration and references must use the same name.
            for p in &mut d.parameters {
                if matches!(p.type_ref.kind, TypeRefKind::Applied(_))
                    || (p.borrow.is_some()
                        && matches!(p.type_ref.kind, TypeRefKind::DynamicArray { .. }))
                {
                    expander.ty(&mut p.type_ref)?;
                    if p.borrow.is_some() {
                        expander
                            .array_length_uses
                            .extend(callable::resolve_row_lengths(
                                expander.source,
                                &mut p.type_ref,
                            )?);
                    }
                }
            }
            let header = expander.functions.get_mut(d.name.as_str()).unwrap();
            if header.parameters.as_ref() != d.parameters {
                header.parameters = Cow::Owned(d.parameters.clone());
            }
            if header.return_type.as_ref() != &d.return_type {
                header.return_type = Cow::Owned(d.return_type.clone());
            }
        }
        if let Item::ConstantDefinition(c) = item {
            expander.ty(&mut c.type_ref)?;
            expander
                .evidence
                .constants
                .insert(c.name.clone(), c.type_ref.clone());
        }
    }
    let input = std::mem::take(&mut output.items);
    output.items.reserve(input.len());
    for mut item in input {
        if let Item::Statement(
            stmt @ Stmt {
                kind: StmtKind::TupleBinding { .. },
                ..
            },
        ) = item
        {
            output
                .items
                .extend(expander.unpack(stmt)?.into_iter().map(Item::Statement));
        } else {
            expander.item(&mut item)?;
            output.items.push(item);
        }
    }
    // A field default can instantiate a function whose body in turn uses another type.
    loop {
        let (mut item, substitutions, trace) = if let Some(p) = expander.pending.pop_front() {
            (
                Item::FunctionDefinition(p.definition),
                p.substitutions,
                p.trace,
            )
        } else if let Some(p) = expander.type_pending.pop_front() {
            (Item::TypeDefinition(p.definition), p.substitutions, p.trace)
        } else {
            break;
        };
        expander.substitutions = substitutions;
        expander.active = trace;
        expander.item(&mut item).map_err(|mut error| {
            for (name, span) in expander.active.iter().rev() {
                error = Diagnostic::new(
                    format!(
                        "{}; while instantiating {} at source={} bytes={}..{}",
                        error.message(),
                        name,
                        span.source_id().index(),
                        span.start(),
                        span.end()
                    ),
                    error.primary_span().unwrap_or(*span),
                );
            }
            error
        })?;
        output.items.push(item);
    }
    output.items.extend(
        expander
            .tuples
            .definitions
            .into_iter()
            .map(Item::TypeDefinition),
    );
    expander
        .callables
        .finish(&mut output, &mut expander.evidence)?;
    // Inferring a field and expanding its declaration can visit the same
    // spelling. Keep source order and count that use once per concrete type.
    for (_, origin) in &mut expander.type_origins {
        if origin.calls.len() > 1 {
            let mut seen = HashSet::new();
            origin.calls.retain(|usage| seen.insert(usage.clone()));
        }
    }
    let lowered = Lowered {
        type_origins: expander.type_origins,
        program: output,
        origins: expander.origins,
        types: expander.types,
        array_length_uses: expander.array_length_uses,
    };
    Ok((lowered, expander.evidence.applications))
}

#[derive(Clone)]
enum Argument {
    Type(TypeRef),
    Length(usize),
}

// A reference selects the same instance as a call, but has no value operands.
enum FunctionUse {
    Call {
        arguments: Vec<Expr>,
        inferred: bool,
    },
    Value,
}

struct Pending<T> {
    definition: T,
    substitutions: HashMap<String, Argument>,
    trace: Vec<(String, Span)>,
}
/// Resolve only unqualified calls with no local definition. Module resolution
/// runs before renaming functions, and inline programs enter at expansion.
pub(crate) fn resolve_wrapping(
    expr: &mut Expr,
    declared: impl FnOnce(&str) -> bool,
) -> Result<(), Diagnostic> {
    let ExprKind::Call {
        name, arguments, ..
    } = &mut expr.kind
    else {
        return Ok(());
    };
    let Some(op) = crate::types::WrappingOp::from_name(name) else {
        return Ok(());
    };
    if declared(name) {
        return Ok(());
    }
    let [left, right]: [Expr; 2] =
        std::mem::take(arguments)
            .try_into()
            .map_err(|args: Vec<Expr>| {
                Diagnostic::new(
                    format!("{name} expects 2 arguments, found {}", args.len()),
                    expr.span,
                )
            })?;
    expr.kind = ExprKind::Binary {
        op: BinaryOp::Wrapping(op),
        left: Box::new(left),
        right: Box::new(right),
    };
    Ok(())
}

// A function value can refer to a later declaration. Keep the parameter
// and result types available while expanding calls in other function bodies.
struct FunctionHeader<'a> {
    external: bool,
    generic_parameters: &'a [GenericParameter],
    parameters: Cow<'a, [Parameter]>,
    return_type: Cow<'a, ReturnTypeRef>,
}

struct Expander<'a> {
    tuples: tuples::Tuples,
    result_type: Option<TypeRef>,
    callables: callable::Callables,
    functions: HashMap<&'a str, FunctionHeader<'a>>,
    evidence: infer::Evidence,
    source: crate::array_lengths::Input<'a>,
    declared_types: HashMap<&'a str, &'a TypeDefinition>,
    type_keys: HashMap<(String, Vec<String>), usize>,
    type_pending: VecDeque<Pending<TypeDefinition>>,
    type_origins: Vec<(String, GenericOrigin)>,
    templates: HashMap<&'a str, &'a FunctionDefinition>,
    origins: Vec<(String, GenericOrigin)>,
    types: Vec<TypeRef>,
    array_length_uses: Vec<crate::array_lengths::LengthUse>,
    keys: HashMap<String, usize>,
    active: Vec<(String, Span)>,
    pending: VecDeque<Pending<FunctionDefinition>>,
    substitutions: HashMap<String, Argument>,
}
fn type_key(ty: &TypeRef) -> String {
    type_spelling(ty, &mut str::to_owned)
}

fn applied_spelling(
    name: &str,
    arguments: &[TypeRef],
    render: &mut impl FnMut(&str) -> String,
) -> String {
    let args = arguments
        .iter()
        .map(|ty| type_spelling(ty, render))
        .collect::<Vec<_>>()
        .join(", ");
    match name {
        TUPLE if arguments.len() == 1 => format!("({args},)"),
        TUPLE => format!("({args})"),
        _ => format!("{}<{args}>", render(name)),
    }
}

// Specialization keys keep the compiler's names. Diagnostics can resolve
// the very same tuple, array and function notation back to source types.
fn type_spelling(ty: &TypeRef, render: &mut impl FnMut(&str) -> String) -> String {
    match &ty.kind {
        TypeRefKind::Named(n) => render(n),
        TypeRefKind::DynamicArray { element } => format!("[{}]", type_spelling(element, render)),
        TypeRefKind::Array { element, length } => {
            format!("[{}; {length}]", type_spelling(element, render))
        }
        TypeRefKind::Function { parameters, result } => {
            let inputs = parameters
                .iter()
                .map(|p| {
                    let ty = type_spelling(&p.type_ref, render);
                    if p.borrow.is_some() {
                        format!("borrow {ty}")
                    } else {
                        ty
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let result = match result.as_ref() {
                ReturnTypeRef::Void(_) => "void".into(),
                ReturnTypeRef::Value(value) => type_spelling(value, render),
            };
            format!("fn({inputs}) -> {result}")
        }
        TypeRefKind::Applied(t) => applied_spelling(&t.name, &t.arguments, render),
        TypeRefKind::ArrayConstant { element, constant } => {
            format!("[{}; {}]", type_spelling(element, render), constant.name)
        }
    }
}

// Resolve the declaration both before specialization (aliases) and after
// specialization (generic arguments). Generated tuples and callbacks have no record declaration.
pub(crate) fn declared_record(
    ty: &TypeRef,
    declarations: &HashMap<&str, &TypeDefinition>,
    applications: Option<&Applications>,
) -> bool {
    let name = match &ty.kind {
        TypeRefKind::Named(n) => applications
            .and_then(|apps| apps.types.get(n))
            .map_or(n, |(template, _)| template),
        TypeRefKind::Applied(t) => &t.name,
        _ => return false,
    };
    declarations
        .get(name.as_str())
        .is_some_and(|d| d.variants.is_none())
}

pub(crate) fn check_alias_constraint(
    parameter: &GenericParameter,
    ty: &TypeRef,
    declarations: &HashMap<&str, &TypeDefinition>,
) -> Result<(), Diagnostic> {
    check_constraint(
        parameter,
        ty,
        || declared_record(ty, declarations, None),
        || type_key(ty),
    )
}

fn check_constraint(
    parameter: &GenericParameter,
    ty: &TypeRef,
    is_record: impl FnOnce() -> bool,
    display: impl FnOnce() -> String,
) -> Result<(), Diagnostic> {
    let Some((constraint, at)) = parameter.constraint else {
        return Ok(());
    };
    if constraint == TypeConstraint::Record && is_record() {
        return Ok(());
    }
    if let TypeRefKind::Named(name) = &ty.kind
        && let Some(scalar) = Type::from_name(name)
        && constraint.accepts(scalar)
    {
        return Ok(());
    }
    Err(Diagnostic::new(
        format!(
            "{} requires {}, found {} (constraint at source={} bytes={}..{})",
            parameter.name,
            constraint.name(),
            display(),
            at.source_id().index(),
            at.start(),
            at.end(),
        ),
        ty.span,
    ))
}
impl Expander<'_> {
    fn check_constraint(
        &self,
        parameter: &GenericParameter,
        ty: &TypeRef,
    ) -> Result<(), Diagnostic> {
        check_constraint(
            parameter,
            ty,
            || self.is_record(ty),
            || self.callables.describe(ty, &self.evidence, ty.span),
        )
    }

    fn is_record(&self, ty: &TypeRef) -> bool {
        declared_record(ty, &self.declared_types, Some(&self.evidence.applications))
    }

    fn binding(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        if self.substitutions.contains_key(name) {
            return Err(Diagnostic::new(
                format!("binding conflicts with generic parameter {name}"),
                span,
            ));
        }
        Ok(())
    }
    fn ty(&mut self, ty: &mut TypeRef) -> Result<(), Diagnostic> {
        match &mut ty.kind {
            TypeRefKind::Function { parameters, result } => {
                // Check the concrete callback signature, including a generic result.
                for input in parameters.iter_mut() {
                    let slice = matches!(input.type_ref.kind, TypeRefKind::DynamicArray { .. });
                    self.ty(&mut input.type_ref)?;
                    if input.borrow.is_some() && slice {
                        self.array_length_uses.extend(callable::resolve_row_lengths(
                            self.source,
                            &mut input.type_ref,
                        )?);
                    }
                    if input.borrow.is_some() && !slice && !self.is_record(&input.type_ref) {
                        return Err(Diagnostic::new(
                            "a borrowed function input requires a named record or [T]",
                            input.type_ref.span,
                        ));
                    }
                }
                if let ReturnTypeRef::Value(output) = result.as_mut() {
                    self.ty(output)?;
                }
                ty.kind = TypeRefKind::Named(self.callables.signature(
                    parameters.iter().map(|p| (p.borrow.is_some(), &p.type_ref)),
                    result,
                    ty.span,
                )?);
            }
            TypeRefKind::Applied(applied) => {
                let name = self.instantiate_type(
                    &applied.name,
                    &mut applied.arguments,
                    applied.tuple_span.unwrap_or(ty.span),
                )?;
                ty.kind = TypeRefKind::Named(name);
            }
            TypeRefKind::Named(n) if self.generic_type(n).is_some() => {
                return Err(Diagnostic::new(
                    format!("generic type {n} requires explicit type arguments"),
                    ty.span,
                ));
            }
            TypeRefKind::Named(n) => match self.substitutions.get(n) {
                Some(Argument::Type(t)) => ty.kind = t.kind.clone(),
                Some(Argument::Length(_)) => {
                    return Err(Diagnostic::new("length parameter used as a type", ty.span));
                }
                None => {}
            },
            TypeRefKind::Array { element, .. } | TypeRefKind::DynamicArray { element } => {
                self.ty(element)?
            }
            TypeRefKind::ArrayConstant { element, constant } => {
                self.ty(element)?;
                match self.substitutions.get(&constant.name) {
                    Some(Argument::Length(length)) => {
                        ty.kind = TypeRefKind::Array {
                            element: element.clone(),
                            length: *length,
                        }
                    }
                    Some(Argument::Type(_)) => {
                        return Err(Diagnostic::new(
                            "type parameter used as an array length",
                            constant.span,
                        ));
                    }
                    None => {}
                }
            }
        }
        Ok(())
    }
    fn length_argument(&self, ty: &TypeRef) -> Result<usize, Diagnostic> {
        let TypeRefKind::Named(name) = &ty.kind else {
            return Err(Diagnostic::new(
                "generic length requires a positive integer literal or constant name",
                ty.span,
            ));
        };
        Ok(match self.substitutions.get(name) {
            Some(Argument::Length(value)) => *value,
            Some(Argument::Type(_)) => {
                return Err(Diagnostic::new(
                    "type parameter used as a generic length",
                    ty.span,
                ));
            }
            None => crate::array_lengths::resolve_length(self.source, name, ty.span)?,
        })
    }

    fn instantiate(
        &mut self,
        template: &str,
        name_span: Span,
        generic_arguments: &[GenericArgument],
        span: Span,
        usage: FunctionUse,
    ) -> Result<ExprKind, Diagnostic> {
        let definition = self.templates.get(template).copied().ok_or_else(|| {
            Diagnostic::new(format!("{template} is not a generic function"), name_span)
        })?;
        if definition.generic_parameters.len() != generic_arguments.len() {
            return Err(Diagnostic::new(
                format!(
                    "{template} requires {} generic arguments",
                    definition.generic_parameters.len()
                ),
                span,
            ));
        }
        let mut substitutions = HashMap::new();
        let mut descriptions = Vec::new();
        let mut argument_spans = Vec::new();
        for (parameter, argument) in definition.generic_parameters.iter().zip(generic_arguments) {
            let resolved = match (parameter.length, argument) {
                (true, GenericArgument::Length { value, span }) => {
                    argument_spans.push(*span);
                    Argument::Length(*value)
                }
                (true, GenericArgument::Type(ty)) => {
                    argument_spans.push(ty.span);
                    Argument::Length(self.length_argument(ty)?)
                }
                (false, GenericArgument::Type(ty)) => {
                    argument_spans.push(ty.span);
                    let mut ty = ty.clone();
                    self.ty(&mut ty)?;
                    self.array_length_uses
                        .extend(crate::array_lengths::resolve_type(self.source, &mut ty)?);
                    self.validate_type(&ty)?;
                    self.check_constraint(parameter, &ty)?;
                    self.types.push(ty.clone());
                    Argument::Type(ty)
                }
                (false, GenericArgument::Length { span, .. }) => {
                    return Err(Diagnostic::new(
                        "generic type argument requires a type",
                        *span,
                    ));
                }
            };
            descriptions.push(match &resolved {
                Argument::Type(t) => type_key(t),
                Argument::Length(n) => n.to_string(),
            });
            substitutions.insert(parameter.name.clone(), resolved);
        }
        if template == crate::modules::RUNTIME_ATTEMPT {
            let FunctionUse::Call { arguments, .. } = &usage else {
                return Err(Diagnostic::new(
                    "attempt requires a direct call with a protected expression",
                    name_span,
                ));
            };
            if !descriptions.first().is_some_and(|name| {
                IntegerType::from_name(name).is_some()
                    || matches!(name.as_str(), "bool" | "f32" | "f64")
            }) {
                return Err(Diagnostic::new(
                    "attempt currently requires an integer, floating-point or boolean expression",
                    span,
                ));
            }
            if let [operand] = arguments.as_slice() {
                check_protected_expression(operand)?;
            }
        }
        let site = GenericUse {
            inferred: matches!(usage, FunctionUse::Call { inferred: true, .. }),
            function_value: matches!(usage, FunctionUse::Value),
            span,
            argument_spans,
        };
        let key = format!("{template}::<{}>", descriptions.join(", "));
        let existing = self.keys.get(&key).copied();
        let name = if let Some(index) = existing {
            let (name, origin) = &mut self.origins[index];
            origin.calls.push(site);
            name.clone()
        } else {
            if self.origins.len() + self.type_origins.len() >= 256 || self.active.len() >= 64 {
                return Err(Diagnostic::new(
                    "generic expansion exceeds 256 instances or depth 64",
                    span,
                ));
            }
            // Register the instance before expanding its signature or a recursive call.
            let index = self.origins.len();
            let name = format!("$generic_{index}_{template}");
            self.keys.insert(key, index);
            self.origins.push((
                name.clone(),
                GenericOrigin {
                    template: template.to_owned(),
                    parameters: definition.generic_parameters.clone(),
                    definition: definition.span,
                    arguments: descriptions,
                    calls: vec![site],
                },
            ));
            name
        };
        let expression = match usage {
            FunctionUse::Value => {
                self.specialized_reference(definition, &name, name_span, &mut substitutions)?
            }
            FunctionUse::Call { arguments, .. } => {
                self.callback_arguments(template, &name, &arguments)?;
                ExprKind::Call {
                    name: name.clone(),
                    name_span,
                    arguments,
                }
            }
        };
        if existing.is_some() {
            return Ok(expression);
        }
        let mut definition = definition.clone();
        definition.generic_parameters.clear();
        definition.name = name.clone();
        let mut trace = self.active.clone();
        trace.push((template.to_owned(), span));
        // A caller can unpack or invoke the result before we expand the body.
        if let ReturnTypeRef::Value(ty) = &mut definition.return_type
            && (tuples::contains_tuple(ty)
                || matches!(
                    ty.kind,
                    TypeRefKind::Array { .. }
                        | TypeRefKind::ArrayConstant { .. }
                        | TypeRefKind::DynamicArray { .. }
                        | TypeRefKind::Function { .. }
                        | TypeRefKind::Applied(_)
                ))
        {
            let previous = std::mem::replace(&mut self.substitutions, substitutions);
            let result = self.ty(ty);
            substitutions = std::mem::replace(&mut self.substitutions, previous);
            result?;
        }
        self.evidence
            .result(&name, &definition.return_type, &substitutions);
        self.pending.push_back(Pending {
            definition,
            substitutions,
            trace,
        });
        Ok(expression)
    }
    fn validate_type(&self, ty: &TypeRef) -> Result<(), Diagnostic> {
        match &ty.kind {
            TypeRefKind::Named(n)
                if Type::from_name(n).is_some()
                    || self.callables.has(n)
                    || self.tuples.has(n)
                    || self.type_origins.iter().any(|(name, _)| name == n)
                    || self.declared_types.contains_key(n.as_str()) =>
            {
                Ok(())
            }
            TypeRefKind::Array { element, .. } | TypeRefKind::DynamicArray { element } => {
                self.validate_type(element)
            }
            _ => Err(Diagnostic::new(
                "generic argument requires a known concrete type",
                ty.span,
            )),
        }
    }
    fn function(&mut self, d: &mut FunctionDefinition) -> Result<(), Diagnostic> {
        let saved = std::mem::take(&mut self.evidence.scopes);
        self.evidence.scopes.push(HashMap::new());
        for p in &mut d.parameters {
            self.binding(&p.name, p.name_span)?;
            self.ty(&mut p.type_ref)?;
            self.evidence.bind(&p.name, Some(p.type_ref.clone()));
        }
        if let ReturnTypeRef::Value(ty) = &mut d.return_type {
            self.ty(ty)?;
            self.result_type = Some(ty.clone());
            self.evidence
                .result(&d.name, &d.return_type, &HashMap::new());
        }
        self.statements(&mut d.body)?;
        self.result_type = None;
        self.evidence.scopes = saved;
        Ok(())
    }
    fn item(&mut self, item: &mut Item) -> Result<(), Diagnostic> {
        match item {
            Item::ConstantDefinition(d) => {
                self.expr_expected(&mut d.value, Some(&d.type_ref))?;
            }
            Item::TypeDefinition(d) => {
                for field in d
                    .fields
                    .iter_mut()
                    .chain(d.variants.iter_mut().flatten().flat_map(|v| &mut v.fields))
                {
                    self.ty(&mut field.type_ref)?;
                    if let Some(value) = &mut field.default {
                        self.expr_expected(value, Some(&field.type_ref))?;
                    }
                }
            }
            Item::TypeAlias(_) => unreachable!("aliases resolved before generic expansion"),
            Item::FunctionDefinition(d) => self.function(d)?,
            Item::Statement(s) => self.statement(s)?,
        }
        Ok(())
    }
    fn spec(&mut self, spec: &mut TypeSpec) -> Result<(), Diagnostic> {
        if let TypeSpec::Explicit(ty) = spec {
            self.ty(ty)?;
        }
        Ok(())
    }
    fn statements(&mut self, body: &mut Vec<Stmt>) -> Result<(), Diagnostic> {
        self.evidence.scopes.push(HashMap::new());
        if body
            .iter()
            .any(|s| matches!(s.kind, StmtKind::TupleBinding { .. }))
        {
            let input = std::mem::take(body);
            body.reserve(input.len());
            for mut s in input {
                if matches!(s.kind, StmtKind::TupleBinding { .. }) {
                    body.extend(self.unpack(s)?);
                } else {
                    self.statement(&mut s)?;
                    body.push(s);
                }
            }
        } else {
            for s in body {
                self.statement(s)?;
            }
        }
        self.evidence.scopes.pop();
        Ok(())
    }
    fn match_arm(
        &mut self,
        arm: &mut MatchArm,
        expected: Option<&TypeRef>,
    ) -> Result<(), Diagnostic> {
        self.variant(&mut arm.variant, &mut arm.type_arguments, arm.variant_span)?;
        self.evidence.scopes.push(HashMap::new());
        self.bind_arm_fields(arm)?;
        if let Some(guard) = &mut arm.guard {
            self.expr(guard)?;
        }
        if let Some(result) = &mut arm.result {
            self.expr_expected(result, expected)?;
        }
        self.statements(&mut arm.body)?;
        self.evidence.scopes.pop();
        Ok(())
    }

    fn statement(&mut self, statement: &mut Stmt) -> Result<(), Diagnostic> {
        match &mut statement.kind {
            StmtKind::Propagate { operator, .. } => {
                return Err(crate::modules::invalid_propagation(*operator));
            }
            StmtKind::TupleBinding { .. } => {
                return Err(Diagnostic::new(
                    "a tuple declaration needs a statement list",
                    statement.span,
                ));
            }
            StmtKind::Block(body) => self.statements(body)?,
            StmtKind::Binding {
                name,
                type_spec,
                value,
                ..
            } => {
                self.binding(name, statement.span)?;
                self.spec(type_spec)?;
                let expected = match type_spec {
                    TypeSpec::Explicit(ty) => Some(&*ty),
                    TypeSpec::Infer => None,
                };
                self.expr_expected(value, expected)?;
                let known = match expected {
                    Some(ty) => Some(ty.clone()),
                    None => self.resolved_evidence(value)?,
                };
                if let Some(known) = known {
                    self.evidence.bind(name, Some(known));
                } else {
                    let fallback = self.value_type(value)?;
                    self.evidence.bind_default(name, fallback);
                }
            }
            StmtKind::Assignment { target, value } => {
                self.binding(&target.name, target.span)?;
                for AssignmentProjection::Index { index, .. } in &mut target.projections {
                    self.expr(index)?;
                }
                let mut hint = self.evidence.local_type(&target.name);
                for _ in &target.projections {
                    hint = hint.and_then(tuples::element_type);
                }
                self.expr_expected(value, hint.as_ref())?;
            }
            StmtKind::Print { value } | StmtKind::Call { value } | StmtKind::Defer { value } => {
                self.expr(value)?
            }
            StmtKind::Return { value } => {
                if let Some(v) = value {
                    let result = self.result_type.clone();
                    self.expr_expected(v, result.as_ref())?;
                }
            }
            StmtKind::If {
                condition,
                then_body,
                else_body,
            } => {
                self.expr(condition)?;
                self.statements(then_body)?;
                self.statements(else_body)?;
            }
            StmtKind::While { condition, body } => {
                self.expr(condition)?;
                self.statements(body)?;
            }
            StmtKind::For {
                initializer,
                condition,
                update,
                body,
            } => {
                self.evidence.scopes.push(HashMap::new());
                self.statement(initializer)?;
                self.expr(condition)?;
                self.statement(update)?;
                self.statements(body)?;
                self.evidence.scopes.pop();
            }
            StmtKind::ForEach {
                index,
                element,
                mode,
                value,
                body,
                ..
            } => {
                for binding in index.iter_mut().chain(std::iter::once(&mut *element)) {
                    self.binding(&binding.name, binding.span)?;
                    self.spec(&mut binding.type_spec)?;
                }
                self.expr(value)?;
                if let crate::ast::IterationMode::BorrowRange(bounds) = mode {
                    for bound in bounds.iter_mut() {
                        self.expr(bound)?;
                    }
                }
                self.evidence.scopes.push(HashMap::new());
                let element_ty = match &element.type_spec {
                    TypeSpec::Explicit(t) => Some(t.clone()),
                    TypeSpec::Infer => self.value_type(value)?.and_then(tuples::element_type),
                };
                if let Some(index) = index {
                    self.evidence.bind_default(
                        &index.name,
                        Some(TypeRef {
                            kind: TypeRefKind::Named("i64".into()),
                            span: index.span,
                        }),
                    );
                }
                self.evidence.bind(&element.name, element_ty);
                self.statements(body)?;
                self.evidence.scopes.pop();
            }
            StmtKind::Match { value, arms } => {
                self.expr(value)?;
                for arm in arms {
                    self.match_arm(arm, None)?;
                }
            }
            StmtKind::BindingElse {
                value,
                arm,
                otherwise,
                ..
            } => {
                self.expr(value)?;
                self.match_arm(arm, None)?;
                self.statements(otherwise)?;
            }
            StmtKind::Flush | StmtKind::Break | StmtKind::Continue => {}
        }
        Ok(())
    }
    fn expr(&mut self, expr: &mut Expr) -> Result<(), Diagnostic> {
        self.expr_expected(expr, None)
    }
    fn expr_expected(
        &mut self,
        expr: &mut Expr,
        expected: Option<&TypeRef>,
    ) -> Result<(), Diagnostic> {
        resolve_wrapping(expr, |name| self.functions.contains_key(name))?;
        match &mut expr.kind {
            ExprKind::FunctionRef {
                name,
                name_span,
                generic_arguments,
                captured,
            } => {
                expr.kind = if generic_arguments.is_empty() {
                    self.callables.reference(
                        self.functions.get(name.as_str()),
                        name,
                        *name_span,
                        *captured,
                    )?
                } else {
                    if *captured != 0 || name == "main" {
                        return Err(Diagnostic::new(
                            "expected a named generic function other than main",
                            *name_span,
                        ));
                    }
                    self.instantiate(
                        name,
                        *name_span,
                        generic_arguments,
                        expr.span,
                        FunctionUse::Value,
                    )?
                };
            }
            ExprKind::BorrowSlice(slice) => {
                for operand in slice.operands_mut() {
                    self.expr(operand)?;
                }
            }
            ExprKind::Conditional {
                condition,
                then_value,
                else_value,
                ..
            } => {
                self.expr(condition)?;
                self.expr_expected(then_value, expected)?;
                let hint = if expected.is_none() && tuples::needs_context(else_value) {
                    self.value_type(then_value)?
                } else {
                    None
                };
                self.expr_expected(else_value, expected.or(hint.as_ref()))?;
            }
            ExprKind::Match { value, arms } => {
                self.expr(value)?;
                if let Some((first, rest)) = arms.split_first_mut() {
                    self.match_arm(first, expected)?;
                    let hint = if expected.is_none()
                        && rest.iter().any(|arm| {
                            arm.result
                                .as_ref()
                                .is_some_and(|r| tuples::needs_context(r))
                        }) {
                        self.arm_type(first)?
                    } else {
                        None
                    };
                    for arm in rest {
                        self.match_arm(arm, expected.or(hint.as_ref()))?;
                    }
                }
            }
            ExprKind::GenericCall(call) => {
                if call.is_array_constructor() {
                    let [GenericArgument::Type(ty)] = call.generic_arguments.as_mut_slice() else {
                        return Err(Diagnostic::new(
                            format!("{} requires exactly one explicit element type", call.name),
                            expr.span,
                        ));
                    };
                    self.ty(ty)?;
                    self.array_length_uses
                        .extend(crate::array_lengths::resolve_type(self.source, ty)?);
                    self.types.push(ty.clone());
                    for (idx, value) in call.arguments.iter_mut().enumerate() {
                        self.expr_expected(value, (idx == 0).then_some(&*ty))?;
                    }
                    return Ok(());
                }
                for (index, argument) in call.arguments.iter_mut().enumerate() {
                    let hint = self.parameter_hint(
                        &call.name,
                        index,
                        argument,
                        call.generic_arguments.iter().map(Some),
                    )?;
                    self.expr_expected(argument, hint.as_ref())?;
                }
                expr.kind = self.instantiate(
                    &call.name,
                    call.name_span,
                    &call.generic_arguments,
                    expr.span,
                    FunctionUse::Call {
                        arguments: std::mem::take(&mut call.arguments),
                        inferred: false,
                    },
                )?;
            }
            ExprKind::Variable(name) => match self.substitutions.get(name) {
                Some(Argument::Length(n)) => {
                    expr.kind = ExprKind::Integer(IntegerLiteral::with_type(
                        n.to_string(),
                        IntegerType::I64,
                    ))
                }
                Some(Argument::Type(_)) => {
                    return Err(Diagnostic::new("type parameter used as a value", expr.span));
                }
                None => {}
            },
            ExprKind::Convert { target, value, .. } => {
                self.ty(target)?;
                self.expr(value)?;
            }
            ExprKind::Construct {
                type_name,
                type_arguments,
                type_name_span,
                base,
                fields,
            } => {
                if type_name == TUPLE {
                    *type_name = self.tuple_literal(fields, expected, expr.span)?;
                    return Ok(());
                }
                if type_name.contains("::") {
                    self.variant(type_name, type_arguments, *type_name_span)?;
                } else if !type_arguments.is_empty() || self.generic_type(type_name).is_some() {
                    *type_name =
                        self.instantiate_type(type_name, type_arguments, *type_name_span)?;
                    type_arguments.clear();
                }
                if let Some(base) = base {
                    self.expr(base)?;
                }
                for field in fields.iter_mut() {
                    let hint = self.field_hint(type_name, &field.name, &field.value)?;
                    self.expr_expected(&mut field.value, hint.as_ref())?;
                }
                self.callback_fields(type_name, fields, base.is_some(), expr.span)?;
            }
            ExprKind::Call {
                name,
                name_span,
                arguments,
            } => {
                if name == "invoke" && !self.functions.contains_key("invoke") {
                    let mut arguments_iter = arguments.iter_mut();
                    let ty = if let Some(callee) = arguments_iter.next() {
                        self.expr(callee)?;
                        self.value_type(callee)?
                    } else {
                        None
                    };
                    for (index, arg) in arguments_iter.enumerate() {
                        let hint = ty
                            .as_ref()
                            .and_then(|ty| self.callables.input(ty, index, arg.span));
                        self.expr_expected(arg, hint.as_ref())?;
                    }
                    *name = self
                        .callables
                        .invoke(ty, arguments, expr.span, &mut self.evidence)?;
                    return Ok(());
                }
                if self.templates.contains_key(name.as_str()) {
                    let generic_arguments = self.infer_call(name, arguments, *name_span)?;
                    expr.kind = self.instantiate(
                        name,
                        *name_span,
                        &generic_arguments,
                        expr.span,
                        FunctionUse::Call {
                            arguments: std::mem::take(arguments),
                            inferred: true,
                        },
                    )?;
                } else {
                    let mut element = None;
                    for (index, arg) in arguments.iter_mut().enumerate() {
                        let hint = self.parameter_hint(name, index, arg, std::iter::empty())?;
                        self.expr_expected(arg, hint.as_ref().or(element.as_ref()))?;
                        if index == 0
                            && matches!(name.as_str(), "array_append" | "array_try_push")
                            && !self.functions.contains_key(name.as_str())
                        {
                            element = self.value_type(arg)?.and_then(tuples::element_type);
                        }
                    }
                    self.callback_arguments(name, name, arguments)?;
                }
            }
            ExprKind::Array(arguments) => {
                let element = match expected.map(|t| &t.kind) {
                    Some(
                        TypeRefKind::Array { element, .. }
                        | TypeRefKind::ArrayConstant { element, .. }
                        | TypeRefKind::DynamicArray { element },
                    ) => Some(element.as_ref()),
                    _ => None,
                };
                if let Some((first, rest)) = arguments.split_first_mut() {
                    self.expr_expected(first, element)?;
                    let hint = if element.is_none() && rest.iter().any(tuples::needs_context) {
                        self.value_type(first)?
                    } else {
                        None
                    };
                    for argument in rest {
                        self.expr_expected(argument, element.or(hint.as_ref()))?;
                    }
                }
            }
            ExprKind::Unary { value, .. } | ExprKind::FieldAccess { base: value, .. } => {
                self.expr(value)?
            }
            ExprKind::Binary {
                op: BinaryOp::Equal | BinaryOp::NotEqual,
                left,
                right,
            } if tuples::needs_context(right) || tuples::needs_context(left) => {
                // Only type information flows from the other operand. The HIR
                // keeps source order even when the literal is on the left.
                let (typed, literal) = if tuples::needs_context(right) {
                    (left, right)
                } else {
                    (right, left)
                };
                self.expr(typed)?;
                let hint = self.value_type(typed)?;
                self.expr_expected(literal, hint.as_ref())?;
            }
            ExprKind::Binary { left, right, .. }
            | ExprKind::Logical { left, right, .. }
            | ExprKind::Index {
                base: left,
                index: right,
            } => {
                self.expr(left)?;
                self.expr(right)?;
            }
            _ => {}
        }
        Ok(())
    }
}
