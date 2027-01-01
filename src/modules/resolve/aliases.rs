//! Resolve each alias in its declaring module before inferring generic arguments.
//! Keep the original use sites for emit-sources. No runtime type or conversion is added.
use super::*;
use std::cell::{Cell, OnceCell, RefCell};

// A chain of pairs can double its target at each declaration. Bound both the
// path under construction and the total material copied before allocating it.
const MAX_ACTIVE: usize = 16;
const MAX_NODES: usize = 65_536;
const MAX_NAME_BYTES: usize = 4 * 1024 * 1024;

struct Entry<'a> {
    module: usize,
    declaration: &'a TypeAlias,
    target: OnceCell<TypeRef>,
    active: Cell<bool>,
    uses: RefCell<Vec<(Span, usize)>>,
}

#[derive(Default)]
pub(super) struct Aliases<'a> {
    entries: Vec<Entry<'a>>,
    active: Cell<usize>,
    nodes: Cell<usize>,
    bytes: Cell<usize>,
}

impl<'a> Aliases<'a> {
    pub(super) fn register(&mut self, module: usize, declaration: &'a TypeAlias) -> usize {
        self.entries.push(Entry {
            module,
            declaration,
            target: OnceCell::new(),
            active: Cell::new(false),
            uses: RefCell::new(Vec::new()),
        });
        self.entries.len() - 1
    }

    // A resolved record such as module_1_Item must never be substituted as
    // a type parameter. Apply the same check as generic records and functions
    // before replacing any argument, including in an unused alias.
    pub(super) fn check_parameters(&self, names: &[Names]) -> Result<(), Diagnostic> {
        if self.entries.is_empty() {
            return Ok(());
        }
        let globals = names
            .iter()
            .flat_map(|m| {
                m.types
                    .values()
                    .chain(m.functions.values())
                    .chain(m.constants.values())
            })
            .filter(|symbol| symbol.alias.is_none())
            .map(|symbol| symbol.name.as_str())
            .collect();
        for entry in &self.entries {
            crate::generics::check_parameters(&entry.declaration.generic_parameters, &globals)?;
        }
        Ok(())
    }

    pub(super) fn resolving(&self) -> bool {
        self.active.get() != 0
    }

    pub(super) fn resolve(
        &self,
        resolver: &Resolver<'_>,
        id: usize,
        at: Span,
    ) -> Result<&TypeRef, Diagnostic> {
        let entry = &self.entries[id];
        if let Some(target) = entry.target.get() {
            return Ok(target);
        }
        let d = entry.declaration;
        if entry.active.get() {
            return Err(Diagnostic::new(
                format!("cyclic type alias `{}`", d.name),
                at,
            ));
        }
        if self.active.get() >= MAX_ACTIVE {
            return Err(Diagnostic::new(
                format!("type alias expansion exceeds {MAX_ACTIVE} active definitions"),
                at,
            ));
        }
        let scope = Resolver {
            current: entry.module,
            generics: &d.generic_parameters,
            target: None,
            ..*resolver
        };
        scope.generic_parameters(&d.generic_parameters)?;
        if let Some((_, span)) = d.generic_parameters.iter().find_map(|p| p.constraint) {
            return Err(Diagnostic::new(
                "put the constraint on the target type or the function using this alias",
                span,
            ));
        }
        let public = scope.names[entry.module].types[&d.name].public;
        let mut target = d.target.clone();
        entry.active.set(true);
        self.active.set(self.active.get() + 1);
        let result = scope.ty(&mut target, public);
        self.active.set(self.active.get() - 1);
        entry.active.set(false);
        result?;
        Ok(entry.target.get_or_init(|| target))
    }

    pub(super) fn apply(
        &self,
        resolver: &Resolver<'_>,
        id: usize,
        path: &str,
        at: Span,
        arguments: &[TypeRef],
        depth: usize,
    ) -> Result<TypeRefKind, Diagnostic> {
        let entry = &self.entries[id];
        let d = entry.declaration;
        if arguments.len() != d.generic_parameters.len() {
            return Err(Diagnostic::new(
                format!(
                    "type alias {} requires {} type arguments",
                    d.name,
                    d.generic_parameters.len()
                ),
                at,
            ));
        }
        let target = self.resolve(resolver, id, at)?;
        // The resolved path ends at the type, even in Alias::Alias where the
        // second identifier denotes an enum variant.
        let qualifiers = path.matches("::").count();
        entry.uses.borrow_mut().push((at, qualifiers));
        let bindings = d
            .generic_parameters
            .iter()
            .map(|p| p.name.as_str())
            .zip(arguments)
            .collect::<HashMap<_, _>>();
        Ok(self.copy_type(target, &bindings, at, depth)?.kind)
    }

    // The target and arguments have both been resolved. Insert the caller's
    // argument once, even if it contains a name also used by this alias.
    fn copy_type(
        &self,
        ty: &TypeRef,
        bindings: &HashMap<&str, &TypeRef>,
        at: Span,
        depth: usize,
    ) -> Result<TypeRef, Diagnostic> {
        use TypeRefKind::*;
        if let Named(name) = &ty.kind
            && let Some(arg) = bindings.get(name.as_str())
        {
            return self.copy_type(arg, &HashMap::new(), at, depth);
        }
        if depth > parser::MAX_SYNTAX_NESTING {
            return Err(Diagnostic::new(
                "expanded type alias exceeds type nesting limit",
                at,
            ));
        }
        let bytes = match &ty.kind {
            Named(name) => name.len(),
            Applied(t) => t.name.len(),
            ArrayConstant { constant, .. } => constant.name.len(),
            _ => 0,
        };
        if self.nodes.get() >= MAX_NODES || bytes > MAX_NAME_BYTES - self.bytes.get() {
            return Err(Diagnostic::new(
                "type alias expansion exceeds compilation budget",
                at,
            ));
        }
        self.nodes.set(self.nodes.get() + 1);
        self.bytes.set(self.bytes.get() + bytes);
        let copy = |t| self.copy_type(t, bindings, at, depth + 1);
        let kind = match &ty.kind {
            Named(name) => Named(name.clone()),
            Applied(t) => Applied(Box::new(AppliedType {
                name: t.name.clone(),
                tuple_span: t.tuple_span,
                arguments: t
                    .arguments
                    .iter()
                    .map(|arg| {
                        let mut element = copy(arg)?;
                        // In Pair<T> = (T, T) the two fields have distinct source
                        // ranges even when both receive the same type argument.
                        if t.name == TUPLE {
                            element.span = arg.span;
                        }
                        Ok::<_, Diagnostic>(element)
                    })
                    .collect::<Result<_, _>>()?,
            })),
            Function { parameters, result } => Function {
                parameters: parameters
                    .iter()
                    .map(|p| {
                        Ok::<_, Diagnostic>(crate::ast::FunctionTypeParameter {
                            borrow: p.borrow,
                            type_ref: copy(&p.type_ref)?,
                        })
                    })
                    .collect::<Result<_, _>>()?,
                result: Box::new(match result.as_ref() {
                    ReturnTypeRef::Void(span) => ReturnTypeRef::Void(*span),
                    ReturnTypeRef::Value(t) => ReturnTypeRef::Value(copy(t)?),
                }),
            },
            Array { element, length } => Array {
                element: Box::new(copy(element)?),
                length: *length,
            },
            DynamicArray { element } => DynamicArray {
                element: Box::new(copy(element)?),
            },
            ArrayConstant { element, constant } => ArrayConstant {
                element: Box::new(copy(element)?),
                constant: constant.clone(),
            },
        };
        Ok(TypeRef {
            kind,
            span: ty.span,
        })
    }

    // A declaration can be invalid even if no value ever uses it. Verify
    // closed arguments and lengths without emitting a function or a record.
    pub(super) fn validate(
        &self,
        program: &Program,
        sources: &SourceMap,
    ) -> Result<(), Diagnostic> {
        if self.entries.is_empty() {
            return Ok(());
        }
        let declarations = program
            .items
            .iter()
            .filter_map(|i| match i {
                Item::TypeDefinition(d) => Some((d.name.as_str(), d)),
                _ => None,
            })
            .collect::<HashMap<_, _>>();
        let mut lengths = Vec::new();
        for entry in &self.entries {
            let d = entry.declaration;
            let mut parameters = d
                .generic_parameters
                .iter()
                .map(|p| (p.name.as_str(), false))
                .collect::<HashMap<_, _>>();
            visit(entry.target.get().unwrap(), &mut |ty| {
                match &ty.kind {
                    TypeRefKind::Named(name) => {
                        if let Some(used) = parameters.get_mut(name.as_str()) {
                            *used = true;
                        }
                    }
                    TypeRefKind::Applied(t) if t.name != TUPLE => {
                        let expected = &declarations[t.name.as_str()].generic_parameters;
                        for (p, arg) in expected.iter().zip(&t.arguments) {
                            if let TypeRefKind::Named(n) = &arg.kind
                                && parameters.contains_key(n.as_str())
                            {
                                continue;
                            }
                            crate::generics::check_alias_constraint(p, arg, &declarations)?;
                        }
                    }
                    TypeRefKind::Function {
                        parameters: inputs,
                        result,
                    } => {
                        for input in inputs {
                            let ty = &input.type_ref;
                            if input.borrow.is_none() {
                                crate::generics::check_callable_value(ty)?;
                            } else if let TypeRefKind::DynamicArray { element } = &ty.kind {
                                crate::generics::check_slice_element(element)?;
                            } else if !matches!(&ty.kind, TypeRefKind::Named(n) if parameters.contains_key(n.as_str()))
                                && !crate::generics::declared_record(ty, &declarations, None)
                            {
                                return Err(Diagnostic::new(
                                    "a borrowed function input requires a named record or [T]",
                                    ty.span,
                                ));
                            }
                        }
                        if let ReturnTypeRef::Value(output) = result.as_ref() {
                            crate::generics::check_callable_value(output)?;
                        }
                    }
                    TypeRefKind::ArrayConstant { constant, .. } => lengths.push(constant.as_ref()),
                    _ => {}
                }
                Ok(())
            })?;
            for p in &d.generic_parameters {
                if !parameters[p.name.as_str()] {
                    return Err(Diagnostic::new(
                        format!("unused type parameter `{}` in alias `{}`", p.name, d.name),
                        p.span,
                    ));
                }
            }
        }
        crate::array_lengths::validate_alias_lengths(program, sources, &lengths)
    }

    pub(super) fn finish(self, names: &[Names]) -> Vec<TypeAliasDeclaration> {
        self.entries
            .into_iter()
            .map(|entry| {
                let mut uses = entry.uses.into_inner();
                uses.sort_by_key(|(s, _)| (s.source_id().index(), s.start(), s.end()));
                let (uses, qualifiers) = uses.into_iter().unzip();
                TypeAliasDeclaration {
                    definition: entry.declaration.clone(),
                    public: names[entry.module].types[&entry.declaration.name].public,
                    uses,
                    qualifiers,
                }
            })
            .collect()
    }
}

fn visit<'a>(
    ty: &'a TypeRef,
    check: &mut impl FnMut(&'a TypeRef) -> Result<(), Diagnostic>,
) -> Result<(), Diagnostic> {
    use TypeRefKind::*;
    check(ty)?;
    match &ty.kind {
        Named(_) => {}
        Applied(t) => {
            for arg in &t.arguments {
                visit(arg, check)?;
            }
        }
        Function { parameters, result } => {
            for argument in parameters {
                visit(&argument.type_ref, check)?;
            }
            if let ReturnTypeRef::Value(result) = result.as_ref() {
                visit(result, check)?;
            }
        }
        Array { element, .. } | DynamicArray { element } | ArrayConstant { element, .. } => {
            visit(element, check)?;
        }
    }
    Ok(())
}
