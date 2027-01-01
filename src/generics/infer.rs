//! Find evidence for omitted generic arguments before expanding a call.
//! Ordinary semantic checking still validates every argument against the
//! resulting signature, including literals whose type depends on context.
use super::{Argument, Expander, callable::Signature, type_key};
use crate::{ast::*, diagnostic::Diagnostic, source::Span};
use std::collections::HashMap;

// Only declared or otherwise decisive types participate in generic inference.
// A default for an unsuffixed local can still type a later tuple element.
pub(super) enum LocalType {
    Known(TypeRef),
    Default(TypeRef),
}

#[derive(Default)]
pub(super) struct Evidence {
    // None masks an outer declaration when the inner type is not yet known.
    pub scopes: Vec<HashMap<String, Option<LocalType>>>,
    pub applications: super::Applications,
    pub constants: HashMap<String, TypeRef>,
    results: HashMap<String, TypeRef>,
}
impl Evidence {
    pub(super) fn display_name(&self, name: &str, at: Span) -> String {
        super::display_name(&self.applications, name, at)
    }

    pub fn bind(&mut self, name: &str, ty: Option<TypeRef>) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_owned(), ty.map(LocalType::Known));
        }
    }
    pub fn bind_default(&mut self, name: &str, ty: Option<TypeRef>) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_owned(), ty.map(LocalType::Default));
        }
    }
    pub fn local_type(&self, name: &str) -> Option<TypeRef> {
        match self.scopes.iter().rev().find_map(|s| s.get(name))? {
            Some(LocalType::Known(t) | LocalType::Default(t)) => Some(t.clone()),
            None => None,
        }
    }
    pub fn result(
        &mut self,
        name: &str,
        ret: &ReturnTypeRef,
        bindings: &HashMap<String, Argument>,
    ) {
        if let ReturnTypeRef::Value(ty) = ret {
            let TypeRefKind::Named(n) = &ty.kind else {
                if matches!(
                    ty.kind,
                    TypeRefKind::Array { .. }
                        | TypeRefKind::ArrayConstant { .. }
                        | TypeRefKind::DynamicArray { .. }
                ) {
                    self.results.insert(name.to_owned(), ty.clone());
                }
                return;
            };
            let ty = match bindings.get(n) {
                Some(Argument::Type(t)) => t,
                Some(Argument::Length(_)) => return,
                None => ty,
            };
            self.results.insert(name.to_owned(), ty.clone());
        }
    }
}

fn borrowed_kind(kind: TypeRefKind, whole: bool) -> Option<TypeRefKind> {
    match kind {
        TypeRefKind::Array { element, .. }
        | TypeRefKind::ArrayConstant { element, .. }
        | TypeRefKind::DynamicArray { element } => Some(TypeRefKind::DynamicArray { element }),
        ty @ TypeRefKind::Named(_) if whole => Some(ty),
        _ => None,
    }
}

impl Expander<'_> {
    // Use the owner's declaration even if it occurs later in the file. Substitutions
    // belong to that type (e.g. Cell<u8>), not the function reading its field.
    fn field_evidence(&self, owner: &str, field: &str) -> Option<TypeRefKind> {
        use TypeRefKind as K;
        let (name, args) = match self.evidence.applications.types.get(owner) {
            Some((name, args)) => (name.as_str(), args.as_slice()),
            None => (owner, &[][..]),
        };
        if name == TUPLE {
            let index: usize = field.strip_prefix('_')?.parse().ok()?;
            return Some(args.get(index)?.kind.clone());
        }
        let decl = self.declared_types.get(name)?;
        let mut ty = decl
            .fields
            .iter()
            .find(|f| f.name == field)?
            .type_ref
            .clone();
        let mut leaf = &mut ty.kind;
        while let K::Array { element, .. }
        | K::ArrayConstant { element, .. }
        | K::DynamicArray { element } = leaf
        {
            leaf = &mut element.kind;
        }
        // Only expansion can assign an identity to a function or applied type.
        let K::Named(n) = leaf else {
            return None;
        };
        if let Some(i) = decl.generic_parameters.iter().position(|p| p.name == *n) {
            *leaf = args.get(i)?.kind.clone();
        }
        Some(ty.kind)
    }

    pub(super) fn evidence(&self, e: &Expr) -> Option<TypeRef> {
        use ExprKind as E;
        let kind = match &e.kind {
            E::Variable(name) => {
                let local = self.evidence.scopes.iter().rev().find_map(|s| s.get(name));
                let ty = match local {
                    Some(Some(LocalType::Known(ty))) => ty,
                    Some(_) => return None,
                    None => self.evidence.constants.get(name)?,
                };
                ty.kind.clone()
            }
            // An expected type can come from the caller or a sibling argument.
            // Within an if expression only the first arm can supply that type.
            E::Conditional { then_value, .. } => self.evidence(then_value)?.kind,
            E::Logical { .. }
            | E::Boolean(_)
            | E::Unary {
                op: UnaryOp::Not, ..
            }
            | E::Binary {
                op:
                    BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual,
                ..
            } => TypeRefKind::Named("bool".into()),
            E::String(_) => TypeRefKind::Named("string".into()),
            E::Integer(n) => TypeRefKind::Named(n.explicit_type()?.name().into()),
            E::Float {
                explicit_type: Some(Type::F32),
                ..
            } => TypeRefKind::Named("f32".into()),
            E::Float {
                explicit_type: Some(Type::F64),
                ..
            } => TypeRefKind::Named("f64".into()),
            E::Convert { target, .. } => target.kind.clone(),
            E::Construct { type_name, .. } => TypeRefKind::Named(
                type_name
                    .rsplit_once("::")
                    .map_or(type_name.as_str(), |(ty, _)| ty)
                    .to_owned(),
            ),
            E::Unary { value, .. } => self.evidence(value)?.kind,
            E::Array(items) => {
                let ty = items.iter().find_map(|item| self.evidence(item))?;
                TypeRefKind::Array {
                    element: Box::new(ty),
                    length: items.len(),
                }
            }
            E::GenericCall(call) if call.is_array_constructor() => {
                let [GenericArgument::Type(element)] = call.generic_arguments.as_slice() else {
                    return None;
                };
                TypeRefKind::DynamicArray {
                    element: Box::new(element.clone()),
                }
            }
            // A copy preserves known element types. Do not infer a type from
            // an untyped numeric literal or from the item appended at the end.
            E::Call {
                name, arguments, ..
            } if is_array_copy(name) => {
                let source = self.evidence(arguments.first()?)?;
                TypeRefKind::DynamicArray {
                    element: Box::new(super::tuples::element_type(source)?),
                }
            }
            E::Call { name, .. } => self.evidence.results.get(name)?.kind.clone(),
            E::BorrowSlice(slice) => {
                borrowed_kind(self.evidence(&slice.source)?.kind, slice.bounds.is_none())?
            }
            E::FieldAccess {
                base, field_name, ..
            } => {
                let TypeRefKind::Named(owner) = self.evidence(base)?.kind else {
                    return None;
                };
                self.field_evidence(&owner, field_name)?
            }
            E::Index { base, .. } => match self.evidence(base)?.kind {
                TypeRefKind::Array { element, .. }
                | TypeRefKind::DynamicArray { element }
                | TypeRefKind::ArrayConstant { element, .. } => element.kind,
                _ => return None,
            },
            _ => return None,
        };
        Some(TypeRef { kind, span: e.span })
    }

    // A selected field may name a type such as Bag<T> that the expander
    // has yet to instantiate. Use its declared type for deeper projections.
    // Never turn the default of an unsuffixed literal into type evidence.
    pub(super) fn resolved_evidence(&mut self, expr: &Expr) -> Result<Option<TypeRef>, Diagnostic> {
        if let Some(known) = self.evidence(expr) {
            return Ok(Some(known));
        }
        let ExprKind::BorrowSlice(slice) = &expr.kind else {
            let mut root = expr;
            while let ExprKind::Index { base, .. } = &root.kind {
                root = base;
            }
            return if matches!(root.kind, ExprKind::FieldAccess { .. }) {
                self.value_type(expr)
            } else {
                Ok(None)
            };
        };
        Ok(self.resolved_evidence(&slice.source)?.and_then(|ty| {
            borrowed_kind(ty.kind, slice.bounds.is_none()).map(|kind| TypeRef {
                kind,
                span: expr.span,
            })
        }))
    }

    // A nested call may return the callback that supplies a tuple's element
    // types. Resolve those calls first, keeping the argument order in the AST.
    fn inferred_arguments(
        &mut self,
        name: &str,
        args: &mut [Expr],
    ) -> Result<Vec<Option<TypeRef>>, Diagnostic> {
        let mut pending = Vec::new();
        let mut known = Vec::with_capacity(args.len());
        for (i, arg) in args.iter_mut().enumerate() {
            if super::tuples::needs_context(arg) {
                self.tuple_references(arg)?;
                pending.push(i);
                known.push(None);
            } else {
                self.expr(arg)?;
                let mut ty = self.resolved_evidence(arg)?;
                // An inferred match may carry a definite function signature.
                // Preserve the rule that default numeric types supply no evidence.
                if ty.is_none()
                    && matches!(
                        arg.kind,
                        ExprKind::Match { .. }
                            | ExprKind::Variable(_)
                            | ExprKind::Conditional { .. }
                            | ExprKind::FieldAccess { .. }
                            | ExprKind::Index { .. }
                    )
                {
                    ty = self.value_type(arg)?.filter(
                        |ty| matches!(&ty.kind, TypeRefKind::Named(n) if self.callables.has(n)),
                    );
                }
                known.push(ty);
            }
        }
        if !pending.is_empty() {
            let types = self.tuple_call_hints(name, args, &known)?;
            for i in pending {
                let f = &self.functions[name];
                if let Some(p) = f.parameters.get(i) {
                    self.inferred_argument(
                        &mut args[i],
                        &p.type_ref.clone(),
                        f.generic_parameters,
                        &types,
                    )?;
                } else {
                    self.expr(&mut args[i])?;
                }
                known[i] = self.evidence(&args[i]);
            }
        }
        Ok(known)
    }

    // A tuple can pair a bare literal with the very function that fixes its type,
    // e.g. (200, fn id::<u8>). Resolve the function once, leaving the two operands
    // in their original positions for evaluation.
    fn tuple_references(&mut self, expr: &mut Expr) -> Result<(), Diagnostic> {
        match &mut expr.kind {
            ExprKind::Construct {
                type_name, fields, ..
            } if type_name == TUPLE => {
                for field in fields {
                    self.tuple_references(&mut field.value)?;
                }
            }
            ExprKind::FunctionRef { .. } => self.expr(expr)?,
            _ => {}
        }
        Ok(())
    }

    // Look through tuple patterns before assigning defaults to bare integers.
    // This pass only reads evidence. Ordinary inference still checks the
    // expanded arguments, including disagreements between explicit suffixes.
    fn tuple_call_hints(
        &self,
        name: &str,
        args: &[Expr],
        known: &[Option<TypeRef>],
    ) -> Result<Vec<Option<GenericArgument>>, Diagnostic> {
        let f = self.templates[name];
        let mut candidates = Candidates {
            parameters: &f.generic_parameters,
            found: HashMap::new(),
            callables: &self.callables,
        };
        let mut literals = HashMap::<&str, Vec<&Expr>>::new();
        for ((p, arg), ty) in f.parameters.iter().zip(args).zip(known) {
            if let Some(mut ty) = ty.clone() {
                crate::array_lengths::resolve_type(self.source, &mut ty)?;
                candidates.collect(&p.type_ref, &ty, arg.span, &self.evidence)?;
            } else {
                self.literal_evidence(&mut candidates, &p.type_ref, arg)?;
            }
            if let TypeRefKind::Named(n) = &p.type_ref.kind
                && matches!(&arg.kind, ExprKind::Construct { type_name, .. } if type_name == TUPLE)
            {
                literals.entry(n).or_default().push(arg);
            }
        }
        // Each type parameter can denote an entire tuple. Use explicit types
        // from all its arguments before applying numeric defaults.
        for (name, values) in literals {
            if !candidates.found.contains_key(name)
                && let Some(ty) = self.shared_tuple_type(&values)
            {
                candidates
                    .found
                    .insert(name.to_owned(), GenericArgument::Type(ty));
            }
        }
        Ok(f.generic_parameters
            .iter()
            .map(|p| candidates.found.remove(&p.name))
            .collect())
    }

    fn literal_evidence(
        &self,
        candidates: &mut Candidates<'_>,
        pattern: &TypeRef,
        arg: &Expr,
    ) -> Result<(), Diagnostic> {
        if let ExprKind::Construct {
            type_name, fields, ..
        } = &arg.kind
            && type_name == TUPLE
        {
            if let TypeRefKind::Applied(a) = &pattern.kind
                && a.name == TUPLE
            {
                for (p, item) in a.arguments.iter().zip(fields) {
                    self.literal_evidence(candidates, p, &item.value)?;
                }
            }
        } else if let Some(mut known) = self.literal_type(arg) {
            crate::array_lengths::resolve_type(self.source, &mut known)?;
            candidates.collect(pattern, &known, arg.span, &self.evidence)?;
        } else {
            candidates.array_length(pattern, arg)?;
        }
        Ok(())
    }

    pub(super) fn infer_call(
        &mut self,
        name: &str,
        args: &mut [Expr],
        span: Span,
    ) -> Result<Vec<GenericArgument>, Diagnostic> {
        let types = self.inferred_arguments(name, args)?;
        let d = self.templates[name];
        if args.len() != d.parameters.len() {
            return Err(Diagnostic::new(
                format!("{name} requires {} arguments", d.parameters.len()),
                span,
            ));
        }
        let mut candidates = Candidates {
            parameters: &d.generic_parameters,
            found: HashMap::new(),
            callables: &self.callables,
        };
        for ((p, arg), ty) in d.parameters.iter().zip(args).zip(types) {
            if let Some(mut known) = ty {
                crate::array_lengths::resolve_type(self.source, &mut known)?;
                candidates.collect(&p.type_ref, &known, arg.span, &self.evidence)?;
            } else {
                candidates.array_length(&p.type_ref, arg)?;
            }
        }
        d.generic_parameters
            .iter()
            .map(|p| {
                candidates.found.remove(&p.name).ok_or_else(|| {
                    let missing = &p.name;
                    let why = format!("cannot infer {missing}");
                    Diagnostic::new(
                        format!(
                            "generic function {name} requires explicit ::<...> arguments: {why}"
                        ),
                        span,
                    )
                })
            })
            .collect()
    }
}

struct Candidates<'a> {
    parameters: &'a [GenericParameter],
    found: HashMap<String, GenericArgument>,
    callables: &'a super::callable::Callables,
}
impl Candidates<'_> {
    fn record(&mut self, name: &str, arg: GenericArgument, span: Span) -> Result<(), Diagnostic> {
        use GenericArgument as G;
        if !self
            .parameters
            .iter()
            .any(|p| p.name == name && p.length == matches!(arg, G::Length { .. }))
        {
            return Ok(());
        }
        if let Some(first) = self.found.get(name) {
            let describe = |a: &G| match a {
                G::Type(t) => type_key(t),
                G::Length { value, .. } => value.to_string(),
            };
            let (a, b) = (describe(first), describe(&arg));
            if a != b {
                return Err(Diagnostic::new(
                    format!("conflicting arguments for {name}: {a} and {b}"),
                    span,
                ));
            }
        } else {
            self.found.insert(name.to_owned(), arg);
        }
        Ok(())
    }

    // Even without element types, an array literal determines its length.
    fn array_length(&mut self, pattern: &TypeRef, arg: &Expr) -> Result<(), Diagnostic> {
        if let ExprKind::Array(items) = &arg.kind
            && !items.is_empty()
            && let TypeRefKind::ArrayConstant { constant, .. } = &pattern.kind
        {
            self.record(
                &constant.name,
                GenericArgument::Length {
                    value: items.len(),
                    span: arg.span,
                },
                arg.span,
            )?;
        }
        Ok(())
    }

    fn callback(
        &mut self,
        pattern: &TypeRef,
        actual: &Signature,
        span: Span,
        env: &Evidence,
    ) -> Result<(), Diagnostic> {
        let TypeRefKind::Function { parameters, result } = &pattern.kind else {
            return Ok(());
        };
        if parameters.len() != actual.inputs.len()
            || parameters.iter().zip(&actual.inputs).any(|(p, input)| {
                super::CallableMode::of(p.borrow.is_some(), &p.type_ref).0 != input.mode
            })
            || matches!(result.as_ref(), ReturnTypeRef::Value(_)) != actual.output.is_some()
        {
            // Signature mismatches are decisive even when the callback is
            // the only source of evidence for one of the type parameters.
            return Err(Diagnostic::new(
                format!(
                    "expected {}, found {}",
                    super::type_spelling(pattern, &mut |name| env.display_name(name, span)),
                    actual.describe(env, span)
                ),
                span,
            ));
        }
        let concrete = |name: &str| TypeRef {
            kind: TypeRefKind::Named(name.to_owned()),
            span,
        };
        for (parameter, input) in parameters.iter().zip(&actual.inputs) {
            self.collect(&parameter.type_ref, &input.type_ref(span), span, env)?;
        }
        if let (ReturnTypeRef::Value(ty), Some(output)) = (result.as_ref(), &actual.output) {
            self.collect(ty, &concrete(output), span, env)?;
        }
        Ok(())
    }

    fn collect(
        &mut self,
        pattern: &TypeRef,
        actual: &TypeRef,
        span: Span,
        env: &Evidence,
    ) -> Result<(), Diagnostic> {
        use TypeRefKind as K;
        match (&pattern.kind, &actual.kind) {
            (K::Named(n), _) => self.record(
                n,
                GenericArgument::Type(TypeRef {
                    kind: actual.kind.clone(),
                    span,
                }),
                span,
            )?,
            (K::ArrayConstant { element, constant }, K::Array { element: t, length }) => {
                self.record(
                    &constant.name,
                    GenericArgument::Length {
                        value: *length,
                        span,
                    },
                    span,
                )?;
                self.collect(element, t, span, env)?;
            }
            (K::Array { element, .. }, K::Array { element: t, .. })
            | (K::DynamicArray { element }, K::DynamicArray { element: t }) => {
                self.collect(element, t, span, env)?
            }
            (K::Function { .. }, K::Named(n)) => {
                if let Some(signature) = self.callables.lookup(n) {
                    self.callback(pattern, signature, span, env)?;
                }
            }
            (K::Applied(expected), K::Named(n)) => {
                if let Some((template, arguments)) = env.applications.types.get(n)
                    && expected.name == *template
                {
                    for (p, a) in expected.arguments.iter().zip(arguments) {
                        self.collect(p, a, span, env)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
