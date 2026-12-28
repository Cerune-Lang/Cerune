//! 明示指定または値引数から決めた型と配列長で、通常の関数を生成します。
use crate::{ast::*, diagnostic::Diagnostic, source::Span, types::IntegerType};
use std::collections::{HashMap, HashSet, VecDeque};

mod callable;
mod infer;
mod types;

pub(crate) struct Lowered {
    pub type_origins: Vec<(String, GenericOrigin)>,
    pub program: Program,
    pub origins: Vec<(String, GenericOrigin)>,
    pub types: Vec<TypeRef>,
    pub array_length_uses: Vec<crate::array_lengths::LengthUse>,
}
impl Lowered {
    pub fn context(&self, error: Diagnostic) -> Diagnostic {
        let Some(span) = error.primary_span() else {
            return error;
        };
        let notes: Vec<_> = self
            .origins
            .iter()
            .map(|(_, origin)| ("called", origin))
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

fn check_parameters<'a>(
    parameters: &'a [GenericParameter],
    globals: &HashSet<&str>,
) -> Result<HashSet<&'a str>, Diagnostic> {
    let mut seen = HashSet::new();
    for p in parameters {
        if !seen.insert(p.name.as_str())
            || globals.contains(p.name.as_str())
            || Type::from_name(&p.name).is_some()
            || matches!(
                p.name.as_str(),
                "infer"
                    | "byte_len"
                    | "array_capacity"
                    | "array_len"
                    | "concat"
                    | "array_copy"
                    | "array_copy_range"
                    | "array_append"
                    | "array_try_push"
                    | "array_reserve"
                    | "array_repeat"
                    | "convert"
            )
        {
            return Err(Diagnostic::new(
                format!("conflicting generic parameter {}", p.name),
                p.span,
            ));
        }
    }
    Ok(seen)
}
pub(crate) fn lower(program: &Program) -> Result<Lowered, Diagnostic> {
    let mut templates = HashMap::new();
    let mut functions = HashMap::new();
    let mut evidence = infer::Evidence::default();
    evidence.scopes.push(HashMap::new());
    let mut callables = callable::Callables::default();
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
            if functions.insert(d.name.as_str(), d).is_some() {
                return Err(Diagnostic::new(
                    format!("duplicate function {}", d.name),
                    d.name_span,
                ));
            }
            if d.generic_parameters.is_empty() {
                if let ReturnTypeRef::Value(TypeRef {
                    kind: TypeRefKind::Function { parameters, result },
                    span,
                }) = &d.return_type
                {
                    let key = callables.signature(parameters.iter(), result, *span)?;
                    let ty = ReturnTypeRef::Value(TypeRef {
                        kind: TypeRefKind::Named(key),
                        span: *span,
                    });
                    evidence.result(&d.name, &ty, &HashMap::new());
                }
                continue;
            }
            if matches!(
                d.name.as_str(),
                "main"
                    | "byte_len"
                    | "array_capacity"
                    | "array_len"
                    | "concat"
                    | "array_copy"
                    | "array_copy_range"
                    | "array_append"
                    | "array_try_push"
                    | "array_reserve"
                    | "array_repeat"
            ) || Type::from_name(&d.name).is_some()
            {
                return Err(Diagnostic::new(
                    "this function cannot have generic parameters",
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
            templates.insert(d.name.clone(), d.clone());
        }
    }
    if !templates.is_empty() {
        for item in &program.items {
            if let Item::FunctionDefinition(d) = item
                && d.generic_parameters.is_empty()
            {
                evidence.result(&d.name, &d.return_type, &HashMap::new());
            } else if let Item::ConstantDefinition(c) = item
                && matches!(c.type_ref.kind, TypeRefKind::Named(_))
            {
                evidence
                    .constants
                    .insert(c.name.clone(), c.type_ref.clone());
            }
        }
    }
    let mut expander = Expander {
        callables,
        functions,
        evidence,
        source: program,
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
    for item in &mut output.items {
        expander.item(item)?;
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
    expander.callables.finish(&mut output)?;
    Ok(Lowered {
        type_origins: expander.type_origins,
        program: output,
        origins: expander.origins,
        types: expander.types,
        array_length_uses: expander.array_length_uses,
    })
}

#[derive(Clone)]
enum Argument {
    Type(TypeRef),
    Length(usize),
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

struct Expander<'a> {
    callables: callable::Callables,
    functions: HashMap<&'a str, &'a FunctionDefinition>,
    evidence: infer::Evidence,
    source: &'a Program,
    declared_types: HashMap<&'a str, &'a TypeDefinition>,
    type_keys: HashMap<(String, Vec<String>), usize>,
    type_pending: VecDeque<Pending<TypeDefinition>>,
    type_origins: Vec<(String, GenericOrigin)>,
    templates: HashMap<String, FunctionDefinition>,
    origins: Vec<(String, GenericOrigin)>,
    types: Vec<TypeRef>,
    array_length_uses: Vec<crate::array_lengths::LengthUse>,
    keys: HashMap<String, usize>,
    active: Vec<(String, Span)>,
    pending: VecDeque<Pending<FunctionDefinition>>,
    substitutions: HashMap<String, Argument>,
}
fn type_key(ty: &TypeRef) -> String {
    match &ty.kind {
        TypeRefKind::Named(n) => n.clone(),
        TypeRefKind::DynamicArray { element } => format!("[{}]", type_key(element)),
        TypeRefKind::Array { element, length } => format!("[{}; {length}]", type_key(element)),
        TypeRefKind::Function { .. }
        | TypeRefKind::Applied(_)
        | TypeRefKind::ArrayConstant { .. } => unreachable!(),
    }
}

fn check_constraint(parameter: &GenericParameter, ty: &TypeRef) -> Result<(), Diagnostic> {
    let Some((constraint, at)) = parameter.constraint else {
        return Ok(());
    };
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
            type_key(ty),
            at.source_id().index(),
            at.start(),
            at.end(),
        ),
        ty.span,
    ))
}
impl Expander<'_> {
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
                ty.kind = TypeRefKind::Named(self.callables.signature(
                    parameters.iter(),
                    result,
                    ty.span,
                )?);
            }
            TypeRefKind::Applied(applied) => {
                let name = self.instantiate_type(&applied.name, &mut applied.arguments, ty.span)?;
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
    fn instantiate(
        &mut self,
        call: &GenericCall,
        span: Span,
        inferred: bool,
    ) -> Result<String, Diagnostic> {
        let mut definition = self.templates.get(&call.name).cloned().ok_or_else(|| {
            Diagnostic::new(
                format!("{} is not a generic function", call.name),
                call.name_span,
            )
        })?;
        if definition.generic_parameters.len() != call.generic_arguments.len() {
            return Err(Diagnostic::new(
                format!(
                    "{} requires {} generic arguments",
                    call.name,
                    definition.generic_parameters.len()
                ),
                span,
            ));
        }
        let mut substitutions = HashMap::new();
        let mut descriptions = Vec::new();
        let mut argument_spans = Vec::new();
        for (parameter, argument) in definition
            .generic_parameters
            .iter()
            .zip(&call.generic_arguments)
        {
            let resolved = match (parameter.length, argument) {
                (true, GenericArgument::Length { value, span }) => {
                    argument_spans.push(*span);
                    Argument::Length(*value)
                }
                (true, GenericArgument::Type(ty)) => {
                    argument_spans.push(ty.span);
                    let TypeRefKind::Named(name) = &ty.kind else {
                        return Err(Diagnostic::new(
                            "generic length requires a positive integer literal or constant name",
                            ty.span,
                        ));
                    };
                    Argument::Length(match self.substitutions.get(name) {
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
                (false, GenericArgument::Type(ty)) => {
                    argument_spans.push(ty.span);
                    let mut ty = ty.clone();
                    self.ty(&mut ty)?;
                    self.array_length_uses
                        .extend(crate::array_lengths::resolve_type(self.source, &mut ty)?);
                    self.validate_type(&ty)?;
                    check_constraint(parameter, &ty)?;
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
        if call.name == crate::modules::RUNTIME_ATTEMPT {
            if !descriptions.first().is_some_and(|name| {
                IntegerType::from_name(name).is_some()
                    || matches!(name.as_str(), "bool" | "f32" | "f64")
            }) {
                return Err(Diagnostic::new(
                    "attempt currently requires an integer, floating-point or boolean expression",
                    span,
                ));
            }
            if let [operand] = call.arguments.as_slice() {
                check_protected_expression(operand)?;
            }
        }
        // 本文の展開前に登録した具体化も再利用します。再帰は通常のcallとして残します。
        let key = format!("{}::<{}>", call.name, descriptions.join(", "));
        if let Some(&index) = self.keys.get(&key) {
            let (name, origin) = &mut self.origins[index];
            origin.calls.push(GenericUse {
                inferred,
                span,
                argument_spans,
            });
            return Ok(name.clone());
        }
        if self.origins.len() + self.type_origins.len() >= 256 || self.active.len() >= 64 {
            return Err(Diagnostic::new(
                "generic expansion exceeds 256 instances or depth 64",
                span,
            ));
        }
        let index = self.origins.len();
        let name = format!("$generic_{index}_{}", call.name);
        self.keys.insert(key, index);
        self.origins.push((
            name.clone(),
            GenericOrigin {
                template: call.name.clone(),
                parameters: std::mem::take(&mut definition.generic_parameters),
                definition: definition.span,
                arguments: descriptions,
                calls: vec![GenericUse {
                    inferred,
                    span,
                    argument_spans,
                }],
            },
        ));
        definition.name = name.clone();
        let mut trace = self.active.clone();
        trace.push((call.name.clone(), span));
        self.evidence
            .result(&name, &definition.return_type, &substitutions);
        self.pending.push_back(Pending {
            definition,
            substitutions,
            trace,
        });
        Ok(name)
    }
    fn validate_type(&self, ty: &TypeRef) -> Result<(), Diagnostic> {
        match &ty.kind {
            TypeRefKind::Named(n)
                if Type::from_name(n).is_some()
                    || self.callables.has(n)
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
            if !self.templates.is_empty() || self.callables.active() {
                self.evidence.bind(&p.name, Some(p.type_ref.clone()));
            }
        }
        if let ReturnTypeRef::Value(ty) = &mut d.return_type {
            self.ty(ty)?;
        }
        self.statements(&mut d.body)?;
        self.evidence.scopes = saved;
        Ok(())
    }
    fn item(&mut self, item: &mut Item) -> Result<(), Diagnostic> {
        match item {
            Item::ConstantDefinition(d) => {
                self.ty(&mut d.type_ref)?;
                self.expr(&mut d.value)?;
            }
            Item::TypeDefinition(d) => {
                for field in d
                    .fields
                    .iter_mut()
                    .chain(d.variants.iter_mut().flatten().flat_map(|v| &mut v.fields))
                {
                    self.ty(&mut field.type_ref)?;
                    if let Some(value) = &mut field.default {
                        self.expr(value)?;
                    }
                }
            }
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
    fn statements(&mut self, body: &mut [Stmt]) -> Result<(), Diagnostic> {
        self.evidence.scopes.push(HashMap::new());
        for s in body {
            self.statement(s)?;
        }
        self.evidence.scopes.pop();
        Ok(())
    }
    fn match_arm(&mut self, arm: &mut MatchArm) -> Result<(), Diagnostic> {
        self.variant(&mut arm.variant, &mut arm.type_arguments, arm.variant_span)?;
        self.evidence.scopes.push(HashMap::new());
        for field in &arm.fields {
            self.binding(&field.binding, field.binding_span)?;
            self.evidence.bind(&field.binding, None);
        }
        if let Some(guard) = &mut arm.guard {
            self.expr(guard)?;
        }
        if let Some(result) = &mut arm.result {
            self.expr(result)?;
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
            StmtKind::Block(body) => self.statements(body)?,
            StmtKind::Binding {
                name,
                type_spec,
                value,
                ..
            } => {
                self.binding(name, statement.span)?;
                self.spec(type_spec)?;
                self.expr(value)?;
                if !self.templates.is_empty() || self.callables.active() {
                    let known = match type_spec {
                        TypeSpec::Explicit(ty) => Some(ty.clone()),
                        TypeSpec::Infer => self.evidence(value),
                    };
                    self.evidence.bind(name, known);
                }
            }
            StmtKind::Assignment { target, value } => {
                self.binding(&target.name, target.span)?;
                for AssignmentProjection::Index { index, .. } in &mut target.projections {
                    self.expr(index)?;
                }
                self.expr(value)?;
            }
            StmtKind::Print { value } | StmtKind::Call { value } => self.expr(value)?,
            StmtKind::Return { value } => {
                if let Some(v) = value {
                    self.expr(v)?;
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
                for b in index.iter().chain(std::iter::once(&*element)) {
                    self.evidence.bind(
                        &b.name,
                        match &b.type_spec {
                            TypeSpec::Explicit(t) => Some(t.clone()),
                            TypeSpec::Infer => None,
                        },
                    );
                }
                self.statements(body)?;
                self.evidence.scopes.pop();
            }
            StmtKind::Match { value, arms } => {
                self.expr(value)?;
                for arm in arms {
                    self.match_arm(arm)?;
                }
            }
            StmtKind::BindingElse {
                value,
                arm,
                otherwise,
                ..
            } => {
                self.expr(value)?;
                self.match_arm(arm)?;
                self.statements(otherwise)?;
            }
            StmtKind::Flush | StmtKind::Break | StmtKind::Continue => {}
        }
        Ok(())
    }
    fn expr(&mut self, expr: &mut Expr) -> Result<(), Diagnostic> {
        resolve_wrapping(expr, |name| self.functions.contains_key(name))?;
        match &mut expr.kind {
            ExprKind::FunctionRef {
                name,
                name_span,
                captured,
            } => {
                expr.kind = self.callables.reference(
                    self.functions.get(name.as_str()).copied(),
                    name,
                    *name_span,
                    *captured,
                )?;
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
                self.expr(then_value)?;
                self.expr(else_value)?;
            }
            ExprKind::Match { value, arms } => {
                let mut statement = Stmt {
                    kind: StmtKind::Match {
                        value: *value.clone(),
                        arms: arms.clone(),
                    },
                    span: expr.span,
                };
                self.statement(&mut statement)?;
                let StmtKind::Match {
                    value: new_value,
                    arms: new_arms,
                } = statement.kind
                else {
                    unreachable!()
                };
                **value = new_value;
                *arms = new_arms;
            }
            ExprKind::GenericCall(call) => {
                for argument in &mut call.arguments {
                    self.expr(argument)?;
                }
                if call.name == "array_repeat" {
                    let [GenericArgument::Type(ty)] = call.generic_arguments.as_mut_slice() else {
                        return Err(Diagnostic::new(
                            "array_repeat requires exactly one explicit element type",
                            expr.span,
                        ));
                    };
                    self.ty(ty)?;
                    self.array_length_uses
                        .extend(crate::array_lengths::resolve_type(self.source, ty)?);
                    self.types.push(ty.clone());
                    return Ok(());
                }
                let name = self.instantiate(call, expr.span, false)?;
                expr.kind = ExprKind::Call {
                    name,
                    name_span: call.name_span,
                    arguments: std::mem::take(&mut call.arguments),
                };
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
                for field in fields {
                    self.expr(&mut field.value)?;
                }
            }
            ExprKind::Call {
                name,
                name_span,
                arguments,
            } => {
                for arg in arguments.iter_mut() {
                    self.expr(arg)?;
                }
                if name == "invoke" && !self.functions.contains_key("invoke") {
                    let ty = arguments.first().and_then(|arg| self.evidence(arg));
                    *name = self.callables.invoke(
                        ty,
                        arguments.len(),
                        expr.span,
                        &mut self.evidence,
                    )?;
                } else if self.templates.contains_key(name) {
                    let generic_arguments = self.infer_call(name, arguments, *name_span)?;
                    let call = GenericCall {
                        name: name.clone(),
                        name_span: *name_span,
                        generic_arguments,
                        arguments: std::mem::take(arguments),
                    };
                    *name = self.instantiate(&call, expr.span, true)?;
                    *arguments = call.arguments;
                }
            }
            ExprKind::Array(arguments) => {
                for argument in arguments {
                    self.expr(argument)?;
                }
            }
            ExprKind::Unary { value, .. } | ExprKind::FieldAccess { base: value, .. } => {
                self.expr(value)?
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
