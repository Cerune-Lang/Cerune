//! Tuples share the representation and ownership rules of product types.
//! During expansion the ordered element types identify each anonymous product.
use super::*;

#[derive(Default)]
pub(super) struct Tuples {
    keys: HashMap<Vec<String>, usize>,
    pub(super) definitions: Vec<TypeDefinition>,
    next_binding: usize,
}

impl Tuples {
    pub(super) fn has(&self, name: &str) -> bool {
        name.strip_prefix("$tuple_")
            .and_then(|id| id.parse::<usize>().ok())
            .is_some_and(|id| id < self.definitions.len())
    }
}

fn named(name: &str, span: Span) -> TypeRef {
    TypeRef {
        kind: TypeRefKind::Named(name.to_owned()),
        span,
    }
}

fn variable(name: &str, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Variable(name.to_owned()),
        span,
    }
}

pub(super) fn contains_tuple(ty: &TypeRef) -> bool {
    match &ty.kind {
        TypeRefKind::Named(n) => is_tuple_type(n),
        TypeRefKind::Applied(a) => a.name == TUPLE || a.arguments.iter().any(contains_tuple),
        TypeRefKind::Array { element, .. }
        | TypeRefKind::ArrayConstant { element, .. }
        | TypeRefKind::DynamicArray { element } => contains_tuple(element),
        TypeRefKind::Function { .. } => false,
    }
}

fn array_leaf(ty: &TypeRef) -> &TypeRefKind {
    let mut leaf = &ty.kind;
    while let TypeRefKind::Array { element, .. }
    | TypeRefKind::DynamicArray { element }
    | TypeRefKind::ArrayConstant { element, .. } = leaf
    {
        leaf = &element.kind;
    }
    leaf
}

pub(super) fn element_type(ty: TypeRef) -> Option<TypeRef> {
    match ty.kind {
        TypeRefKind::Array { element, .. }
        | TypeRefKind::ArrayConstant { element, .. }
        | TypeRefKind::DynamicArray { element } => Some(*element),
        _ => None,
    }
}

// A missing argument matters only to parameter types that mention it.
// For example, in mix<T, U>(pair: T, other: U), T can already be known
// from a callback while U still needs a nested call to be expanded.
fn mentions(ty: &TypeRef, name: &str) -> bool {
    use TypeRefKind as K;
    match &ty.kind {
        K::Named(n) => n == name,
        K::Applied(a) => a.arguments.iter().any(|t| mentions(t, name)),
        K::Array { element, .. } | K::DynamicArray { element } => mentions(element, name),
        K::ArrayConstant { element, constant } => constant.name == name || mentions(element, name),
        K::Function { parameters, result } => {
            parameters.iter().any(|t| mentions(t, name))
                || matches!(result.as_ref(), ReturnTypeRef::Value(t) if mentions(t, name))
        }
    }
}

pub(super) fn needs_context(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Construct { type_name, .. } => type_name == TUPLE,
        ExprKind::Conditional {
            then_value,
            else_value,
            ..
        } => needs_context(then_value) || needs_context(else_value),
        ExprKind::Array(items) => items.iter().any(needs_context),
        ExprKind::Match { arms, .. } => arms
            .iter()
            .any(|arm| arm.result.as_ref().is_some_and(|e| needs_context(e))),
        _ => false,
    }
}

impl Expander<'_> {
    pub(super) fn tuple_type(
        &mut self,
        items: &mut [TypeRef],
        span: Span,
    ) -> Result<String, Diagnostic> {
        if items.is_empty() {
            return Err(Diagnostic::new("a tuple needs at least one element", span));
        }
        for t in items.iter_mut() {
            self.ty(t)?;
            self.array_length_uses
                .extend(crate::array_lengths::resolve_type(self.source, t)?);
            self.validate_type(t)?;
        }
        let key = items.iter().map(type_key).collect::<Vec<_>>();
        if let Some(id) = self.tuples.keys.get(&key) {
            return Ok(self.tuples.definitions[*id].name.clone());
        }
        let id = self.tuples.definitions.len();
        let name = format!("$tuple_{id}");
        let fields = items
            .iter()
            .enumerate()
            .map(|(i, t)| FieldDefinition {
                name: format!("_{i}"),
                name_span: t.span,
                span: t.span,
                type_ref: t.clone(),
                default: None,
            })
            .collect();
        self.tuples.keys.insert(key, id);
        self.evidence
            .applications
            .insert(name.clone(), (TUPLE.to_owned(), items.to_vec()));
        self.tuples.definitions.push(TypeDefinition {
            name: name.clone(),
            name_span: span,
            span,
            fields,
            variants: None,
            generic_parameters: vec![],
        });
        Ok(name)
    }

    fn elements(&self, ty: &TypeRef) -> Option<&[TypeRef]> {
        let TypeRefKind::Named(name) = &ty.kind else {
            return None;
        };
        let (base, items) = self.evidence.applications.get(name)?;
        (base == TUPLE).then_some(items)
    }

    pub(super) fn tuple_literal(
        &mut self,
        fields: &mut [FieldValue],
        expected: Option<&TypeRef>,
        span: Span,
    ) -> Result<String, Diagnostic> {
        let hints = expected.and_then(|t| self.elements(t)).map(<[_]>::to_vec);
        if let Some(target) = &hints
            && fields.len() != target.len()
        {
            return Err(Diagnostic::new(
                format!(
                    "tuple expects {} elements, found {}",
                    target.len(),
                    fields.len()
                ),
                span,
            ));
        }
        let mut items = Vec::with_capacity(fields.len());
        for (i, field) in fields.iter_mut().enumerate() {
            let hint = hints.as_ref().map(|ts| &ts[i]);
            self.expr_expected(&mut field.value, hint)?;
            items.push(self.tuple_item(&field.value, hint, i)?);
        }
        self.tuple_type(&mut items, span)
    }

    fn tuple_item(
        &mut self,
        value: &Expr,
        hint: Option<&TypeRef>,
        i: usize,
    ) -> Result<TypeRef, Diagnostic> {
        let mut ty = match hint {
            Some(ty) => ty.clone(),
            None => self.value_type(value)?.ok_or_else(|| {
                Diagnostic::new(
                    format!(
                        "cannot infer tuple element {}; specify the tuple type",
                        i + 1
                    ),
                    value.span,
                )
            })?,
        };
        ty.span = value.span;
        Ok(ty)
    }

    // Like semantic::integer_hint, follow arithmetic before applying numeric defaults.
    fn operand_hint(&self, expr: &Expr) -> Option<TypeRef> {
        match &expr.kind {
            ExprKind::Binary { left, right, .. } => {
                self.operand_hint(left).or_else(|| self.operand_hint(right))
            }
            ExprKind::Unary { value, .. } => self.operand_hint(value),
            ExprKind::Variable(n) => self.evidence.local_type(n).or_else(|| self.evidence(expr)),
            _ => self.evidence(expr),
        }
    }

    // A local declaration can infer an ordinary integer/float type even when
    // a literal alone would not be decisive evidence for a generic argument.
    pub(super) fn value_type(&mut self, expr: &Expr) -> Result<Option<TypeRef>, Diagnostic> {
        if let Some(ty) = self.evidence(expr) {
            return Ok(Some(ty));
        }
        let span = expr.span;
        use ExprKind as E;
        let ty = match &expr.kind {
            E::Integer(_) => Some(named("i64", span)),
            E::Float { .. } => Some(named("f64", span)),
            E::Unary { value, .. } => self.value_type(value)?,
            E::Variable(n) => self.evidence.local_type(n),
            E::Binary { left, .. } => match self.operand_hint(expr) {
                Some(t) => Some(t),
                None => self.value_type(left)?,
            },
            E::Index { base, .. } => self.value_type(base)?.and_then(element_type),
            E::GenericCall(call) if call.name == "array_repeat" => {
                match call.generic_arguments.as_slice() {
                    [GenericArgument::Type(t)] => Some(TypeRef {
                        span,
                        kind: TypeRefKind::DynamicArray {
                            element: Box::new(t.clone()),
                        },
                    }),
                    _ => None,
                }
            }
            E::Match { arms, .. } => match arms.first() {
                Some(arm) => self.arm_type(arm)?,
                None => None,
            },
            E::Conditional { then_value, .. } => self.value_type(then_value)?,
            E::Array(items) if !items.is_empty() => self.value_type(&items[0])?.map(|ty| TypeRef {
                kind: TypeRefKind::Array {
                    element: Box::new(ty),
                    length: items.len(),
                },
                span,
            }),
            E::Call { name, .. }
                if !self.functions.contains_key(name.as_str())
                    && matches!(name.as_str(), "array_len" | "array_capacity" | "byte_len") =>
            {
                Some(named("i64", span))
            }
            E::Call { name, .. }
                if name == "array_try_push" && !self.functions.contains_key(name.as_str()) =>
            {
                Some(named("bool", span))
            }
            E::Call { name, .. }
                if name == "concat" && !self.functions.contains_key(name.as_str()) =>
            {
                Some(named("string", span))
            }
            E::Call {
                name, arguments, ..
            } if !self.functions.contains_key(name.as_str())
                && matches!(
                    name.as_str(),
                    "array_copy" | "array_copy_range" | "array_append" | "array_reserve"
                ) =>
            {
                let Some(first) = arguments.first() else {
                    return Ok(None);
                };
                self.value_type(first)?.and_then(|ty| match ty.kind {
                    TypeRefKind::Array { element, .. }
                    | TypeRefKind::ArrayConstant { element, .. }
                    | TypeRefKind::DynamicArray { element } => Some(TypeRef {
                        kind: TypeRefKind::DynamicArray { element },
                        span,
                    }),
                    _ => None,
                })
            }
            E::Call { name, .. } => {
                if let Some(f) = self.functions.get(name.as_str())
                    && f.generic_parameters.is_empty()
                    && let ReturnTypeRef::Value(mut ty) = f.return_type.as_ref().clone()
                    && (contains_tuple(&ty)
                        || matches!(
                            ty.kind,
                            TypeRefKind::Named(_)
                                | TypeRefKind::Array { .. }
                                | TypeRefKind::ArrayConstant { .. }
                                | TypeRefKind::DynamicArray { .. }
                        ))
                {
                    self.ty(&mut ty)?;
                    Some(ty)
                } else {
                    None
                }
            }
            E::FieldAccess {
                base, field_name, ..
            } => {
                if let Some(TypeRef {
                    kind: TypeRefKind::Named(name),
                    ..
                }) = self.value_type(base)?
                {
                    self.field_type(&name, field_name)?
                } else {
                    None
                }
            }
            _ => None,
        };
        Ok(ty)
    }

    // Resolve pattern names in the arm, even when a surrounding declaration
    // asks for the type after expansion has left the arm's lexical scope.
    pub(super) fn arm_type(&mut self, arm: &MatchArm) -> Result<Option<TypeRef>, Diagnostic> {
        let Some(result) = &arm.result else {
            return Ok(None);
        };
        self.evidence.scopes.push(HashMap::new());
        self.bind_arm_fields(arm)?;
        let ty = self.value_type(result);
        self.evidence.scopes.pop();
        ty
    }

    // Before expansion, Row::<u8>{...} only supplies the name Row. The same
    // applies inside an array. Wait for the concrete type in either case.
    pub(super) fn literal_type(&self, expr: &Expr) -> Option<TypeRef> {
        if needs_context(expr) {
            return None;
        }
        let ty = self.evidence(expr)?;
        if matches!(array_leaf(&ty), TypeRefKind::Named(n) if n == TUPLE || self.generic_type(n).is_some())
        {
            return None;
        }
        Some(ty)
    }

    // Each column of a tuple literal supplies independent type evidence.
    pub(super) fn shared_tuple_type(&self, values: &[&Expr]) -> Option<TypeRef> {
        for expr in values {
            if let Some(ty) = self.literal_type(expr) {
                return Some(ty);
            }
        }
        let mut rows = Vec::new();
        for expr in values {
            if let ExprKind::Construct {
                type_name, fields, ..
            } = &expr.kind
                && type_name == TUPLE
            {
                rows.push(fields);
            }
        }
        if rows.is_empty() {
            // Only this column lacks a hint. Keep the suffixes in other
            // columns, even when this column uses the numeric default.
            let mut first = *values.first()?;
            while let ExprKind::Unary { value, .. } = &first.kind {
                first = value;
            }
            return match first.kind {
                ExprKind::Integer(_) => Some(named("i64", first.span)),
                ExprKind::Float { .. } => Some(named("f64", first.span)),
                _ => None,
            };
        }
        let width = rows[0].len();
        if rows.iter().any(|row| row.len() != width) {
            return None;
        }
        let mut arguments = Vec::with_capacity(width);
        for index in 0..width {
            let column = rows.iter().map(|row| &row[index].value).collect::<Vec<_>>();
            arguments.push(self.shared_tuple_type(&column)?);
        }
        Some(TypeRef {
            kind: TypeRefKind::Applied(Box::new(AppliedType {
                name: TUPLE.into(),
                arguments,
            })),
            span: values[0].span,
        })
    }

    pub(super) fn parameter_hint<'b>(
        &mut self,
        name: &str,
        index: usize,
        arg: &Expr,
        arguments: impl ExactSizeIterator<Item = Option<&'b GenericArgument>>,
    ) -> Result<Option<TypeRef>, Diagnostic> {
        if !needs_context(arg) {
            return Ok(None);
        }
        let Some(f) = self.functions.get(name) else {
            return Ok(None);
        };
        let Some(p) = f.parameters.get(index) else {
            return Ok(None);
        };
        self.specialized_hint(&p.type_ref.clone(), f.generic_parameters, arguments)
    }

    fn specialized_hint<'b>(
        &mut self,
        pattern: &TypeRef,
        params: &[GenericParameter],
        arguments: impl ExactSizeIterator<Item = Option<&'b GenericArgument>>,
    ) -> Result<Option<TypeRef>, Diagnostic> {
        let mut ty = pattern.clone();
        if !params.is_empty() {
            if arguments.len() != params.len() {
                return Ok(None);
            }
            let mut substitutions = HashMap::new();
            for (p, a) in params.iter().zip(arguments) {
                let Some(a) = a else {
                    if mentions(&ty, &p.name) {
                        return Ok(None);
                    }
                    continue;
                };
                let arg = match a {
                    GenericArgument::Type(t) if p.length => {
                        Argument::Length(self.length_argument(t)?)
                    }
                    GenericArgument::Type(t) => {
                        let mut ty = t.clone();
                        self.ty(&mut ty)?;
                        Argument::Type(ty)
                    }
                    GenericArgument::Length { value, .. } => Argument::Length(*value),
                };
                substitutions.insert(p.name.clone(), arg);
            }
            let previous = std::mem::replace(&mut self.substitutions, substitutions);
            let result = self.ty(&mut ty);
            self.substitutions = previous;
            result?;
        } else {
            self.ty(&mut ty)?;
        }
        Ok(Some(ty))
    }

    // A direct tuple may have some known columns even though another
    // column still contains an unexpanded call. Expand each value once.
    pub(super) fn inferred_argument(
        &mut self,
        arg: &mut Expr,
        pattern: &TypeRef,
        parameters: &[GenericParameter],
        types: &[Option<GenericArgument>],
    ) -> Result<Option<TypeRef>, Diagnostic> {
        let hint = self.specialized_hint(pattern, parameters, types.iter().map(Option::as_ref))?;
        if hint.is_none()
            && let TypeRefKind::Applied(a) = &pattern.kind
            && a.name == TUPLE
            && let ExprKind::Construct {
                type_name, fields, ..
            } = &mut arg.kind
            && type_name == TUPLE
            && fields.len() == a.arguments.len()
        {
            let mut items = Vec::with_capacity(fields.len());
            for (index, (field, item)) in fields.iter_mut().zip(&a.arguments).enumerate() {
                let ty = self.inferred_argument(&mut field.value, item, parameters, types)?;
                items.push(self.tuple_item(&field.value, ty.as_ref(), index)?);
            }
            *type_name = self.tuple_type(&mut items, arg.span)?;
            return Ok(Some(named(type_name, arg.span)));
        }
        self.expr_expected(arg, hint.as_ref())?;
        Ok(hint)
    }

    pub(super) fn field_hint(
        &mut self,
        name: &str,
        field: &str,
        value: &Expr,
    ) -> Result<Option<TypeRef>, Diagnostic> {
        if needs_context(value) {
            self.field_type(name, field)
        } else {
            Ok(None)
        }
    }

    pub(super) fn field_type(
        &mut self,
        name: &str,
        field: &str,
    ) -> Result<Option<TypeRef>, Diagnostic> {
        let (owner, variant) = name
            .rsplit_once("::")
            .map_or((name, None), |(o, v)| (o, Some(v)));
        let (template, args) = self
            .evidence
            .applications
            .get(owner)
            .map_or((owner, &[][..]), |(n, a)| (n.as_str(), a.as_slice()));
        let Some(d) = self.declared_types.get(template) else {
            return Ok(None);
        };
        let fields = match variant {
            Some(v) => d
                .variants
                .iter()
                .flatten()
                .find(|x| x.name == v)
                .map(|x| &x.fields),
            None => Some(&d.fields),
        };
        let Some(field) = fields.and_then(|fields| fields.iter().find(|f| f.name == field)) else {
            return Ok(None);
        };
        let mut ty = field.type_ref.clone();
        // Never instantiate an unrelated generic type just to obtain a hint.
        if !contains_tuple(&ty)
            && !matches!(ty.kind, TypeRefKind::Named(_))
            && !matches!(array_leaf(&ty), TypeRefKind::Function { .. })
        {
            return Ok(None);
        }
        let substitutions = d
            .generic_parameters
            .iter()
            .zip(args)
            .map(|(p, t)| (p.name.clone(), Argument::Type(t.clone())))
            .collect();
        let previous = std::mem::replace(&mut self.substitutions, substitutions);
        let result = self.ty(&mut ty);
        self.substitutions = previous;
        result?;
        Ok(Some(ty))
    }

    pub(super) fn unpack(&mut self, s: Stmt) -> Result<Vec<Stmt>, Diagnostic> {
        let StmtKind::TupleBinding {
            mutable,
            pattern,
            operator,
            mut type_spec,
            mut value,
        } = s.kind
        else {
            unreachable!()
        };
        if let Some(at) = operator {
            return Err(crate::modules::invalid_propagation(at));
        }
        self.spec(&mut type_spec)?;
        let explicit = match &type_spec {
            TypeSpec::Explicit(t) => Some(t),
            TypeSpec::Infer => None,
        };
        self.expr_expected(&mut value, explicit)?;
        let ty = match explicit {
            Some(t) => t.clone(),
            None => self.value_type(&value)?.ok_or_else(|| {
                Diagnostic::new(
                    "cannot infer the tuple type; add a type after the colon",
                    value.span,
                )
            })?,
        };
        // Store the result once. Binding even when every leaf is discarded
        // preserves all effects, faults and ownership of the evaluated value.
        let name = format!("$unpack_{}", self.tuples.next_binding);
        self.tuples.next_binding += 1;
        let access = variable(&name, pattern.span);
        let mut out = vec![Stmt {
            span: s.span,
            kind: StmtKind::Binding {
                mutable: false,
                name,
                type_spec,
                value,
            },
        }];
        self.unpack_items(&pattern, &ty, &access, mutable, &mut out)?;
        Ok(out)
    }

    pub(super) fn bind_arm_fields(&mut self, arm: &MatchArm) -> Result<(), Diagnostic> {
        for field in &arm.fields {
            let ty = self.field_type(&arm.variant, &field.name)?;
            self.bind_arm_pattern(&field.binding, ty)?;
        }
        Ok(())
    }

    fn bind_arm_pattern(
        &mut self,
        item: &TuplePatternItem,
        ty: Option<TypeRef>,
    ) -> Result<(), Diagnostic> {
        match item {
            TuplePatternItem::Name(name, span) if name != "_" => {
                self.binding(name, *span)?;
                self.evidence.bind(name, ty);
            }
            TuplePatternItem::Name(..) => {}
            TuplePatternItem::Tuple(pattern) => {
                let elements = self.pattern_elements(pattern, ty.as_ref())?;
                for (part, element) in pattern.items.iter().zip(elements) {
                    self.bind_arm_pattern(part, Some(element))?;
                }
            }
        }
        Ok(())
    }

    fn pattern_elements(
        &self,
        pattern: &TuplePattern,
        ty: Option<&TypeRef>,
    ) -> Result<Vec<TypeRef>, Diagnostic> {
        let items = ty
            .and_then(|ty| self.elements(ty))
            .ok_or_else(|| Diagnostic::new("a tuple pattern requires a tuple value", pattern.span))?
            .to_vec();
        if pattern.items.len() != items.len() {
            return Err(Diagnostic::new(
                format!(
                    "tuple has {} elements, pattern has {}",
                    items.len(),
                    pattern.items.len()
                ),
                pattern.span,
            ));
        }
        Ok(items)
    }

    fn unpack_items(
        &mut self,
        pattern: &TuplePattern,
        ty: &TypeRef,
        base: &Expr,
        mutable: bool,
        out: &mut Vec<Stmt>,
    ) -> Result<(), Diagnostic> {
        let items = self.pattern_elements(pattern, Some(ty))?;
        for (i, (part, ty)) in pattern.items.iter().zip(items).enumerate() {
            if matches!(part, TuplePatternItem::Name(name, _) if name == "_") {
                continue;
            }
            let span = part.span();
            let access = base.tuple_element(i, span);
            match part {
                TuplePatternItem::Name(name, _) => {
                    self.binding(name, span)?;
                    self.evidence.bind(name, Some(ty));
                    out.push(Stmt {
                        span,
                        kind: StmtKind::Binding {
                            mutable,
                            name: name.clone(),
                            type_spec: TypeSpec::Infer,
                            value: access,
                        },
                    });
                }
                TuplePatternItem::Tuple(inner) => {
                    self.unpack_items(inner, &ty, &access, mutable, out)?
                }
            }
        }
        Ok(())
    }
}
