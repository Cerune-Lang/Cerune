use super::*;
mod aliases;
mod propagate;
use crate::ast::{GenericArgument, GenericParameter};
use aliases::Aliases;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Type,
    Function,
    Constant,
}

#[derive(Clone)]
struct Symbol {
    name: String,
    public: bool,
    alias: Option<usize>,
    type_arity: usize,
    generic_lengths: Vec<bool>,
}
#[derive(Default)]
struct Names {
    functions: HashMap<String, Symbol>,
    types: HashMap<String, Symbol>,
    constants: HashMap<String, Symbol>,
}

pub(super) struct Resolved {
    pub program: Program,
    pub declarations: Vec<FunctionDeclaration>,
    pub type_aliases: Vec<TypeAliasDeclaration>,
}

pub(super) fn resolve(units: &[Unit], sources: &SourceMap) -> Result<Resolved, Diagnostic> {
    let mut aliases = Aliases::default();
    let mut names = Vec::new();
    let mut families = HashMap::new();
    for (index, unit) in units.iter().enumerate() {
        let mut scope = Names::default();
        for item in &unit.module.program.items {
            let (name, span, kind) = match item {
                Item::FunctionDefinition(d) => (&d.name, d.name_span, Kind::Function),
                Item::TypeDefinition(d) => (&d.name, d.name_span, Kind::Type),
                Item::TypeAlias(d) => (&d.name, d.name_span, Kind::Type),
                Item::ConstantDefinition(d) => (&d.name, d.name_span, Kind::Constant),
                _ => continue,
            };
            if Type::from_name(name).is_some()
                || (kind == Kind::Type && name == "infer")
                || (kind != Kind::Type && crate::ast::is_builtin_function(name))
            {
                return Err(Diagnostic::new(
                    format!("definition name `{name}` is reserved"),
                    span,
                ));
            }
            if unit.imports.contains_key(name) {
                return Err(Diagnostic::new(
                    format!("definition `{name}` conflicts with an import alias"),
                    span,
                ));
            }
            let table = match kind {
                Kind::Function => &mut scope.functions,
                Kind::Constant => &mut scope.constants,
                Kind::Type => &mut scope.types,
            };
            let symbol = Symbol {
                generic_lengths: match item {
                    Item::FunctionDefinition(d) => {
                        d.generic_parameters.iter().map(|p| p.length).collect()
                    }
                    _ => Vec::new(),
                },
                alias: if let Item::TypeAlias(d) = item {
                    Some(aliases.register(index, d))
                } else {
                    None
                },
                type_arity: match item {
                    Item::TypeDefinition(d) => d.generic_parameters.len(),
                    Item::TypeAlias(d) => d.generic_parameters.len(),
                    _ => 0,
                },
                name: if unit.id == SourceId::ANONYMOUS {
                    name.clone()
                } else if kind == Kind::Function
                    && name == "attempt"
                    && matches!(
                        sources.get(unit.id).unwrap().kind(),
                        SourceKind::Standard {
                            identifier: "std:runtime",
                            ..
                        }
                    )
                {
                    RUNTIME_ATTEMPT.into()
                } else if index == 0 && kind == Kind::Function && name == "main" {
                    name.clone()
                } else {
                    super::qualified_name(unit.id, name)
                },
                public: unit
                    .module
                    .exports
                    .iter()
                    .any(|(_, exported)| *exported == span),
            };
            if kind == Kind::Type
                && unit.id != SourceId::ANONYMOUS
                && let SourceKind::Standard { identifier, .. } =
                    sources.get(unit.id).unwrap().kind()
            {
                let family = match (identifier, name.as_str()) {
                    ("std:option", "Option") => Some(propagate::Family::Option),
                    ("std:result", "Result") => Some(propagate::Family::Result),
                    _ => None,
                };
                if let Some(family) = family
                    && let Item::TypeDefinition(definition) = item
                    && let Some(variants) = definition.variants.as_deref()
                {
                    families.insert(symbol.name.clone(), (family, variants));
                }
            }
            if table.insert(name.clone(), symbol).is_some() {
                return Err(Diagnostic::new(
                    format!(
                        "duplicate {} `{name}`",
                        match kind {
                            Kind::Function => "function",
                            Kind::Constant => "constant",
                            Kind::Type => "type",
                        }
                    ),
                    span,
                ));
            }
        }
        names.push(scope);
    }
    aliases.check_parameters(&names)?;
    let mut program = Program { items: Vec::new() };
    let mut declarations = Vec::new();
    for (index, unit) in units.iter().enumerate() {
        let resolver = Resolver {
            units,
            names: &names,
            aliases: &aliases,
            current: index,
            generics: &[],
            target: None,
        };
        for mut item in unit.module.program.items.clone() {
            match &mut item {
                Item::TypeAlias(d) => {
                    let id = names[index].types[&d.name].alias.unwrap();
                    aliases.resolve(&resolver, id, d.name_span)?;
                    continue;
                }
                Item::ConstantDefinition(d) => {
                    let symbol = &names[index].constants[&d.name];
                    d.name = symbol.name.clone();
                    resolver.ty(&mut d.type_ref, symbol.public)?;
                    resolver.expr(&mut d.value)?;
                }
                Item::TypeDefinition(d) => {
                    resolver.generic_parameters(&d.generic_parameters)?;
                    let resolver = Resolver {
                        generics: &d.generic_parameters,
                        ..resolver
                    };
                    let public = names[index].types[&d.name].public;
                    d.name = names[index].types[&d.name].name.clone();
                    if let Some(variants) = &mut d.variants {
                        for variant in variants {
                            for field in &mut variant.fields {
                                resolver.ty(&mut field.type_ref, public)?;
                            }
                        }
                    }
                    for field in &mut d.fields {
                        resolver.ty(&mut field.type_ref, public)?;
                        if let Some(default) = &mut field.default {
                            resolver.expr(default)?;
                        }
                    }
                }
                Item::FunctionDefinition(d) => {
                    resolver.generic_parameters(&d.generic_parameters)?;
                    let generic_parameters = d.generic_parameters.clone();
                    let resolver = Resolver {
                        generics: &generic_parameters,
                        ..resolver
                    };
                    let symbol = &names[index].functions[&d.name];
                    let public = symbol.public;
                    declarations.push(FunctionDeclaration::new(
                        d,
                        symbol.name.clone(),
                        public,
                        index == 0,
                    ));
                    d.name = names[index].functions[&d.name].name.clone();
                    for parameter in &mut d.parameters {
                        resolver.binding(&parameter.name, parameter.name_span)?;
                        resolver.ty(&mut parameter.type_ref, public)?;
                    }
                    if let ReturnTypeRef::Value(ty) = &mut d.return_type {
                        resolver.ty(ty, public)?;
                    }
                    let resolver = Resolver {
                        target: propagate::target(&d.return_type, &families),
                        ..resolver
                    };
                    resolver.statements(&mut d.body)?;
                }
                Item::Statement(statement) => resolver.statement(statement)?,
            }
            program.items.push(item);
        }
    }
    aliases.validate(&program, sources)?;
    Ok(Resolved {
        program,
        declarations,
        type_aliases: aliases.finish(&names),
    })
}

struct Resolver<'a> {
    target: Option<propagate::Target<'a>>,
    units: &'a [Unit],
    names: &'a [Names],
    aliases: &'a Aliases<'a>,
    current: usize,
    generics: &'a [GenericParameter],
}
impl Resolver<'_> {
    // A local alias must not cause early checking of an unused generic body.
    // Standalone sources keep their original names until specialization.
    fn standalone(&self) -> bool {
        self.units[self.current].id == SourceId::ANONYMOUS
    }

    fn generic_parameters(&self, parameters: &[GenericParameter]) -> Result<(), Diagnostic> {
        for p in parameters {
            if self.units[self.current].imports.contains_key(&p.name)
                || self.names[self.current].types.contains_key(&p.name)
                || self.names[self.current].constants.contains_key(&p.name)
                || self.names[self.current].functions.contains_key(&p.name)
            {
                return Err(Diagnostic::new(
                    format!("conflicting generic parameter {}", p.name),
                    p.span,
                ));
            }
        }
        Ok(())
    }
    fn generic(&self, name: &str, length: bool) -> bool {
        self.generics
            .iter()
            .any(|p| p.name == name && p.length == length)
    }

    fn member<'n>(&self, name: &'n str, span: Span) -> Result<(usize, &'n str), Diagnostic> {
        let mut target = self.current;
        let mut member = name;
        while let Some((alias, tail)) = member.split_once("::") {
            let Some(import) = self.units[target].imports.get(alias) else {
                break;
            };
            if target != self.current && !import.public {
                return Err(Diagnostic::new(
                    format!("private import alias `{alias}` in `{name}`"),
                    span,
                ));
            }
            target = import.target;
            member = tail;
        }
        Ok((target, member))
    }

    fn name(&self, name: &str, span: Span, kind: Kind, public: bool) -> Result<String, Diagnostic> {
        if self.standalone() && !self.aliases.resolving() {
            return Ok(name.to_owned());
        }
        Ok(self.symbol(name, span, kind, public)?.name.clone())
    }

    fn symbol(
        &self,
        name: &str,
        span: Span,
        kind: Kind,
        public: bool,
    ) -> Result<&Symbol, Diagnostic> {
        let (target, member) = self.member(name, span)?;
        let qualified = target != self.current;
        if !qualified && let Some((alias, _)) = member.split_once("::") {
            return Err(Diagnostic::new(
                format!("unknown import alias `{alias}`"),
                span,
            ));
        }
        let table = match kind {
            Kind::Function => &self.names[target].functions,
            Kind::Constant => &self.names[target].constants,
            Kind::Type => &self.names[target].types,
        };
        let kind = match kind {
            Kind::Function => "function",
            Kind::Constant => "constant",
            Kind::Type => "type",
        };
        let symbol = table
            .get(member)
            .ok_or_else(|| Diagnostic::new(format!("unknown {kind} `{name}`"), span))?;
        if (qualified || public) && !symbol.public {
            return Err(Diagnostic::new(
                format!(
                    "private {kind} `{name}` cannot be used {}",
                    if qualified {
                        "through an import"
                    } else {
                        "in a public signature"
                    }
                ),
                span,
            ));
        }
        Ok(symbol)
    }

    // Record literals, enum constructors and patterns follow the same type path.
    // For a specialized alias, e.g. "type Maybe = Option<i64>", the arguments
    // come from the declaration even when the use just says "Maybe::Some".
    fn constructor_name(
        &self,
        path: &str,
        span: Span,
        arguments: &mut Vec<TypeRef>,
    ) -> Result<String, Diagnostic> {
        let (_, member) = self.member(path, span)?;
        let (name, variant) = if member.contains("::") {
            let (prefix, variant) = path.rsplit_once("::").unwrap();
            (prefix, Some(variant))
        } else {
            (path, None)
        };
        if self.standalone() && !self.names[self.current].types.contains_key(name) {
            return Ok(path.to_owned());
        }
        let symbol = self.symbol(name, span, Kind::Type, false)?;
        let target = if let Some(id) = symbol.alias {
            let result = self.aliases.apply(self, id, name, span, arguments, 0)?;
            arguments.clear();
            match result {
                TypeRefKind::Named(name) if Type::from_name(&name).is_none() => name,
                TypeRefKind::Applied(app) if app.name != TUPLE => {
                    *arguments = app.arguments;
                    app.name
                }
                _ => {
                    return Err(Diagnostic::new(
                        "a constructor requires a record or an enum type",
                        span,
                    ));
                }
            }
        } else {
            symbol.name.clone()
        };
        Ok(match variant {
            Some(variant) => format!("{target}::{variant}"),
            None => target,
        })
    }

    fn ty(&self, ty: &mut TypeRef, public: bool) -> Result<(), Diagnostic> {
        self.ty_at(ty, public, 0)
    }

    fn ty_at(&self, ty: &mut TypeRef, public: bool, depth: usize) -> Result<(), Diagnostic> {
        let (name, args): (&mut String, &[TypeRef]) = match &mut ty.kind {
            TypeRefKind::Function { parameters, result } => {
                for parameter in parameters {
                    self.ty_at(&mut parameter.type_ref, public, depth + 1)?;
                }
                if let ReturnTypeRef::Value(ty) = result.as_mut() {
                    self.ty_at(ty, public, depth + 1)?;
                }
                return Ok(());
            }
            TypeRefKind::Applied(applied) => {
                for arg in &mut applied.arguments {
                    self.ty_at(arg, public, depth + 1)?;
                }
                if applied.name == TUPLE {
                    return Ok(());
                }
                (&mut applied.name, &applied.arguments)
            }
            TypeRefKind::Named(name) => {
                if name == "infer" && self.aliases.resolving() {
                    return Err(Diagnostic::new(
                        "a type alias requires an explicit type",
                        ty.span,
                    ));
                }
                if Type::from_name(name).is_some() || name == "infer" || self.generic(name, false) {
                    return Ok(());
                }
                (name, &[])
            }
            TypeRefKind::Array { element, .. } | TypeRefKind::DynamicArray { element } => {
                return self.ty_at(element, public, depth + 1);
            }
            TypeRefKind::ArrayConstant { element, constant } => {
                self.ty_at(element, public, depth + 1)?;
                if !self.generic(&constant.name, true) {
                    constant.name =
                        self.name(&constant.name, constant.span, Kind::Constant, false)?;
                }
                return Ok(());
            }
        };
        if self.standalone()
            && !self.aliases.resolving()
            && !self.names[self.current].types.contains_key(name)
        {
            return Ok(());
        }
        let symbol = self.symbol(name, ty.span, Kind::Type, public)?;
        if let Some(id) = symbol.alias {
            ty.kind = self.aliases.apply(self, id, name, ty.span, args, depth)?;
        } else {
            if self.aliases.resolving() && args.len() != symbol.type_arity {
                return Err(Diagnostic::new(
                    format!("{name} requires {} type arguments", symbol.type_arity),
                    ty.span,
                ));
            }
            *name = symbol.name.clone();
        }
        Ok(())
    }

    fn binding(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        if self.standalone() {
            return Ok(());
        }
        if self.generics.iter().any(|p| p.name == name) {
            return Err(Diagnostic::new(
                format!("binding conflicts with generic parameter {name}"),
                span,
            ));
        }
        if self.names[self.current].constants.contains_key(name) {
            return Err(Diagnostic::new(
                format!("binding {name} conflicts with a constant"),
                span,
            ));
        }
        if self.units[self.current].imports.contains_key(name) {
            return Err(Diagnostic::new(
                format!("binding `{name}` conflicts with an import alias"),
                span,
            ));
        }
        Ok(())
    }

    fn statements(&self, body: &mut Vec<Stmt>) -> Result<(), Diagnostic> {
        for statement in body.iter_mut() {
            self.statement(statement)?;
        }
        if let Some(target) = self.target {
            propagate::expand(body, target);
        }
        Ok(())
    }

    fn match_arm(&self, arm: &mut MatchArm) -> Result<(), Diagnostic> {
        if !arm.variant.contains("::") {
            return Err(Diagnostic::new(
                "a match arm requires Enum::Variant",
                arm.variant_span,
            ));
        }
        for ty in &mut arm.type_arguments {
            self.ty(ty, false)?;
        }
        arm.variant =
            self.constructor_name(&arm.variant, arm.variant_span, &mut arm.type_arguments)?;
        for (name, span) in arm.bindings() {
            self.binding(name, span)?;
        }
        if let Some(guard) = &mut arm.guard {
            self.expr(guard)?;
        }
        if let Some(result) = &mut arm.result {
            self.expr(result)?;
        }
        self.statements(&mut arm.body)?;
        Ok(())
    }

    fn statement(&self, statement: &mut Stmt) -> Result<(), Diagnostic> {
        match &mut statement.kind {
            StmtKind::Propagate {
                name,
                ty,
                value,
                operator,
                ..
            } => {
                if self.target.is_none() && !self.standalone() {
                    return Err(crate::modules::invalid_propagation(*operator));
                }
                self.binding(name, statement.span)?;
                self.ty(ty, false)?;
                self.expr(value)?;
            }
            StmtKind::Block(body) => self.statements(body)?,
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
            StmtKind::TupleBinding {
                pattern,
                operator,
                type_spec,
                value,
                ..
            } => {
                if let Some(at) = operator
                    && self.target.is_none()
                    && !self.standalone()
                {
                    return Err(crate::modules::invalid_propagation(*at));
                }
                for (name, span) in pattern.bindings() {
                    self.binding(name, span)?;
                }
                if let TypeSpec::Explicit(ty) = type_spec {
                    self.ty(ty, false)?;
                }
                self.expr(value)?;
            }
            StmtKind::Binding {
                name,
                type_spec,
                value,
                ..
            } => {
                self.binding(name, statement.span)?;
                if let TypeSpec::Explicit(ty) = type_spec {
                    self.ty(ty, false)?;
                }
                self.expr(value)?;
            }
            StmtKind::Assignment { target, value } => {
                if !self.standalone()
                    && self.names[self.current]
                        .constants
                        .contains_key(&target.name)
                {
                    return Err(Diagnostic::new(
                        "cannot assign to a constant",
                        target.name_span,
                    ));
                }
                for AssignmentProjection::Index { index, .. } in &mut target.projections {
                    self.expr(index)?;
                }
                self.expr(value)?;
            }
            StmtKind::Print { value } | StmtKind::Call { value } | StmtKind::Defer { value } => {
                self.expr(value)?
            }
            StmtKind::Return { value } => {
                if let Some(value) = value {
                    self.expr(value)?;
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
            StmtKind::ForEach {
                index,
                element,
                mode,
                value,
                body,
                ..
            } => {
                self.expr(value)?;
                if let crate::ast::IterationMode::BorrowRange(bounds) = mode {
                    for bound in bounds.iter_mut() {
                        self.expr(bound)?;
                    }
                }
                for binding in index.iter_mut().chain(std::iter::once(&mut *element)) {
                    self.binding(&binding.name, binding.span)?;
                    if let TypeSpec::Explicit(ty) = &mut binding.type_spec {
                        self.ty(ty, false)?;
                    }
                }
                self.statements(body)?;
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
                self.statement(initializer)?;
                self.expr(condition)?;
                self.statement(update)?;
                self.statements(body)?;
            }
            StmtKind::Flush | StmtKind::Break | StmtKind::Continue => {}
        }
        Ok(())
    }

    fn generic_target(
        &self,
        name: &mut String,
        name_span: Span,
        arguments: &mut [GenericArgument],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let parameters = if crate::ast::is_array_constructor(name) {
            None
        } else if self.standalone() {
            self.names[self.current].functions.get(name.as_str())
        } else {
            let symbol = self.symbol(name, name_span, Kind::Function, false)?;
            if symbol.generic_lengths.is_empty() {
                return Err(Diagnostic::new(
                    format!("{name} is not a generic function"),
                    name_span,
                ));
            }
            if symbol.generic_lengths.len() != arguments.len() {
                return Err(Diagnostic::new(
                    format!(
                        "{name} requires {} generic arguments",
                        symbol.generic_lengths.len()
                    ),
                    span,
                ));
            }
            *name = symbol.name.clone();
            Some(symbol)
        };
        for (i, argument) in arguments.iter_mut().enumerate() {
            if let GenericArgument::Type(ty) = argument {
                if parameters.is_some_and(|p| p.generic_lengths.get(i) == Some(&true)) {
                    if let TypeRefKind::Named(name) = &mut ty.kind
                        && !self.generic(name, true)
                    {
                        *name = self.name(name, ty.span, Kind::Constant, false)?;
                    }
                } else {
                    self.ty(ty, false)?;
                }
            }
        }
        Ok(())
    }

    fn expr(&self, expr: &mut Expr) -> Result<(), Diagnostic> {
        if !self.standalone() {
            crate::generics::resolve_wrapping(expr, |name| {
                self.names[self.current].functions.contains_key(name)
            })?;
        }
        match &mut expr.kind {
            ExprKind::FunctionRef {
                name,
                name_span,
                generic_arguments,
                ..
            } => {
                if generic_arguments.is_empty() {
                    *name = self.name(name, *name_span, Kind::Function, false)?;
                } else {
                    self.generic_target(name, *name_span, generic_arguments, expr.span)?;
                }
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
                self.generic_target(
                    &mut call.name,
                    call.name_span,
                    &mut call.generic_arguments,
                    expr.span,
                )?;
                for argument in &mut call.arguments {
                    self.expr(argument)?;
                }
            }
            ExprKind::Call {
                name,
                name_span,
                arguments,
            } => {
                if (name != "invoke" || self.names[self.current].functions.contains_key(name))
                    && crate::runtime::task::Operation::from_intrinsic(name).is_none()
                    && !matches!(
                        name.as_str(),
                        "$read_line"
                            | "$db_run"
                            | "$tcp_listen"
                            | "$tcp_accept"
                            | "$tcp_close_listener"
                            | "$ffi_call_bytes"
                            | "$ffi_call"
                            | "$https_get"
                            | "$tcp_connect"
                            | "$tcp_connect_tls"
                            | "$tcp_send"
                            | "$tcp_receive"
                            | "$tcp_receive_exact"
                            | "$tcp_disconnect"
                            | "$tcp_claim"
                            | "$tcp_transfer"
                            | "$tcp_close"
                            | "$process_run"
                            | "$file_read_text"
                            | "$file_read_bytes"
                            | "$file_write_bytes_new"
                            | "$file_write_new"
                            | "$monotonic_ns"
                            | "$arg_count"
                            | "$arg_get"
                            | "$string_byte_at"
                            | "$string_from_utf8_bytes"
                    )
                    && !crate::ast::is_builtin_function(name)
                {
                    *name = self.name(name, *name_span, Kind::Function, false)?;
                }
                for argument in arguments {
                    self.expr(argument)?;
                }
            }
            ExprKind::Construct {
                type_name,
                type_name_span,
                type_arguments,
                base,
                fields,
            } => {
                for ty in &mut *type_arguments {
                    self.ty(ty, false)?;
                }
                if type_name != crate::ast::TUPLE {
                    *type_name =
                        self.constructor_name(type_name, *type_name_span, type_arguments)?;
                }
                if let Some(base) = base {
                    self.expr(base)?;
                }
                for field in fields {
                    self.expr(&mut field.value)?;
                }
            }
            ExprKind::Convert { target, value, .. } => {
                self.ty(target, false)?;
                self.expr(value)?;
            }
            ExprKind::Array(values) => {
                for value in values {
                    self.expr(value)?;
                }
            }
            ExprKind::Index { base, index } => {
                self.expr(base)?;
                self.expr(index)?;
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Unary { value: base, .. } => {
                self.expr(base)?
            }
            ExprKind::Logical { left, right, .. } | ExprKind::Binary { left, right, .. } => {
                self.expr(left)?;
                self.expr(right)?;
            }
            ExprKind::Variable(name)
                if name.contains("::") || self.names[self.current].constants.contains_key(name) =>
            {
                *name = self.name(name, expr.span, Kind::Constant, false)?;
            }
            _ => {}
        }
        Ok(())
    }
}
