//! Represent a function by an enum tag and its captured values. Only functions explicitly
//! referenced in the program enter the dispatch table. No machine addresses
//! are part of the value passed between Cerune functions.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Callables {
    signatures: BTreeMap<String, Signature>,
    calls: Vec<(String, Span)>,
    arguments: Vec<CallbackArgument>,
}

struct CallbackArgument {
    function: String,
    index: usize,
    ty: TypeRef,
    span: Span,
}

impl Expander<'_> {
    // The body may still be pending when the caller needs the exact signature.
    // Resolve just the inputs and result, using the template's own parameters.
    pub(super) fn specialized_reference(
        &mut self,
        template: &FunctionDefinition,
        name: &str,
        span: Span,
        substitutions: &mut HashMap<String, Argument>,
    ) -> Result<ExprKind, Diagnostic> {
        let mut parameters = template.parameters.clone();
        let mut result = template.return_type.clone();
        std::mem::swap(&mut self.substitutions, substitutions);
        for p in &mut parameters {
            self.ty(&mut p.type_ref)?;
        }
        if let ReturnTypeRef::Value(ty) = &mut result {
            self.ty(ty)?;
        }
        std::mem::swap(&mut self.substitutions, substitutions);
        let header = FunctionHeader {
            external: template.external.is_some(),
            generic_parameters: &[],
            parameters: Cow::Owned(parameters),
            return_type: Cow::Owned(result),
        };
        self.callables.reference(Some(&header), name, span, 0)
    }

    // Check only the selected record or variant. An update inherits omitted
    // fields from its base, and a default also supplies a missing callback.
    pub(super) fn callback_fields(
        &mut self,
        name: &str,
        values: &[FieldValue],
        update: bool,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Some((_, _, fields)) = self.field_declarations(name) else {
            return Ok(());
        };
        for field in fields {
            if !matches!(field.type_ref.kind, TypeRefKind::Function { .. }) {
                continue;
            }
            let Some(value) = values.iter().find(|v| v.name == field.name) else {
                if !update && field.default.is_none() {
                    let (owner, variant) = name.split_at(name.find("::").unwrap_or(name.len()));
                    let ty = self.evidence.display_name(owner, span);
                    return Err(Diagnostic::new(
                        format!("missing field `{}` for type `{ty}{variant}`", field.name),
                        span,
                    ));
                }
                continue;
            };
            if let Some(actual) = self.value_type(&value.value)?
                && let Some(expected) = self.field_type(name, &field.name)?
            {
                self.callables.check_callback(
                    "field",
                    &field.name,
                    &expected,
                    &actual,
                    value.value.span,
                    &self.evidence,
                )?;
            }
        }
        Ok(())
    }

    // The caller's bindings are still in scope here. A forward declaration or
    // pending specialization may not have concrete parameter types until finish.
    pub(super) fn callback_arguments(
        &mut self,
        declaration: &str,
        function: &str,
        arguments: &[Expr],
    ) -> Result<(), Diagnostic> {
        let Some(header) = self.functions.get(declaration) else {
            return Ok(());
        };
        if arguments.len() != header.parameters.len()
            || !header
                .parameters
                .iter()
                .any(|p| matches!(p.type_ref.kind, TypeRefKind::Function { .. }))
        {
            return Ok(());
        }
        for (index, arg) in arguments.iter().enumerate() {
            if matches!(
                self.functions[declaration].parameters[index].type_ref.kind,
                TypeRefKind::Function { .. }
            ) && let Some(ty) = self.value_type(arg)?
            {
                self.callables.arguments.push(CallbackArgument {
                    function: function.to_owned(),
                    index,
                    ty,
                    span: arg.span,
                });
            }
        }
        Ok(())
    }
}

pub(super) struct Signature {
    span: Span,
    pub(super) inputs: Vec<String>,
    pub(super) output: Option<String>,
    targets: BTreeMap<String, Target>,
}

struct Target {
    span: Span,
    captures: Vec<FieldDefinition>,
}

// Tuples and applied record/enum types acquire names during specialization.
// Other signature components can already be checked in an alias declaration.
pub(crate) fn check_callable_value(ty: &TypeRef) -> Result<(), Diagnostic> {
    if matches!(&ty.kind, TypeRefKind::Applied(_)) {
        return Ok(());
    }
    value_name(ty).map(|_| ())
}

fn value_name(ty: &TypeRef) -> Result<&str, Diagnostic> {
    if let TypeRefKind::Named(name) = &ty.kind
        && !name.starts_with("$fn_")
    {
        return Ok(name);
    }
    Err(Diagnostic::new(
        "function values require numeric, bool or string values, tuples, records or enums as arguments and results",
        ty.span,
    ))
}

// Length-prefix named values so one argument A_B cannot match two
// arguments A and B. Preserve existing identifiers for scalar signatures.
fn component(name: &str) -> String {
    if Type::from_name(name).is_some() {
        name.to_owned()
    } else {
        format!("${}_{name}", name.len())
    }
}

pub(crate) fn signature_name<'a>(
    inputs: impl Iterator<Item = &'a str>,
    output: Option<&str>,
) -> String {
    format!(
        "$fn_{}_to_{}",
        inputs.map(component).collect::<Vec<_>>().join("_"),
        output.map(component).unwrap_or_else(|| "void".into())
    )
}

fn check_capture(ty: &TypeRef) -> Result<(), Diagnostic> {
    if let TypeRefKind::Named(name) = &ty.kind
        && Type::from_name(name).is_some()
    {
        return Ok(());
    }
    Err(Diagnostic::new(
        "captures require numeric, bool or string values",
        ty.span,
    ))
}

fn named(name: &str, span: Span) -> TypeRef {
    TypeRef {
        kind: TypeRefKind::Named(name.to_owned()),
        span,
    }
}

impl Callables {
    pub(super) fn has(&self, name: &str) -> bool {
        self.signatures.contains_key(name)
    }

    pub(super) fn lookup(&self, name: &str) -> Option<&Signature> {
        self.signatures.get(name)
    }

    pub(super) fn input(&self, callee: &TypeRef, index: usize, span: Span) -> Option<TypeRef> {
        let TypeRefKind::Named(key) = &callee.kind else {
            return None;
        };
        self.lookup(key)?.inputs.get(index).map(|n| named(n, span))
    }

    pub(super) fn signature<'a>(
        &mut self,
        parameters: impl Iterator<Item = &'a TypeRef>,
        result: &ReturnTypeRef,
        span: Span,
    ) -> Result<String, Diagnostic> {
        let signature = Signature::new(parameters, result, span)?;
        let name = signature_name(
            signature.inputs.iter().map(String::as_str),
            signature.output.as_deref(),
        );
        self.signatures.entry(name.clone()).or_insert(signature);
        Ok(name)
    }

    pub(super) fn reference(
        &mut self,
        definition: Option<&FunctionHeader<'_>>,
        name: &str,
        span: Span,
        captured: usize,
    ) -> Result<ExprKind, Diagnostic> {
        let target = definition
            .ok_or_else(|| Diagnostic::new(format!("unknown function `{name}`"), span))?;
        if !target.generic_parameters.is_empty() {
            return Err(Diagnostic::new(
                "expected a concrete Cerune function, specify all generic arguments with `fn name::<...>`",
                span,
            ));
        }
        if name == "main" || target.external || target.parameters.iter().any(|p| p.borrow.is_some())
        {
            return Err(Diagnostic::new(
                "expected a concrete Cerune function with value parameters other than main",
                span,
            ));
        }
        let (captured, inputs) = target
            .parameters
            .split_at_checked(captured)
            .ok_or_else(|| Diagnostic::new("invalid capture count", span))?;
        let mut captures = Vec::with_capacity(captured.len());
        let mut fields = Vec::with_capacity(captured.len());
        for (i, p) in captured.iter().enumerate() {
            check_capture(&p.type_ref)?;
            let field = format!("$capture_{i}");
            captures.push(FieldDefinition {
                name: field.clone(),
                name_span: p.name_span,
                type_ref: p.type_ref.clone(),
                default: None,
                span: p.span,
            });
            fields.push(FieldValue {
                name: field,
                name_span: p.name_span,
                value: Expr {
                    kind: ExprKind::Variable(p.name.clone()),
                    span: p.name_span,
                },
                span: p.span,
                generated: false,
            });
        }
        let key = self.signature(
            inputs.iter().map(|p| &p.type_ref),
            &target.return_type,
            span,
        )?;
        self.signatures
            .get_mut(&key)
            .unwrap()
            .targets
            .entry(name.to_owned())
            .or_insert(Target { span, captures });
        // match expands to nested conditions. Keep generated depth within the parser's limit.
        let limit = crate::parser::MAX_SYNTAX_NESTING;
        if self.signatures[&key].targets.len() > limit {
            return Err(Diagnostic::new(
                format!("at most {limit} function targets per signature can be taken as values"),
                span,
            ));
        }
        Ok(ExprKind::Construct {
            type_name: format!("{key}::{name}"),
            type_name_span: span,
            type_arguments: vec![],
            base: None,
            fields,
        })
    }

    // Each call gets its own source span. Evaluate the target and arguments
    // as ordinary call operands before testing the tag.
    pub(super) fn invoke(
        &mut self,
        ty: Option<TypeRef>,
        count: usize,
        span: Span,
        evidence: &mut infer::Evidence,
    ) -> Result<String, Diagnostic> {
        let Some(TypeRef {
            kind: TypeRefKind::Named(key),
            ..
        }) = ty
        else {
            return Err(Diagnostic::new(
                "invoke requires a function value with a known signature",
                span,
            ));
        };
        let Some(sig) = self.signatures.get(&key) else {
            return Err(Diagnostic::new(
                "invoke expects a function value as its first argument",
                span,
            ));
        };
        if count != 1 + sig.inputs.len() {
            return Err(Diagnostic::new(
                format!(
                    "invoke requires {} arguments after the function value",
                    sig.inputs.len()
                ),
                span,
            ));
        }
        let name = dispatch_name(self.calls.len());
        if let Some(result) = &sig.output {
            evidence.result(
                &name,
                &ReturnTypeRef::Value(named(result, span)),
                &HashMap::new(),
            );
        }
        self.calls.push((key, span));
        Ok(name)
    }

    fn check_arguments(
        &self,
        program: &Program,
        evidence: &infer::Evidence,
    ) -> Result<(), Diagnostic> {
        if self.arguments.is_empty() {
            return Ok(());
        }
        let parameters: HashMap<_, _> = program
            .items
            .iter()
            .filter_map(|item| match item {
                Item::FunctionDefinition(f) => Some((&f.name, &f.parameters)),
                _ => None,
            })
            .collect();
        for arg in &self.arguments {
            let parameter = &parameters[&arg.function][arg.index];
            self.check_callback(
                "argument",
                &parameter.name,
                &parameter.type_ref,
                &arg.ty,
                arg.span,
                evidence,
            )?;
        }
        Ok(())
    }

    fn check_callback(
        &self,
        kind: &str,
        name: &str,
        expected: &TypeRef,
        actual: &TypeRef,
        span: Span,
        evidence: &infer::Evidence,
    ) -> Result<(), Diagnostic> {
        if expected.kind != actual.kind {
            return Err(Diagnostic::new(
                format!(
                    "{kind} `{name}` expects {}, found {}",
                    self.describe(expected, evidence, span),
                    self.describe(actual, evidence, span)
                ),
                span,
            ));
        }
        Ok(())
    }

    fn describe(&self, ty: &TypeRef, evidence: &infer::Evidence, at: Span) -> String {
        let TypeRefKind::Named(name) = &ty.kind else {
            return type_key(ty);
        };
        self.lookup(name).map_or_else(
            || evidence.display_name(name, at),
            |sig| sig.describe(evidence, at),
        )
    }

    pub(super) fn finish(
        self,
        program: &mut Program,
        evidence: &infer::Evidence,
    ) -> Result<(), Diagnostic> {
        // A bad argument can leave the requested signature without a target.
        // Point to that argument first, even if another expression supplies one.
        self.check_arguments(program, evidence)?;
        for (name, sig) in &self.signatures {
            if sig.targets.is_empty() {
                return Err(Diagnostic::new(
                    format!(
                        "no function value matches {} in this program",
                        sig.describe(evidence, sig.span)
                    ),
                    sig.span,
                ));
            }
            let variants = sig
                .targets
                .iter()
                .map(|(name, target)| VariantDefinition {
                    name: name.clone(),
                    name_span: target.span,
                    fields: target.captures.clone(),
                    span: target.span,
                })
                .collect();
            program.items.push(Item::TypeDefinition(TypeDefinition {
                generic_parameters: vec![],
                variants: Some(variants),
                name: name.clone(),
                name_span: sig.span,
                fields: vec![],
                span: sig.span,
            }));
        }
        let mut remaining = 65_536usize;
        for (id, (key, span)) in self.calls.iter().enumerate() {
            let sig = &self.signatures[key];
            let size = sig.targets.values().fold(0usize, |size, target| {
                size.saturating_add(sig.inputs.len() + 1)
                    .saturating_add(target.captures.len())
            });
            remaining = remaining.checked_sub(size).ok_or_else(|| {
                Diagnostic::new(
                    "function value dispatch expansion exceeds 65536 target and argument entries",
                    *span,
                )
            })?;
            program
                .items
                .push(Item::FunctionDefinition(sig.dispatch(id, key, *span)));
        }
        Ok(())
    }
}

pub(crate) fn dispatch_name(id: usize) -> String {
    format!("$invoke_{id}")
}

impl Signature {
    pub(super) fn describe(&self, evidence: &infer::Evidence, at: Span) -> String {
        let inputs = self
            .inputs
            .iter()
            .map(|n| evidence.display_name(n, at))
            .collect::<Vec<_>>();
        let output = self
            .output
            .as_deref()
            .map_or_else(|| "void".into(), |n| evidence.display_name(n, at));
        format!("fn({}) -> {output}", inputs.join(", "))
    }

    // A tuple literal may need its sibling callback's input type before
    // expansion. Reading the signature must not register a dispatch target.
    pub(super) fn new<'a>(
        parameters: impl Iterator<Item = &'a TypeRef>,
        result: &ReturnTypeRef,
        span: Span,
    ) -> Result<Self, Diagnostic> {
        let inputs = parameters
            .map(|ty| value_name(ty).map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()?;
        let output = match result {
            ReturnTypeRef::Void(_) => None,
            ReturnTypeRef::Value(ty) => Some(value_name(ty)?.to_owned()),
        };
        Ok(Self {
            span,
            inputs,
            output,
            targets: BTreeMap::new(),
        })
    }

    fn dispatch(&self, id: usize, key: &str, span: Span) -> FunctionDefinition {
        let parameters: Vec<_> = std::iter::once(key)
            .chain(self.inputs.iter().map(String::as_str))
            .enumerate()
            .map(|(i, ty)| Parameter {
                borrow: None,
                name: format!("$arg_{i}"),
                name_span: span,
                type_ref: named(ty, span),
                span,
            })
            .collect();
        let read = |p: &Parameter| Expr {
            kind: ExprKind::Variable(p.name.clone()),
            span,
        };
        let arms = self
            .targets
            .iter()
            .map(|(name, target)| {
                let mut fields = Vec::new();
                let mut arguments = Vec::new();
                for capture in &target.captures {
                    fields.push(PatternField {
                        name: capture.name.clone(),
                        name_span: capture.name_span,
                        binding: TuplePatternItem::Name(capture.name.clone(), capture.name_span),
                    });
                    arguments.push(Expr {
                        kind: ExprKind::Variable(capture.name.clone()),
                        span: capture.name_span,
                    });
                }
                arguments.extend(parameters[1..].iter().map(read));
                let call = Expr {
                    kind: ExprKind::Call {
                        name: name.clone(),
                        name_span: span,
                        arguments,
                    },
                    span,
                };
                let kind = if self.output.is_some() {
                    StmtKind::Return { value: Some(call) }
                } else {
                    StmtKind::Call { value: call }
                };
                MatchArm {
                    guard: None,
                    result: None,
                    variant: format!("{key}::{name}"),
                    variant_span: span,
                    type_arguments: vec![],
                    fields,
                    body: vec![Stmt { kind, span }],
                    span,
                }
            })
            .collect();
        let value = read(&parameters[0]);
        FunctionDefinition {
            is_const: false,
            name: dispatch_name(id),
            name_span: span,
            external: None,
            generic_parameters: vec![],
            parameters,
            return_type: self.output.as_ref().map_or(ReturnTypeRef::Void(span), |n| {
                ReturnTypeRef::Value(named(n, span))
            }),
            body: vec![Stmt {
                kind: StmtKind::Match { value, arms },
                span,
            }],
            span,
        }
    }
}
