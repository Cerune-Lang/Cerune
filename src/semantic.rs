use std::collections::HashMap;

use crate::{
    ast::{
        self, AssignmentProjection, BinaryOp, Expr, ExprKind, Item, Program, Stmt, StmtKind,
        TypeSpec,
    },
    diagnostic::Diagnostic,
    source::{SourceMap, Span},
    types::IntegerType,
};

pub type Bindings = HashMap<String, BindingInfo>;
// Look up only the names used by this expression. A new declaration can
// shadow an outer name after its initializer has been checked.
pub(crate) trait BindingLookup {
    fn lookup(&self, name: &str) -> Option<&BindingInfo>;
}

impl BindingLookup for Bindings {
    fn lookup(&self, name: &str) -> Option<&BindingInfo> {
        self.get(name)
    }
}

impl BindingLookup for Vec<Bindings> {
    fn lookup(&self, name: &str) -> Option<&BindingInfo> {
        self.iter().rev().find_map(|scope| scope.get(name))
    }
}

// A match expression introduces locals and a borrowed argument protects an
// existing binding for the rest of the call. Neither change escapes.
pub(crate) struct LocalBindings<'a> {
    parent: &'a dyn BindingLookup,
    local: Bindings,
}

impl<'a> LocalBindings<'a> {
    pub(crate) fn new(parent: &'a dyn BindingLookup) -> Self {
        Self {
            parent,
            local: Bindings::new(),
        }
    }

    pub(crate) fn insert(&mut self, name: String, info: BindingInfo) {
        self.local.insert(name, info);
    }
}

impl BindingLookup for LocalBindings<'_> {
    fn lookup(&self, name: &str) -> Option<&BindingInfo> {
        self.local.get(name).or_else(|| self.parent.lookup(name))
    }
}

type SemanticResult<T> = Result<T, Diagnostic>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionId(pub usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Bool,
    String,
    Integer(IntegerType),
    F32,
    F64,
    Named(TypeId),
    Array { element: Box<Type>, length: usize },
    DynamicArray { element: Box<Type> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingInfo {
    pub slice_parameter: bool,
    pub borrowed_at: Option<Span>,
    pub ty: Type,
    pub mutable: bool,
}

#[derive(Debug, Clone)]
pub struct FieldDefinition {
    pub id: FieldId,
    pub name: String,
    pub name_span: Span,
    pub ty: Type,
    pub type_span: Span,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TypeDefinition {
    /// 共通の物理フィールドに展開した後も、選択肢とタグの対応を残します。
    pub variants: Option<Vec<String>>,
    pub id: TypeId,
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<FieldDefinition>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnType {
    Void,
    Value(Type),
}

#[derive(Debug, Clone)]
pub struct ParameterDefinition {
    pub borrow: Option<Span>,
    pub name: String,
    pub name_span: Span,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct FunctionDefinition {
    pub id: FunctionId,
    pub name: String,
    pub name_span: Span,
    pub parameters: Vec<ParameterDefinition>,
    pub return_type: ReturnType,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct SemanticModel {
    pub constants: HashMap<String, (usize, Type)>,
    pub bindings: Bindings,
    pub type_definitions: Vec<TypeDefinition>,
    pub function_definitions: Vec<FunctionDefinition>,
    generic_calls: Vec<(crate::source::Span, String)>,
    type_instances: HashMap<(String, Vec<String>), TypeId>,
    applications: crate::generics::Applications,
    constant_lengths: HashMap<String, usize>,
    type_names: HashMap<String, TypeId>,
    function_names: HashMap<String, FunctionId>,
}

impl SemanticModel {
    pub fn resolve_type_ref(&self, type_ref: &ast::TypeRef) -> SemanticResult<Type> {
        let ty = match &type_ref.kind {
            ast::TypeRefKind::DynamicArray { element } => Type::DynamicArray {
                element: Box::new(self.resolve_type_ref(element)?),
            },
            ast::TypeRefKind::ArrayConstant { element, constant } => Type::Array {
                element: Box::new(self.resolve_type_ref(element)?),
                length: *self
                    .constant_lengths
                    .get(&constant.name)
                    .ok_or_else(|| Diagnostic::new("unresolved array length", constant.span))?,
            },
            ast::TypeRefKind::Array { element, length } => Type::Array {
                element: Box::new(self.resolve_type_ref(element)?),
                length: *length,
            },
            ast::TypeRefKind::Function { .. } => {
                return Err(Diagnostic::new("unresolved function type", type_ref.span));
            }
            ast::TypeRefKind::Applied(applied) => {
                let arguments = applied
                    .arguments
                    .iter()
                    .map(|ty| {
                        self.resolve_type_ref(ty)
                            .map(|ty| self.specialization_key(&ty))
                    })
                    .collect::<SemanticResult<Vec<_>>>()?;
                let id = self
                    .type_instances
                    .get(&(applied.name.clone(), arguments))
                    .ok_or_else(|| {
                        Diagnostic::new(
                            format!("unknown specialization of {}", applied.name),
                            type_ref.span,
                        )
                    })?;
                Type::Named(*id)
            }
            ast::TypeRefKind::Named(_) => resolve_type_ref(type_ref, &self.type_names)?,
        };
        check_storage(&ty, self, type_ref.span)?;
        Ok(ty)
    }

    pub fn type_definition(&self, id: TypeId) -> &TypeDefinition {
        &self.type_definitions[id.0]
    }

    pub fn function_definition(&self, id: FunctionId) -> &FunctionDefinition {
        &self.function_definitions[id.0]
    }

    pub fn resolve_function_name(&self, name: &str, span: Span) -> SemanticResult<FunctionId> {
        self.function_names
            .get(name)
            .copied()
            .ok_or_else(|| Diagnostic::new(format!("unknown function `{name}`"), span))
    }

    pub fn resolve_type_name(&self, name: &str, span: Span) -> SemanticResult<TypeId> {
        self.type_names
            .get(name)
            .copied()
            .ok_or_else(|| Diagnostic::new(format!("unknown type `{name}`"), span))
    }

    fn read_array_type(&self, expr: &Expr, bindings: &dyn BindingLookup) -> SemanticResult<Type> {
        if let ExprKind::Variable(name) = &expr.kind
            && let Some(binding) = bindings.lookup(name)
            && binding.slice_parameter
        {
            return Ok(binding.ty.clone());
        }
        self.expr_type(expr, bindings)
    }

    pub fn type_of_expr(&self, expr: &Expr, bindings: &Bindings) -> SemanticResult<Type> {
        self.expr_type(expr, bindings)
    }

    pub(crate) fn expr_type(
        &self,
        expr: &Expr,
        bindings: &dyn BindingLookup,
    ) -> SemanticResult<Type> {
        self.type_of_expr_expected(expr, bindings, None)
    }

    pub(crate) fn type_of_expr_expected(
        &self,
        expr: &Expr,
        bindings: &dyn BindingLookup,
        expected: Option<Type>,
    ) -> SemanticResult<Type> {
        let ty = type_of_expr_expected(expr, bindings, expected, self)?;
        check_storage(&ty, self, expr.span)?;
        Ok(ty)
    }

    // Specializations use interned product names, even when diagnostics
    // display the element types of a tuple.
    fn specialization_key(&self, ty: &Type) -> String {
        match ty {
            Type::Named(id) => self.type_definition(*id).name.clone(),
            Type::DynamicArray { element } => format!("[{}]", self.specialization_key(element)),
            Type::Array { element, length } => {
                format!("[{}; {length}]", self.specialization_key(element))
            }
            _ => self.type_name(ty.clone()),
        }
    }

    pub fn type_name(&self, ty: Type) -> String {
        match ty {
            Type::Bool => "bool".into(),
            Type::String => "string".into(),
            Type::Integer(integer) => integer.name().into(),
            Type::F32 => "f32".into(),
            Type::F64 => "f64".into(),
            Type::Named(id) => {
                let definition = self.type_definition(id);
                if self.applications.types.contains_key(&definition.name)
                    || self.applications.functions.contains_key(&definition.name)
                    || self
                        .applications
                        .standard_types
                        .contains_key(&definition.name)
                {
                    crate::generics::display_name(
                        &self.applications,
                        &definition.name,
                        definition.span,
                    )
                } else if crate::ast::is_tuple_type(&definition.name) {
                    let fields = definition
                        .fields
                        .iter()
                        .map(|f| self.type_name(f.ty.clone()))
                        .collect::<Vec<_>>();
                    let comma = if fields.len() == 1 { "," } else { "" };
                    format!("({}{comma})", fields.join(", "))
                } else {
                    definition.name.clone()
                }
            }
            Type::DynamicArray { element } => format!("[{}]", self.type_name(*element)),
            Type::Array { element, length } => {
                format!("[{}; {length}]", self.type_name(*element))
            }
        }
    }
}

pub fn check(program: &Program) -> SemanticResult<Bindings> {
    check_with_sources(program, &SourceMap::new())
}

pub(crate) fn check_with_sources(
    program: &Program,
    sources: &SourceMap,
) -> SemanticResult<Bindings> {
    let (lowered, applications) = crate::generics::lower(program, sources)?;
    let (program, uses) =
        crate::array_lengths::resolve(&lowered.program, sources).map_err(|e| lowered.context(e))?;
    let program = crate::sums::lower(&program).map_err(|e| lowered.context(e))?;
    let model = analyze_lowered(&program, applications, &lowered)?;
    lowered.validate_arguments(&model)?;
    if lowered
        .origins
        .iter()
        .any(|(_, g)| g.template == crate::modules::RUNTIME_ATTEMPT)
    {
        // Which function bodies are protected depends on resolved call targets.
        crate::ir::builder::lower_typed(&program, &model, lowered, uses)?;
    } else if !model.constants.is_empty()
        || program
            .items
            .iter()
            .any(|i| matches!(i, Item::FunctionDefinition(f) if f.is_const))
    {
        crate::ir::builder::check_constants(&program, &model)?;
    }
    Ok(model.bindings)
}

pub fn analyze(program: &Program) -> SemanticResult<SemanticModel> {
    let sources = &SourceMap::new();
    let (lowered, applications) = crate::generics::lower(program, sources)?;
    let (program, uses) =
        crate::array_lengths::resolve(&lowered.program, sources).map_err(|e| lowered.context(e))?;
    let program = crate::sums::lower(&program).map_err(|e| lowered.context(e))?;
    let mut model = analyze_lowered(&program, applications, &lowered)?;
    lowered.validate_arguments(&model)?;
    for definition in &model.type_definitions {
        if ast::is_tuple_type(&definition.name) {
            let arguments = definition
                .fields
                .iter()
                .map(|field| model.specialization_key(&field.ty))
                .collect();
            model
                .type_instances
                .insert((ast::TUPLE.to_owned(), arguments), definition.id);
        }
    }
    for (name, origin) in lowered.type_origins {
        model
            .type_instances
            .insert((origin.template, origin.arguments), model.type_names[&name]);
    }
    model.generic_calls = lowered
        .origins
        .into_iter()
        .flat_map(|(name, o)| o.calls.into_iter().map(move |c| (c.span, name.clone())))
        .collect();
    model.constant_lengths = uses
        .into_iter()
        .chain(lowered.array_length_uses)
        .map(|usage| (usage.name, usage.length))
        .collect();
    Ok(model)
}

fn analyze_declarations(
    program: &Program,
    applications: crate::generics::Applications,
) -> SemanticResult<SemanticModel> {
    let type_names = register_type_names(program)?;
    let type_definitions = resolve_type_definitions(program, &type_names)?;
    let function_names = register_function_names(program)?;
    let function_definitions = resolve_function_definitions(program, &type_names, &function_names)?;
    let mut model = SemanticModel {
        generic_calls: Vec::new(),
        type_instances: HashMap::new(),
        applications,
        constant_lengths: HashMap::new(),
        constants: HashMap::new(),
        bindings: HashMap::new(),
        type_definitions,
        function_definitions,
        type_names,
        function_names,
    };

    reject_infinite_types(&model)?;
    for definition in &model.type_definitions {
        check_storage(&Type::Named(definition.id), &model, definition.span)?;
    }
    for definition in &model.function_definitions {
        for parameter in &definition.parameters {
            check_storage(&parameter.ty, &model, parameter.span)?;
        }
        if let ReturnType::Value(ty) = &definition.return_type {
            check_storage(ty, &model, definition.span)?;
        }
    }
    for item in &program.items {
        if let Item::ConstantDefinition(d) = item {
            if ast::Type::from_name(&d.name).is_some()
                || ast::is_builtin_function(&d.name)
                || model.function_names.contains_key(&d.name)
                || model.type_names.contains_key(&d.name)
            {
                return Err(Diagnostic::new(
                    format!(
                        "constant name `{}` conflicts with a definition or built-in",
                        d.name
                    ),
                    d.name_span,
                ));
            }
            let ty = model.resolve_type_ref(&d.type_ref)?;
            let id = model.constants.len();
            if model.constants.insert(d.name.clone(), (id, ty)).is_some() {
                return Err(Diagnostic::new(
                    format!("duplicate constant `{}`", d.name),
                    d.name_span,
                ));
            }
        }
    }
    for item in &program.items {
        if let Item::ConstantDefinition(d) = item {
            let expected = model.constants[&d.name].1.clone();
            let actual =
                model.type_of_expr_expected(&d.value, &HashMap::new(), Some(expected.clone()))?;
            if actual != expected {
                return Err(Diagnostic::new(
                    format!(
                        "constant `{}` expects {}, found {}",
                        crate::generics::display_name(&model.applications, &d.name, d.name_span),
                        model.type_name(expected),
                        model.type_name(actual)
                    ),
                    d.value.span,
                ));
            }
        }
    }
    check_defaults(&model)?;

    let has_main = model.function_names.contains_key("main");
    let has_top_level_statements = program
        .items
        .iter()
        .any(|item| matches!(item, Item::Statement(_)));
    if has_main && has_top_level_statements {
        let main = model.function_definition(model.function_names["main"]);
        return Err(Diagnostic::new(
            "an explicit `main` function cannot be combined with top-level statements",
            main.name_span,
        ));
    }

    Ok(model)
}

pub(crate) fn analyze_lowered(
    program: &Program,
    applications: crate::generics::Applications,
    lowered: &crate::generics::Lowered,
) -> SemanticResult<SemanticModel> {
    let mut model = analyze_declarations(program, applications).map_err(|e| lowered.context(e))?;
    let mut scopes = vec![HashMap::new()];
    for item in &program.items {
        match item {
            Item::TypeAlias(_) | Item::TypeDefinition(_) | Item::ConstantDefinition(_) => {}
            Item::FunctionDefinition(function) => {
                check_function(function, &model)
                    .map_err(|e| lowered.context_for(e, Some(&function.name)))?;
            }
            Item::Statement(statement) => {
                check_statements(
                    std::slice::from_ref(statement),
                    &mut scopes,
                    0,
                    None,
                    &model,
                )
                .map_err(|e| lowered.context(e))?;
            }
        }
    }
    model.bindings = scopes.pop().expect("top-level scope must exist");
    Ok(model)
}

fn reject_constant_shadow(name: &str, span: Span, model: &SemanticModel) -> SemanticResult<()> {
    if model.constants.contains_key(name) {
        return Err(Diagnostic::new(
            format!("binding `{name}` conflicts with a constant"),
            span,
        ));
    }
    Ok(())
}

fn register_function_names(program: &Program) -> SemanticResult<HashMap<String, FunctionId>> {
    let mut names = HashMap::new();
    for item in &program.items {
        let Item::FunctionDefinition(definition) = item else {
            continue;
        };
        if ast::is_builtin_function(&definition.name) {
            return Err(Diagnostic::new(
                format!(
                    "function name `{}` is reserved for a built-in operation",
                    definition.name
                ),
                definition.name_span,
            ));
        }
        if ast::Type::from_name(&definition.name).is_some() {
            return Err(Diagnostic::new(
                format!(
                    "function name `{}` is reserved for a built-in type",
                    definition.name
                ),
                definition.name_span,
            ));
        }
        let id = FunctionId(names.len());
        if names.insert(definition.name.clone(), id).is_some() {
            return Err(Diagnostic::new(
                format!("duplicate function `{}`", definition.name),
                definition.name_span,
            ));
        }
    }
    Ok(names)
}

fn resolve_function_definitions(
    program: &Program,
    type_names: &HashMap<String, TypeId>,
    function_names: &HashMap<String, FunctionId>,
) -> SemanticResult<Vec<FunctionDefinition>> {
    let mut definitions = Vec::new();
    for item in &program.items {
        let Item::FunctionDefinition(definition) = item else {
            continue;
        };
        let mut parameter_names = HashMap::new();
        let mut parameters = Vec::new();
        for parameter in &definition.parameters {
            if parameter_names.insert(parameter.name.clone(), ()).is_some() {
                return Err(Diagnostic::new(
                    format!("duplicate parameter `{}`", parameter.name),
                    parameter.name_span,
                ));
            }
            let ty = resolve_type_ref(&parameter.type_ref, type_names)?;
            parameters.push(ParameterDefinition {
                borrow: parameter.borrow,
                name: parameter.name.clone(),
                name_span: parameter.name_span,
                ty,
                span: parameter.span,
            });
        }
        let return_type = match &definition.return_type {
            ast::ReturnTypeRef::Void(_) => ReturnType::Void,
            ast::ReturnTypeRef::Value(type_ref) => {
                let ty = resolve_type_ref(type_ref, type_names)?;
                ReturnType::Value(ty)
            }
        };
        let id = function_names[&definition.name];
        if definition.name == "main" && (!parameters.is_empty() || return_type != ReturnType::Void)
        {
            return Err(Diagnostic::new(
                "`main` must have no parameters and return void",
                definition.span,
            ));
        }
        definitions.push(FunctionDefinition {
            id,
            name: definition.name.clone(),
            name_span: definition.name_span,
            parameters,
            return_type,
            span: definition.span,
        });
    }
    Ok(definitions)
}

fn check_function(function: &ast::FunctionDefinition, model: &SemanticModel) -> SemanticResult<()> {
    let definition = model.function_definition(model.function_names[&function.name]);
    let mut parameter_scope = HashMap::new();
    for parameter in &definition.parameters {
        reject_constant_shadow(&parameter.name, parameter.name_span, model)?;
        parameter_scope.insert(
            parameter.name.clone(),
            BindingInfo {
                slice_parameter: parameter.borrow.is_some()
                    && matches!(parameter.ty, Type::DynamicArray { .. }),
                borrowed_at: parameter.borrow,
                ty: parameter.ty.clone(),
                mutable: false,
            },
        );
    }
    if function.external.is_some() {
        if definition.parameters.len() > crate::runtime::ffi::MAX_PARAMETERS {
            return Err(Diagnostic::new(
                "C functions accept at most 64 arguments",
                function.span,
            ));
        }
        for parameter in &definition.parameters {
            if !is_numeric(&parameter.ty) || parameter.borrow.is_some() {
                return Err(Diagnostic::new(
                    "C parameters require fixed-width integers or floats",
                    parameter.span,
                ));
            }
        }
        if let ReturnType::Value(ty) = &definition.return_type
            && !is_numeric(ty)
        {
            return Err(Diagnostic::new(
                "C results require a fixed-width integer, float or void",
                function.span,
            ));
        }
        return Ok(());
    }
    let mut scopes = vec![parameter_scope];
    check_statements(
        &function.body,
        &mut scopes,
        0,
        Some(&definition.return_type),
        model,
    )?;
    if matches!(definition.return_type, ReturnType::Value(_)) && !statements_exit(&function.body) {
        return Err(Diagnostic::new(
            format!(
                "function `{}` may finish without returning a value",
                function.name
            ),
            function.span,
        ));
    }
    Ok(())
}

/// Loops can finish without executing their bodies. Only direct exits from
/// this sequence count. The type checker verifies their enclosing context.
pub(crate) fn statements_exit(statements: &[Stmt]) -> bool {
    statements.iter().any(|statement| match &statement.kind {
        StmtKind::Return { .. } | StmtKind::Break | StmtKind::Continue => true,
        StmtKind::Block(body) => statements_exit(body),
        StmtKind::If {
            then_body,
            else_body,
            ..
        } => !else_body.is_empty() && statements_exit(then_body) && statements_exit(else_body),
        _ => false,
    })
}

fn register_type_names(program: &Program) -> SemanticResult<HashMap<String, TypeId>> {
    let mut names = HashMap::new();

    for item in &program.items {
        let Item::TypeDefinition(definition) = item else {
            continue;
        };
        if ast::Type::from_name(&definition.name).is_some() {
            return Err(Diagnostic::new(
                format!(
                    "type name `{}` is reserved for a built-in type",
                    definition.name
                ),
                definition.name_span,
            ));
        }
        let id = TypeId(names.len());

        if names.insert(definition.name.clone(), id).is_some() {
            return Err(Diagnostic::new(
                format!("duplicate type `{}`", definition.name),
                definition.name_span,
            ));
        }
    }

    Ok(names)
}

fn resolve_type_definitions(
    program: &Program,
    type_names: &HashMap<String, TypeId>,
) -> SemanticResult<Vec<TypeDefinition>> {
    let mut definitions = Vec::new();

    for item in &program.items {
        let Item::TypeDefinition(definition) = item else {
            continue;
        };
        let id = *type_names
            .get(&definition.name)
            .expect("registered type must have an id");
        let mut field_names = HashMap::new();
        let mut fields = Vec::new();

        for field in &definition.fields {
            let field_id = FieldId(fields.len());
            if field_names.insert(field.name.clone(), field_id).is_some() {
                return Err(Diagnostic::new(
                    format!(
                        "duplicate field `{}` in type `{}`",
                        field.name, definition.name
                    ),
                    field.name_span,
                ));
            }

            fields.push(FieldDefinition {
                id: field_id,
                name: field.name.clone(),
                name_span: field.name_span,
                ty: resolve_type_ref(&field.type_ref, type_names)?,
                type_span: field.type_ref.span,
                default: field.default.clone(),
                span: field.span,
            });
        }

        definitions.push(TypeDefinition {
            variants: definition
                .variants
                .as_ref()
                .map(|v| v.iter().map(|v| v.name.clone()).collect()),
            id,
            name: definition.name.clone(),
            name_span: definition.name_span,
            fields,
            span: definition.span,
        });
    }

    definitions.sort_by_key(|definition| definition.id.0);
    Ok(definitions)
}

fn resolve_type_name(
    name: &str,
    span: Span,
    type_names: &HashMap<String, TypeId>,
) -> SemanticResult<Type> {
    if let Some(ty) = ast::Type::from_name(name) {
        Ok(scalar_type(ty))
    } else {
        type_names
            .get(name)
            .copied()
            .map(Type::Named)
            .ok_or_else(|| Diagnostic::new(format!("unknown type `{name}`"), span))
    }
}

fn resolve_type_ref(
    type_ref: &ast::TypeRef,
    type_names: &HashMap<String, TypeId>,
) -> SemanticResult<Type> {
    let (element, length) = match &type_ref.kind {
        ast::TypeRefKind::Function { .. } => {
            return Err(Diagnostic::new("unresolved function type", type_ref.span));
        }
        ast::TypeRefKind::Applied(applied) => {
            return Err(Diagnostic::new(
                format!("unresolved generic type {}", applied.name),
                type_ref.span,
            ));
        }
        ast::TypeRefKind::Named(name) => {
            return resolve_type_name(name, type_ref.span, type_names);
        }
        ast::TypeRefKind::DynamicArray { element } => {
            return Ok(Type::DynamicArray {
                element: Box::new(resolve_type_ref(element, type_names)?),
            });
        }
        ast::TypeRefKind::Array { element, length } => (element, *length),
        ast::TypeRefKind::ArrayConstant { constant, .. } => {
            return Err(Diagnostic::new("unresolved array length", constant.span));
        }
    };
    let element = resolve_type_ref(element, type_names)?;
    Ok(Type::Array {
        element: Box::new(element),
        length,
    })
}

fn reject_infinite_types(model: &SemanticModel) -> SemanticResult<()> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Visit {
        Unvisited,
        Visiting,
        Done,
    }

    fn visit(id: TypeId, model: &SemanticModel, states: &mut [Visit]) -> SemanticResult<()> {
        states[id.0] = Visit::Visiting;

        for field in &model.type_definition(id).fields {
            let Some(next) = named_type_dependency(&field.ty) else {
                continue;
            };

            match states[next.0] {
                Visit::Visiting => {
                    return Err(Diagnostic::new(
                        format!(
                            "type `{}` has infinite size through field `{}`",
                            model.type_definition(id).name,
                            field.name.trim_start_matches('$').replace('$', ".")
                        ),
                        field.type_span,
                    ));
                }
                Visit::Unvisited => visit(next, model, states)?,
                Visit::Done => {}
            }
        }

        states[id.0] = Visit::Done;
        Ok(())
    }

    fn named_type_dependency(ty: &Type) -> Option<TypeId> {
        match ty {
            Type::Named(id) => Some(*id),
            Type::Array { element, .. } | Type::DynamicArray { element } => {
                named_type_dependency(element)
            }
            Type::Bool | Type::String | Type::Integer(_) | Type::F32 | Type::F64 => None,
        }
    }

    let mut states = vec![Visit::Unvisited; model.type_definitions.len()];
    for index in 0..states.len() {
        if states[index] == Visit::Unvisited {
            visit(TypeId(index), model, &mut states)?;
        }
    }
    Ok(())
}

fn check_storage(ty: &Type, model: &SemanticModel, span: Span) -> SemanticResult<()> {
    fn size(
        ty: &Type,
        model: &SemanticModel,
        memo: &mut HashMap<TypeId, usize>,
        depth: usize,
    ) -> Option<usize> {
        if depth >= 128 {
            return None;
        }
        let slots = match ty {
            Type::DynamicArray { element } => {
                size(element, model, memo, depth + 1)?;
                2
            }
            Type::Array { element, length } => {
                size(element, model, memo, depth + 1)?.checked_mul(*length)?
            }
            Type::Named(id) => {
                if let Some(value) = memo.get(id) {
                    return Some(*value);
                }
                let mut total = 0usize;
                for field in &model.type_definition(*id).fields {
                    total = total.checked_add(size(&field.ty, model, memo, depth + 1)?)?;
                    if total > 100_000 {
                        return None;
                    }
                }
                let total = total.max(1);
                memo.insert(*id, total);
                total
            }
            _ => 1,
        };
        (slots <= 100_000).then_some(slots)
    }
    size(ty, model, &mut HashMap::new(), 0)
        .map(|_| ())
        .ok_or_else(|| {
            Diagnostic::new(
                "aggregate storage exceeds 100000 scalar slots or depth 128",
                span,
            )
        })
}

fn check_defaults(model: &SemanticModel) -> SemanticResult<()> {
    let bindings = HashMap::new();

    for definition in &model.type_definitions {
        for field in &definition.fields {
            let Some(default) = &field.default else {
                continue;
            };
            let actual = model.type_of_expr_expected(default, &bindings, Some(field.ty.clone()))?;
            if actual != field.ty {
                return Err(Diagnostic::new(
                    format!(
                        "default for field `{}` expects {}, found {}",
                        field.name,
                        model.type_name(field.ty.clone()),
                        model.type_name(actual)
                    ),
                    default.span,
                ));
            }
        }
    }
    Ok(())
}

fn check_statements(
    statements: &[Stmt],
    scopes: &mut Vec<Bindings>,
    loop_depth: usize,
    return_type: Option<&ReturnType>,
    model: &SemanticModel,
) -> SemanticResult<()> {
    for statement in statements {
        let bindings: &dyn BindingLookup = scopes;

        match &statement.kind {
            StmtKind::Propagate { operator, .. } => {
                return Err(crate::modules::invalid_propagation(*operator));
            }
            StmtKind::TupleBinding { .. } => {
                unreachable!("tuple bindings expand before type checking")
            }
            StmtKind::Block(body) => {
                scopes.push(HashMap::new());
                check_statements(body, scopes, loop_depth, return_type, model)?;
                scopes.pop();
            }
            StmtKind::Match { .. } | StmtKind::BindingElse { .. } => {
                unreachable!("match is elaborated before semantic analysis")
            }
            StmtKind::ForEach {
                index,
                value,
                mode,
                header_span,
                ..
            } => {
                let mut active = LocalBindings::new(bindings);
                let (ty, owner) = if matches!(mode, ast::IterationMode::Snapshot) {
                    (model.expr_type(value, bindings)?, None)
                } else {
                    let (ty, source) = borrow_array(model, &mut active, value, *header_span)?;
                    (ty, Some(source))
                };
                if !matches!(ty, Type::Array { .. } | Type::DynamicArray { .. }) {
                    return Err(Diagnostic::new(
                        format!(
                            "for-in expects a fixed or dynamic array, found {}",
                            model.type_name(ty)
                        ),
                        value.span,
                    ));
                }
                if let Some(index) = index
                    && index.mutable
                {
                    return Err(Diagnostic::new(
                        "for-in index binding must be immutable",
                        index.span,
                    ));
                }
                let expanded = crate::iteration::expand(statement);
                let mut scope = active.local;
                let mut setup = expanded.setup.as_slice();
                if let Some(mut source) = owner {
                    // The loop reads through the captured binding for the lifetime of this scope.
                    let Some((
                        Stmt {
                            kind: StmtKind::Binding { name: capture, .. },
                            ..
                        },
                        rest,
                    )) = setup.split_first()
                    else {
                        unreachable!("iteration expansion captures its source first");
                    };
                    source.ty = ty;
                    scope.insert(capture.clone(), source);
                    setup = rest;
                }
                scopes.push(scope);
                check_statements(setup, scopes, loop_depth, return_type, model)?;
                check_statements(
                    std::slice::from_ref(&expanded.iteration),
                    scopes,
                    loop_depth,
                    return_type,
                    model,
                )?;
                scopes.pop();
            }
            StmtKind::Binding {
                mutable,
                name,
                type_spec,
                value,
            } => {
                reject_constant_shadow(name, statement.span, model)?;
                if scopes
                    .last()
                    .expect("current scope must exist")
                    .contains_key(name)
                {
                    return Err(Diagnostic::new(
                        format!("duplicate binding `{name}`"),
                        statement.span,
                    ));
                }

                let value_type = match type_spec {
                    TypeSpec::Explicit(expected) => {
                        let expected = model.resolve_type_ref(expected)?;
                        // 左辺の明示型を右辺へ渡す
                        let actual =
                            model.type_of_expr_expected(value, bindings, Some(expected.clone()))?;

                        if actual != expected {
                            return Err(Diagnostic::new(
                                format!(
                                    "type mismatch for `{}`: expected {}, found {}",
                                    if name.starts_with("$match") {
                                        "match subject"
                                    } else {
                                        name
                                    },
                                    model.type_name(expected),
                                    model.type_name(actual),
                                ),
                                value.span,
                            ));
                        }

                        expected
                    }

                    TypeSpec::Infer => {
                        // inferの場合は文脈なしで推論
                        model.expr_type(value, bindings)?
                    }
                };

                scopes.last_mut().expect("current scope must exist").insert(
                    name.clone(),
                    BindingInfo {
                        slice_parameter: false,
                        borrowed_at: None,
                        ty: value_type,
                        mutable: *mutable,
                    },
                );
            }

            StmtKind::Assignment { target, value } => {
                if model.constants.contains_key(&target.name) {
                    return Err(Diagnostic::new(
                        "cannot assign to a constant",
                        target.name_span,
                    ));
                }
                let binding = bindings.lookup(&target.name).cloned().ok_or_else(|| {
                    Diagnostic::new(
                        format!("unknown binding `{}`", target.name),
                        target.name_span,
                    )
                })?;

                if let Some(span) = binding.borrowed_at {
                    let name = &target.name;
                    // A loop over a field protects its owner in a nested scope.
                    // A whole-record borrow comes from the parameter list.
                    let message = match binding.ty {
                        Type::Named(_)
                            if scopes[0]
                                .get(name)
                                .is_some_and(|p| p.borrowed_at == Some(span)) =>
                        {
                            format!("cannot assign to borrowed record `{name}`")
                        }
                        Type::Named(_) => {
                            format!("cannot assign to `{name}` while it contains a borrowed array")
                        }
                        _ => format!("cannot assign to borrowed array `{name}`"),
                    };
                    return Err(Diagnostic::new(
                        format!(
                            "{message}; borrow at source={} bytes={}..{}",
                            span.source_id().index(),
                            span.start(),
                            span.end()
                        ),
                        target.name_span,
                    ));
                }
                if !binding.mutable {
                    return Err(Diagnostic::new(
                        format!("cannot assign to immutable binding `{}`", target.name),
                        target.name_span,
                    ));
                }

                let mut target_ty = binding.ty;
                for projection in &target.projections {
                    let AssignmentProjection::Index { index, span } = projection;
                    let (Type::Array { element, .. } | Type::DynamicArray { element }) = target_ty
                    else {
                        return Err(Diagnostic::new(
                            format!(
                                "cannot index assignment target of type {}",
                                model.type_name(target_ty)
                            ),
                            *span,
                        ));
                    };

                    let index_ty = model.type_of_expr_expected(
                        index,
                        bindings,
                        Some(Type::Integer(IntegerType::I64)),
                    )?;
                    if index_ty != Type::Integer(IntegerType::I64) {
                        return Err(Diagnostic::new(
                            format!(
                                "array index must be i64, found {}",
                                model.type_name(index_ty)
                            ),
                            index.span,
                        ));
                    }
                    target_ty = *element;
                }

                let actual =
                    model.type_of_expr_expected(value, bindings, Some(target_ty.clone()))?;

                if actual != target_ty {
                    return Err(Diagnostic::new(
                        format!(
                            "type mismatch for assignment to `{}`: expected {}, found {}",
                            target.name,
                            model.type_name(target_ty),
                            model.type_name(actual),
                        ),
                        value.span,
                    ));
                }
            }

            StmtKind::Print { value } => {
                model.expr_type(value, bindings)?;
            }

            StmtKind::Call { value } | StmtKind::Defer { value } => {
                if let ExprKind::Binary {
                    op: BinaryOp::Wrapping(op),
                    ..
                } = &value.kind
                {
                    let ty = model.expr_type(value, bindings)?;
                    return Err(Diagnostic::new(
                        format!(
                            "the {} result of function `{}` must be used",
                            model.type_name(ty),
                            op.name()
                        ),
                        value.span,
                    ));
                }
                if let ExprKind::GenericCall(call) = &value.kind
                    && call.is_array_constructor()
                {
                    let ty = model.expr_type(value, bindings)?;
                    return Err(Diagnostic::new(
                        format!(
                            "the {} result of function `{}` must be used",
                            model.type_name(ty),
                            call.name
                        ),
                        value.span,
                    ));
                }
                let ExprKind::Call {
                    name,
                    name_span,
                    arguments,
                } = &value.kind
                else {
                    unreachable!("parser only creates call statements from calls")
                };
                if matches!(statement.kind, StmtKind::Defer { .. }) {
                    if matches!(name.as_str(), "array_try_push" | "array_reserve") {
                        return Err(Diagnostic::new(
                            format!(
                                "defer saves argument values, but `{name}` needs a mutable array binding"
                            ),
                            *name_span,
                        ));
                    }
                    if let Some(arg) = arguments
                        .iter()
                        .find(|arg| matches!(arg.kind, ExprKind::BorrowSlice(_)))
                    {
                        return Err(Diagnostic::new(
                            "defer saves argument values until block exit; a borrowed slice or record lasts only for the call",
                            arg.span,
                        ));
                    }
                }
                if let ReturnType::Value(ty) =
                    check_call(name, *name_span, arguments, bindings, model)?
                {
                    return Err(Diagnostic::new(
                        format!(
                            "the {} result of function `{name}` must be used",
                            model.type_name(ty)
                        ),
                        value.span,
                    ));
                }
            }

            StmtKind::Return { value } => {
                let Some(expected) = return_type else {
                    return Err(Diagnostic::new(
                        "return can only be used inside a function",
                        statement.span,
                    ));
                };
                match (expected, value) {
                    (ReturnType::Void, None) => {}
                    (ReturnType::Void, Some(value)) => {
                        return Err(Diagnostic::new(
                            "a void function cannot return a value",
                            value.span,
                        ));
                    }
                    (ReturnType::Value(expected), Some(value)) => {
                        let actual =
                            model.type_of_expr_expected(value, bindings, Some(expected.clone()))?;
                        if actual != *expected {
                            return Err(Diagnostic::new(
                                format!(
                                    "return expects {}, found {}",
                                    model.type_name(expected.clone()),
                                    model.type_name(actual)
                                ),
                                value.span,
                            ));
                        }
                    }
                    (ReturnType::Value(expected), None) => {
                        return Err(Diagnostic::new(
                            format!(
                                "return requires a {} value",
                                model.type_name(expected.clone())
                            ),
                            statement.span,
                        ));
                    }
                }
            }

            StmtKind::If {
                condition,
                then_body,
                else_body,
            } => {
                let condition_ty =
                    model.type_of_expr_expected(condition, bindings, Some(Type::Bool))?;

                if condition_ty != Type::Bool {
                    return Err(Diagnostic::new(
                        format!(
                            "if condition must be bool, found {}",
                            model.type_name(condition_ty)
                        ),
                        condition.span,
                    ));
                }

                scopes.push(HashMap::new());
                check_statements(then_body, scopes, loop_depth, return_type, model)?;
                scopes.pop();

                scopes.push(HashMap::new());
                check_statements(else_body, scopes, loop_depth, return_type, model)?;
                scopes.pop();
            }

            StmtKind::While { condition, body } => {
                let condition_ty =
                    model.type_of_expr_expected(condition, bindings, Some(Type::Bool))?;

                if condition_ty != Type::Bool {
                    return Err(Diagnostic::new(
                        format!(
                            "while condition must be bool, found {}",
                            model.type_name(condition_ty)
                        ),
                        condition.span,
                    ));
                }

                scopes.push(HashMap::new());
                check_statements(body, scopes, loop_depth + 1, return_type, model)?;
                scopes.pop();
            }

            StmtKind::For {
                initializer,
                condition,
                update,
                body,
            } => {
                scopes.push(HashMap::new());
                check_statements(
                    std::slice::from_ref(initializer),
                    scopes,
                    loop_depth,
                    return_type,
                    model,
                )?;

                let bindings: &dyn BindingLookup = scopes;
                let condition_ty =
                    model.type_of_expr_expected(condition, bindings, Some(Type::Bool))?;

                if condition_ty != Type::Bool {
                    return Err(Diagnostic::new(
                        format!(
                            "for condition must be bool, found {}",
                            model.type_name(condition_ty)
                        ),
                        condition.span,
                    ));
                }

                check_statements(
                    std::slice::from_ref(update),
                    scopes,
                    loop_depth,
                    return_type,
                    model,
                )?;

                scopes.push(HashMap::new());
                check_statements(body, scopes, loop_depth + 1, return_type, model)?;
                scopes.pop();
                scopes.pop();
            }

            StmtKind::Flush => {}
            StmtKind::Break => {
                if loop_depth == 0 {
                    return Err(Diagnostic::new(
                        "break can only be used inside a loop",
                        statement.span,
                    ));
                }
            }

            StmtKind::Continue => {
                if loop_depth == 0 {
                    return Err(Diagnostic::new(
                        "continue can only be used inside a loop",
                        statement.span,
                    ));
                }
            }
        }
    }

    Ok(())
}

fn type_of_expr_expected(
    expr: &Expr,
    bindings: &dyn BindingLookup,
    expected: Option<Type>,
    model: &SemanticModel,
) -> SemanticResult<Type> {
    match &expr.kind {
        ExprKind::FunctionRef { .. } => {
            Err(Diagnostic::new("unresolved function value", expr.span))
        }
        ExprKind::Match { .. } => unreachable!("match is lowered before type checking"),
        ExprKind::Let {
            name,
            type_ref,
            value,
            body,
        } => {
            let ty = model.resolve_type_ref(type_ref)?;
            let actual = type_of_expr_expected(value, bindings, Some(ty.clone()), model)?;
            if actual != ty {
                return Err(Diagnostic::new(
                    "match subject or payload type mismatch",
                    value.span,
                ));
            }
            if model.constants.contains_key(name) {
                return Err(Diagnostic::new(
                    format!("binding conflicts with constant {name}"),
                    expr.span,
                ));
            }
            let mut locals = LocalBindings::new(bindings);
            locals.insert(
                name.clone(),
                BindingInfo {
                    ty,
                    mutable: false,
                    slice_parameter: false,
                    borrowed_at: None,
                },
            );
            type_of_expr_expected(body, &locals, expected, model)
        }
        ExprKind::Conditional {
            condition,
            then_value,
            else_value,
            syntax,
        } => {
            let test = type_of_expr_expected(condition, bindings, Some(Type::Bool), model)?;
            if test != Type::Bool {
                return Err(Diagnostic::new(
                    match syntax {
                        crate::source::SelectionSyntax::Match => {
                            "match guard must have type bool".into()
                        }
                        crate::source::SelectionSyntax::If => {
                            format!("if condition must be bool, found {}", model.type_name(test))
                        }
                    },
                    condition.span,
                ));
            }
            let ty = type_of_expr_expected(then_value, bindings, expected.clone(), model)?;
            let other = type_of_expr_expected(
                else_value,
                bindings,
                expected.or_else(|| Some(ty.clone())),
                model,
            )?;
            if ty != other {
                return Err(Diagnostic::new(
                    match syntax {
                        crate::source::SelectionSyntax::Match => {
                            "match expression arms must have the same type".into()
                        }
                        crate::source::SelectionSyntax::If => format!(
                            "both branches must have the same type, expected {}, found {}",
                            model.type_name(ty),
                            model.type_name(other)
                        ),
                    },
                    else_value.span,
                ));
            }
            Ok(ty)
        }
        ExprKind::Convert {
            target,
            value,
            mode,
            ..
        } => {
            let target_ty = model.resolve_type_ref(target)?;
            if !is_numeric(&target_ty) {
                return Err(Diagnostic::new(
                    "conversion target must be a numeric type",
                    target.span,
                ));
            }
            // 変換先の期待型を入力へ伝えると、変換前の計算の意味が変わってしまいます。
            let input_ty = model.expr_type(value, bindings)?;
            if !is_numeric(&input_ty) {
                return Err(Diagnostic::new(
                    format!(
                        "numeric conversion requires a numeric value, found {}",
                        model.type_name(input_ty)
                    ),
                    value.span,
                ));
            }
            if mode.rounding().is_some() {
                if !matches!(target_ty, Type::Integer(_)) {
                    return Err(Diagnostic::new(
                        format!("{} target must be an integer type", mode.name()),
                        target.span,
                    ));
                }
                if !matches!(input_ty, Type::F32 | Type::F64) {
                    return Err(Diagnostic::new(
                        format!("{} requires an f32 or f64 value", mode.name()),
                        value.span,
                    ));
                }
            }
            Ok(target_ty)
        }
        ExprKind::GenericCall(call) if call.is_array_constructor() => {
            let [ast::GenericArgument::Type(element)] = call.generic_arguments.as_slice() else {
                return Err(Diagnostic::new(
                    format!("{} requires exactly one explicit element type", call.name),
                    expr.span,
                ));
            };
            if call.name == "array_empty" {
                if !call.arguments.is_empty() {
                    return Err(Diagnostic::new(
                        "array_empty expects 0 arguments",
                        expr.span,
                    ));
                }
                return Ok(Type::DynamicArray {
                    element: Box::new(model.resolve_type_ref(element)?),
                });
            }
            if call.arguments.len() != 2 {
                return Err(Diagnostic::new(
                    "array_repeat expects 2 arguments",
                    expr.span,
                ));
            }
            let element = model.resolve_type_ref(element)?;
            let actual =
                model.type_of_expr_expected(&call.arguments[0], bindings, Some(element.clone()))?;
            if actual != element {
                return Err(Diagnostic::new(
                    format!(
                        "array_repeat expected {}, found {}",
                        model.type_name(element),
                        model.type_name(actual)
                    ),
                    call.arguments[0].span,
                ));
            }
            let count = model.type_of_expr_expected(
                &call.arguments[1],
                bindings,
                Some(Type::Integer(IntegerType::I64)),
            )?;
            if count != Type::Integer(IntegerType::I64) {
                return Err(Diagnostic::new(
                    "array_repeat count must be i64",
                    call.arguments[1].span,
                ));
            }
            Ok(Type::DynamicArray {
                element: Box::new(element),
            })
        }
        ExprKind::GenericCall(call) => {
            let name = model
                .generic_calls
                .iter()
                .find(|(span, _)| *span == expr.span)
                .map(|(_, name)| name.clone())
                .ok_or_else(|| {
                    Diagnostic::new("generic call has not been instantiated", expr.span)
                })?;
            let concrete = Expr {
                span: expr.span,
                kind: ExprKind::Call {
                    name,
                    name_span: call.name_span,
                    arguments: call.arguments.clone(),
                },
            };
            type_of_expr_expected(&concrete, bindings, expected, model)
        }
        ExprKind::Boolean(_) => Ok(Type::Bool),
        ExprKind::String(_) => Ok(Type::String),

        ExprKind::Integer(literal) => {
            let ty = literal
                .explicit_type()
                .or(match expected {
                    Some(Type::Integer(ty)) => Some(ty),
                    _ => None,
                })
                .unwrap_or(IntegerType::I64);
            resolve_integer_literal(literal, ty, false, expr.span)?;
            Ok(Type::Integer(ty))
        }

        ExprKind::Float { explicit_type, .. } => {
            // suffix付きなら絶対その型
            if let Some(ty) = explicit_type {
                return Ok(scalar_type(*ty));
            }

            // suffixなしなら文脈を見る
            match expected {
                Some(Type::F32) => Ok(Type::F32),
                Some(Type::F64) => Ok(Type::F64),

                // 文脈なしのfloatはf64
                _ => Ok(Type::F64),
            }
        }

        ExprKind::BorrowSlice(_) => Err(Diagnostic::new(
            "borrow requires a borrowed slice parameter or a borrowed record parameter",
            expr.span,
        )),
        ExprKind::Variable(name) if bindings.lookup(name).is_some_and(|b| b.slice_parameter) => {
            Err(Diagnostic::new(
                "use array_copy to keep a borrowed slice",
                expr.span,
            ))
        }
        ExprKind::Variable(name) => bindings
            .lookup(name)
            .map(|binding| binding.ty.clone())
            .or_else(|| model.constants.get(name).map(|(_, ty)| ty.clone()))
            .ok_or_else(|| Diagnostic::new(format!("unknown binding `{name}`"), expr.span)),

        ExprKind::Array(values) => {
            let (element, length) = match expected {
                Some(Type::Array { element, length }) => {
                    if values.len() != length {
                        return Err(Diagnostic::new(
                            format!(
                                "array length mismatch: expected {length} values, found {}",
                                values.len()
                            ),
                            expr.span,
                        ));
                    }
                    (element, length)
                }
                _ => {
                    let first = values.first().expect("parser rejects empty array literals");
                    let first_ty = model.expr_type(first, bindings)?;
                    (Box::new(first_ty), values.len())
                }
            };
            let expected_element = *element;
            for value in values {
                let actual =
                    model.type_of_expr_expected(value, bindings, Some(expected_element.clone()))?;
                if actual != expected_element {
                    return Err(Diagnostic::new(
                        format!(
                            "array element expects {}, found {}",
                            model.type_name(expected_element.clone()),
                            model.type_name(actual)
                        ),
                        value.span,
                    ));
                }
            }
            Ok(Type::Array {
                element: Box::new(expected_element),
                length,
            })
        }

        ExprKind::Index { base, index } => {
            let base_ty = model.read_array_type(base, bindings)?;
            let (kind, element) = match base_ty {
                Type::String => ("string", Type::Integer(IntegerType::U8)),
                Type::Array { element, .. } | Type::DynamicArray { element } => ("array", *element),
                _ => {
                    return Err(Diagnostic::new(
                        format!("cannot index value of type {}", model.type_name(base_ty)),
                        base.span,
                    ));
                }
            };
            let index_ty = model.type_of_expr_expected(
                index,
                bindings,
                Some(Type::Integer(IntegerType::I64)),
            )?;
            if index_ty != Type::Integer(IntegerType::I64) {
                return Err(Diagnostic::new(
                    format!(
                        "{kind} index must be i64, found {}",
                        model.type_name(index_ty)
                    ),
                    index.span,
                ));
            }
            Ok(element)
        }

        ExprKind::Construct {
            type_name,
            type_name_span,
            base,
            fields,
            ..
        } => {
            let type_id = model.resolve_type_name(type_name, *type_name_span)?;
            let definition = model.type_definition(type_id);
            let mut supplied = vec![false; definition.fields.len()];
            if let Some(base) = base {
                let actual = model.expr_type(base, bindings)?;
                if actual != Type::Named(type_id) {
                    return Err(Diagnostic::new(
                        format!(
                            "update base expects {}, found {}",
                            type_name,
                            model.type_name(actual)
                        ),
                        base.span,
                    ));
                }
            }

            for field_value in fields {
                let field = definition
                    .fields
                    .iter()
                    .find(|field| field.name == field_value.name)
                    .ok_or_else(|| {
                        Diagnostic::new(
                            format!("type `{type_name}` has no field `{}`", field_value.name),
                            field_value.name_span,
                        )
                    })?;

                if supplied[field.id.0] {
                    return Err(Diagnostic::new(
                        format!("field `{}` is specified more than once", field.name),
                        field_value.name_span,
                    ));
                }

                let actual = model.type_of_expr_expected(
                    &field_value.value,
                    bindings,
                    Some(field.ty.clone()),
                )?;
                if actual != field.ty {
                    return Err(Diagnostic::new(
                        format!(
                            "field `{}` expects {}, found {}",
                            field.name.trim_start_matches('$').replace('$', "."),
                            model.type_name(field.ty.clone()),
                            model.type_name(actual)
                        ),
                        field_value.value.span,
                    ));
                }
                supplied[field.id.0] = true;
            }

            for field in &definition.fields {
                if base.is_none() && !supplied[field.id.0] && field.default.is_none() {
                    return Err(Diagnostic::new(
                        format!("missing field `{}` for type `{type_name}`", field.name),
                        expr.span,
                    ));
                }
            }

            Ok(Type::Named(type_id))
        }

        ExprKind::FieldAccess {
            base,
            field_name,
            field_name_span,
        } => {
            let base_type = model.expr_type(base, bindings)?;
            let Type::Named(type_id) = base_type else {
                return Err(Diagnostic::new(
                    format!(
                        "cannot access field `{field_name}` on {}",
                        model.type_name(base_type)
                    ),
                    *field_name_span,
                ));
            };
            let definition = model.type_definition(type_id);
            definition
                .fields
                .iter()
                .find(|field| field.name == *field_name)
                .map(|field| field.ty.clone())
                .ok_or_else(|| {
                    Diagnostic::new(
                        format!("type `{}` has no field `{field_name}`", definition.name),
                        *field_name_span,
                    )
                })
        }

        ExprKind::Call {
            name,
            name_span,
            arguments,
        } => match check_call(name, *name_span, arguments, bindings, model)? {
            ReturnType::Value(ty) => Ok(ty),
            ReturnType::Void => Err(Diagnostic::new(
                format!("void function `{name}` does not produce a value"),
                expr.span,
            )),
        },

        ExprKind::Unary { op, value } => match op {
            crate::ast::UnaryOp::Negate => {
                if let ExprKind::Integer(literal) = &value.kind {
                    let ty = literal
                        .explicit_type()
                        .or(match expected {
                            Some(Type::Integer(ty)) => Some(ty),
                            _ => None,
                        })
                        .unwrap_or(IntegerType::I64);
                    resolve_integer_literal(literal, ty, true, expr.span)?;
                    return Ok(Type::Integer(ty));
                }

                let ty = type_of_expr_expected(value, bindings, expected, model)?;

                if !is_numeric(&ty) || matches!(ty, Type::Integer(integer) if !integer.is_signed())
                {
                    return Err(Diagnostic::new(
                        format!("cannot apply `-` to {}", model.type_name(ty)),
                        expr.span,
                    ));
                }

                Ok(ty)
            }

            crate::ast::UnaryOp::BitNot => {
                let ty = type_of_expr_expected(value, bindings, expected, model)?;
                if !matches!(ty, Type::Integer(_)) {
                    return Err(Diagnostic::new(
                        format!("cannot apply `~` to {}", model.type_name(ty)),
                        expr.span,
                    ));
                }
                Ok(ty)
            }
            crate::ast::UnaryOp::Not => {
                let ty = type_of_expr_expected(value, bindings, Some(Type::Bool), model)?;

                if ty != Type::Bool {
                    return Err(Diagnostic::new(
                        format!("cannot apply `!` to {}", model.type_name(ty)),
                        expr.span,
                    ));
                }

                Ok(Type::Bool)
            }
        },

        ExprKind::Logical { op, left, right } => {
            // 実行時に省略される右辺にも、通常どおり名前解決と型検査を行います。
            for operand in [left, right] {
                let ty = type_of_expr_expected(operand, bindings, Some(Type::Bool), model)?;
                if ty != Type::Bool {
                    let operator = match op {
                        crate::ast::LogicalOp::And => "&&",
                        crate::ast::LogicalOp::Or => "||",
                    };
                    return Err(Diagnostic::new(
                        format!(
                            "`{operator}` requires bool operands, found {}",
                            model.type_name(ty)
                        ),
                        operand.span,
                    ));
                }
            }
            Ok(Type::Bool)
        }
        ExprKind::Binary { op, left, right } => {
            let (left_type, right_type) = if is_comparison(*op) {
                comparison_operand_types(left, right, bindings, model)?
            } else {
                // 既定型へ確定する前に、式全体から整数型の手掛かりを集めます。
                let expected =
                    expected.or_else(|| integer_hint(expr, bindings, model).map(Type::Integer));
                (
                    type_of_expr_expected(left, bindings, expected.clone(), model)?,
                    type_of_expr_expected(right, bindings, expected, model)?,
                )
            };

            if left_type != right_type {
                return Err(Diagnostic::new(
                    format!(
                        "cannot apply `{}` to {} and {}",
                        operator_name(*op),
                        model.type_name(left_type),
                        model.type_name(right_type),
                    ),
                    expr.span,
                ));
            }

            if matches!(
                left_type,
                Type::Named(_) | Type::Array { .. } | Type::DynamicArray { .. }
            ) && !matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
            {
                return Err(Diagnostic::new(
                    format!(
                        "cannot apply `{}` to {}",
                        operator_name(*op),
                        model.type_name(left_type)
                    ),
                    expr.span,
                ));
            }

            if is_integer_operation(*op) {
                if !matches!(left_type, Type::Integer(_)) {
                    return Err(Diagnostic::new(
                        format!(
                            "cannot apply `{}` to {}",
                            operator_name(*op),
                            model.type_name(left_type)
                        ),
                        expr.span,
                    ));
                }
                Ok(left_type)
            } else if is_arithmetic(*op) {
                if !is_numeric(&left_type) {
                    return Err(Diagnostic::new(
                        format!(
                            "cannot apply `{}` to {}",
                            operator_name(*op),
                            model.type_name(left_type),
                        ),
                        expr.span,
                    ));
                }

                Ok(left_type)
            } else if is_ordering(*op) {
                if !is_numeric(&left_type) {
                    return Err(Diagnostic::new(
                        format!(
                            "cannot apply `{}` to {}",
                            operator_name(*op),
                            model.type_name(left_type),
                        ),
                        expr.span,
                    ));
                }

                Ok(Type::Bool)
            } else {
                Ok(Type::Bool)
            }
        }
    }
}

fn integer_hint(
    expr: &Expr,
    bindings: &dyn BindingLookup,
    model: &SemanticModel,
) -> Option<IntegerType> {
    match &expr.kind {
        ExprKind::Integer(literal) => literal.explicit_type(),
        ExprKind::Binary { op, left, right } if is_arithmetic(*op) || is_integer_operation(*op) => {
            integer_hint(left, bindings, model).or_else(|| integer_hint(right, bindings, model))
        }
        ExprKind::Unary { value, .. } => integer_hint(value, bindings, model),
        ExprKind::Variable(_)
        | ExprKind::Call { .. }
        | ExprKind::GenericCall(_)
        | ExprKind::Index { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Convert { .. } => match model.expr_type(expr, bindings).ok()? {
            Type::Integer(ty) => Some(ty),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn resolve_integer_literal(
    literal: &ast::IntegerLiteral,
    ty: IntegerType,
    negative: bool,
    span: Span,
) -> SemanticResult<i128> {
    if negative && !ty.is_signed() {
        return Err(Diagnostic::new(
            format!("cannot apply `-` to {}", ty.name()),
            span,
        ));
    }
    let range_error = || {
        Diagnostic::new(
            format!("integer literal does not fit in {}", ty.name()),
            span,
        )
    };
    let magnitude = literal.digits().parse::<u64>().map_err(|_| range_error())?;
    let value = if negative {
        -(magnitude as i128)
    } else {
        magnitude as i128
    };
    if value < ty.minimum() || value > ty.maximum() {
        return Err(range_error());
    }
    Ok(value)
}

fn check_call(
    name: &str,
    name_span: Span,
    arguments: &[Expr],
    bindings: &dyn BindingLookup,
    model: &SemanticModel,
) -> SemanticResult<ReturnType> {
    if ast::is_array_constructor(name) {
        return Err(Diagnostic::new(
            format!("{name} requires explicit ::<T> element type"),
            name_span,
        ));
    }
    if matches!(name, "array_try_push" | "array_reserve") {
        let [array, item] = arguments else {
            return Err(Diagnostic::new(
                format!("{name} expects two arguments"),
                name_span,
            ));
        };
        let ExprKind::Variable(target) = &array.kind else {
            return Err(Diagnostic::new(
                format!("{name} requires a mutable dynamic array variable"),
                array.span,
            ));
        };
        let ty = model.read_array_type(array, bindings)?;
        let Type::DynamicArray { element } = ty else {
            return Err(Diagnostic::new(
                format!("{name} requires a dynamic array"),
                array.span,
            ));
        };
        let binding = bindings.lookup(target).ok_or_else(|| {
            Diagnostic::new(format!("{name} requires a mutable variable"), array.span)
        })?;
        if let Some(span) = binding.borrowed_at {
            return Err(Diagnostic::new(
                format!(
                    "cannot call {name} on borrowed array `{target}`; borrow at source={} bytes={}..{}",
                    span.source_id().index(),
                    span.start(),
                    span.end()
                ),
                array.span,
            ));
        }
        if !binding.mutable {
            return Err(Diagnostic::new(
                format!("cannot call {name} on immutable binding `{target}`"),
                array.span,
            ));
        }
        let expected = if name == "array_reserve" {
            Type::Integer(IntegerType::I64)
        } else {
            *element
        };
        let actual = model.type_of_expr_expected(item, bindings, Some(expected.clone()))?;
        if actual != expected {
            return Err(Diagnostic::new(
                format!(
                    "{name} expected {}, found {}",
                    model.type_name(expected),
                    model.type_name(actual)
                ),
                item.span,
            ));
        }
        return Ok(if name == "array_reserve" {
            ReturnType::Void
        } else {
            ReturnType::Value(Type::Bool)
        });
    }
    if ast::is_array_copy(name) {
        let count = match name {
            "array_copy" => 1,
            "array_append" => 2,
            _ => 3,
        };
        if arguments.len() != count {
            return Err(Diagnostic::new(
                format!(
                    "{name} expects {count} arguments, found {}",
                    arguments.len()
                ),
                name_span,
            ));
        }
        let actual = model.read_array_type(&arguments[0], bindings)?;
        let (Type::Array { element, .. } | Type::DynamicArray { element }) = actual else {
            return Err(Diagnostic::new(
                format!("{name} expects an array, found {}", model.type_name(actual)),
                arguments[0].span,
            ));
        };
        if name == "array_append" {
            let item = &arguments[1];
            let actual = model.type_of_expr_expected(item, bindings, Some(*element.clone()))?;
            if actual != *element {
                return Err(Diagnostic::new(
                    format!(
                        "array_append expected {}, found {}",
                        model.type_name(*element),
                        model.type_name(actual)
                    ),
                    item.span,
                ));
            }
            return Ok(ReturnType::Value(Type::DynamicArray { element }));
        }
        for bound in &arguments[1..] {
            if model.type_of_expr_expected(
                bound,
                bindings,
                Some(Type::Integer(IntegerType::I64)),
            )? != Type::Integer(IntegerType::I64)
            {
                return Err(Diagnostic::new(
                    "array range bounds must be i64",
                    bound.span,
                ));
            }
        }
        return Ok(ReturnType::Value(Type::DynamicArray { element }));
    }
    if name == "$string_byte_at" {
        if arguments.len() != 2 {
            return Err(Diagnostic::new(
                "string byte access expects string and i64",
                name_span,
            ));
        }
        for (argument, expected) in arguments
            .iter()
            .zip([Type::String, Type::Integer(IntegerType::I64)])
        {
            if model.type_of_expr_expected(argument, bindings, Some(expected.clone()))? != expected
            {
                return Err(Diagnostic::new(
                    "invalid string byte operand type",
                    argument.span,
                ));
            }
        }
        return Ok(ReturnType::Value(Type::Integer(IntegerType::I64)));
    }
    if name == "$string_from_utf8_bytes" {
        if arguments.len() != 1 {
            return Err(Diagnostic::new(
                "string_from_utf8_bytes expects 1 argument ([u8])",
                name_span,
            ));
        }
        let expected = Type::DynamicArray {
            element: Box::new(Type::Integer(IntegerType::U8)),
        };
        if !matches!(arguments[0].kind, ExprKind::Variable(_))
            || model.read_array_type(&arguments[0], bindings)? != expected
        {
            return Err(Diagnostic::new(
                "string_from_utf8_bytes expects a named [u8] binding",
                arguments[0].span,
            ));
        }
        return Ok(ReturnType::Value(Type::String));
    }
    if name == "$monotonic_ns" {
        if !arguments.is_empty() {
            return Err(Diagnostic::new(
                "monotonic_ns expects no parameters",
                name_span,
            ));
        }
        return Ok(ReturnType::Value(Type::Integer(IntegerType::U64)));
    }
    if name == "$arg_count" {
        if !arguments.is_empty() {
            return Err(Diagnostic::new(
                "argument count expects no parameters",
                name_span,
            ));
        }
        return Ok(ReturnType::Value(Type::Integer(IntegerType::I64)));
    }
    if name == "$arg_get" {
        if arguments.len() != 1 {
            return Err(Diagnostic::new(
                "argument lookup expects one i64 index",
                name_span,
            ));
        }
        if model.type_of_expr_expected(
            &arguments[0],
            bindings,
            Some(Type::Integer(IntegerType::I64)),
        )? != Type::Integer(IntegerType::I64)
        {
            return Err(Diagnostic::new(
                "argument index must be i64",
                arguments[0].span,
            ));
        }
        return Ok(ReturnType::Value(Type::String));
    }
    if let Some(op) = crate::runtime::ffi::Operation::intrinsic(name) {
        let suffix = format!("_{}", op.name());
        let wrapper = model
            .function_definitions
            .iter()
            .find(|d| d.span.source_id() == name_span.source_id() && d.name.ends_with(&suffix))
            .ok_or_else(|| Diagnostic::new("missing std:ffi call declaration", name_span))?;
        if arguments.len() != wrapper.parameters.len() {
            return Err(Diagnostic::new("invalid std:ffi call signature", name_span));
        }
        let mut active = LocalBindings::new(bindings);
        for (arg, p) in arguments.iter().zip(&wrapper.parameters) {
            if p.borrow.is_some() {
                check_borrow_argument(model, &mut active, arg, p)?;
            } else if model.type_of_expr_expected(arg, &active, Some(p.ty.clone()))? != p.ty {
                return Err(Diagnostic::new("incorrect std:ffi argument type", arg.span));
            }
        }
        return Ok(wrapper.return_type.clone());
    }
    if let Some(op) = crate::runtime::task::Operation::from_intrinsic(name) {
        let suffix = format!("_{}", op.name().split_once('.').unwrap().1);
        let wrapper = model
            .function_definitions
            .iter()
            .find(|d| d.span.source_id() == name_span.source_id() && d.name.ends_with(&suffix))
            .ok_or_else(|| Diagnostic::new("missing task declaration", name_span))?;
        if arguments.len() != op.arity() || arguments.len() != wrapper.parameters.len() {
            return Err(Diagnostic::new("incorrect task argument count", name_span));
        }
        for (arg, p) in arguments.iter().zip(&wrapper.parameters) {
            if model.type_of_expr_expected(arg, bindings, Some(p.ty.clone()))? != p.ty {
                return Err(Diagnostic::new("incorrect task argument type", arg.span));
            }
        }
        return Ok(wrapper.return_type.clone());
    }
    if let Some(op) = crate::runtime::net::Operation::from_intrinsic(name) {
        let suffix = match op {
            crate::runtime::net::Operation::HttpsGet => "_get".to_owned(),
            _ => format!("_{}", op.name()),
        };
        let wrapper = model
            .function_definitions
            .iter()
            .find(|d| d.span.source_id() == name_span.source_id() && d.name.ends_with(&suffix))
            .ok_or_else(|| Diagnostic::new("missing standard TCP declaration", name_span))?;
        if arguments.len() != wrapper.parameters.len() {
            return Err(Diagnostic::new("incorrect TCP argument count", name_span));
        }
        use crate::runtime::net::Operation as Tcp;
        for (index, (arg, p)) in arguments.iter().zip(&wrapper.parameters).enumerate() {
            // The public wrapper accepts a Ticket. Only its numeric id crosses the host ABI.
            let expected = match (op, index) {
                (Tcp::Transfer | Tcp::Close, 1) => Type::Integer(IntegerType::U64),
                _ => p.ty.clone(),
            };
            if model.type_of_expr_expected(arg, bindings, Some(expected.clone()))? != expected {
                return Err(Diagnostic::new("incorrect TCP argument type", arg.span));
            }
        }
        return Ok(wrapper.return_type.clone());
    }
    if matches!(name, "$process_run" | "$db_run") {
        // The private intrinsic occurs only inside the compiler-supplied wrapper.
        // Use its resolved signature, including the original module's nominal types.
        let wrapper = model
            .function_definitions
            .iter()
            .find(|d| d.span.source_id() == name_span.source_id() && d.name.ends_with("_run"))
            .ok_or_else(|| Diagnostic::new("missing standard run wrapper", name_span))?;
        let [parameter] = wrapper.parameters.as_slice() else {
            return Err(Diagnostic::new("invalid standard run signature", name_span));
        };
        let request = parameter.ty.clone();
        let ReturnType::Value(outcome) = &wrapper.return_type else {
            return Err(Diagnostic::new("invalid standard run result", name_span));
        };
        if arguments.len() != 1
            || model.type_of_expr_expected(&arguments[0], bindings, Some(request.clone()))?
                != request
        {
            return Err(Diagnostic::new(
                if name == "$db_run" {
                    "database run expects one std:db Request"
                } else {
                    "process run expects one std:process Request"
                },
                name_span,
            ));
        }
        return Ok(ReturnType::Value(outcome.clone()));
    }
    if matches!(
        name,
        "$file_read_text" | "$file_read_bytes" | "$file_write_new" | "$file_write_bytes_new"
    ) {
        let write = matches!(name, "$file_write_new" | "$file_write_bytes_new");
        let payload = if matches!(name, "$file_read_bytes" | "$file_write_bytes_new") {
            Type::DynamicArray {
                element: Box::new(Type::Integer(IntegerType::U8)),
            }
        } else {
            Type::String
        };
        let types = if write {
            vec![
                Type::String,
                payload.clone(),
                Type::Integer(IntegerType::I64),
            ]
        } else {
            vec![Type::String, Type::Integer(IntegerType::I64)]
        };
        if arguments.len() != types.len() {
            return Err(Diagnostic::new(
                "incorrect file operation argument count",
                name_span,
            ));
        }
        for (argument, expected) in arguments.iter().zip(types) {
            let actual = model.type_of_expr_expected(argument, bindings, Some(expected.clone()))?;
            if actual != expected {
                return Err(Diagnostic::new(
                    "incorrect file operation argument type",
                    argument.span,
                ));
            }
        }
        return Ok(if write {
            ReturnType::Void
        } else {
            ReturnType::Value(payload)
        });
    }
    if name == "$read_line" {
        if arguments.len() != 1 {
            return Err(Diagnostic::new(
                "input operation expects one i64 limit",
                name_span,
            ));
        }
        let ty = model.type_of_expr_expected(
            &arguments[0],
            bindings,
            Some(Type::Integer(IntegerType::I64)),
        )?;
        if ty != Type::Integer(IntegerType::I64) {
            return Err(Diagnostic::new(
                "input limit must be i64",
                arguments[0].span,
            ));
        }
        return Ok(ReturnType::Value(Type::String));
    }
    if name == "concat" {
        if arguments.len() != 2 {
            return Err(Diagnostic::new(
                format!("concat expects 2 arguments, found {}", arguments.len()),
                name_span,
            ));
        }
        for argument in arguments {
            let actual = model.expr_type(argument, bindings)?;
            if actual != Type::String {
                return Err(Diagnostic::new(
                    format!("concat expects string, found {}", model.type_name(actual)),
                    argument.span,
                ));
            }
        }
        return Ok(ReturnType::Value(Type::String));
    }
    if name == "array_capacity" {
        let [value] = arguments else {
            return Err(Diagnostic::new(
                "array_capacity expects one dynamic array",
                name_span,
            ));
        };
        let ty = model.expr_type(value, bindings)?;
        if !matches!(ty, Type::DynamicArray { .. }) {
            return Err(Diagnostic::new(
                format!(
                    "array_capacity expects a dynamic array, found {}",
                    model.type_name(ty)
                ),
                value.span,
            ));
        }
        return Ok(ReturnType::Value(Type::Integer(IntegerType::I64)));
    }
    if name == "array_len" {
        if arguments.len() != 1 {
            return Err(Diagnostic::new(
                format!("array_len expects 1 argument, found {}", arguments.len()),
                name_span,
            ));
        }
        let actual = model.read_array_type(&arguments[0], bindings)?;
        if !matches!(actual, Type::Array { .. } | Type::DynamicArray { .. }) {
            return Err(Diagnostic::new(
                format!(
                    "array_len expects a fixed or dynamic array, found {}",
                    model.type_name(actual)
                ),
                arguments[0].span,
            ));
        }
        return Ok(ReturnType::Value(Type::Integer(IntegerType::I64)));
    }
    if name == "byte_len" {
        if arguments.len() != 1 {
            return Err(Diagnostic::new(
                format!("byte_len expects 1 argument, found {}", arguments.len()),
                name_span,
            ));
        }
        let actual = model.expr_type(&arguments[0], bindings)?;
        if actual != Type::String {
            return Err(Diagnostic::new(
                format!("byte_len expects string, found {}", model.type_name(actual)),
                arguments[0].span,
            ));
        }
        return Ok(ReturnType::Value(Type::Integer(IntegerType::I64)));
    }
    let id = model.resolve_function_name(name, name_span)?;
    let function = model.function_definition(id);
    if arguments.len() != function.parameters.len() {
        return Err(Diagnostic::new(
            format!(
                "function `{name}` expects {} arguments, found {}",
                function.parameters.len(),
                arguments.len()
            ),
            name_span,
        ));
    }
    let mut active = LocalBindings::new(bindings);
    for (argument, parameter) in arguments.iter().zip(&function.parameters) {
        if parameter.borrow.is_some() {
            check_borrow_argument(model, &mut active, argument, parameter)?;
            continue;
        }
        let actual = model.type_of_expr_expected(argument, &active, Some(parameter.ty.clone()))?;
        if actual != parameter.ty {
            return Err(Diagnostic::new(
                format!(
                    "{} expects {}, found {}",
                    argument_label(parameter, "argument"),
                    model.type_name(parameter.ty.clone()),
                    model.type_name(actual)
                ),
                argument.span,
            ));
        }
    }
    Ok(function.return_type.clone())
}

// The owner must stay live from the first subscript through the remaining
// arguments. In particular, computing rows[i] may itself try to grow rows.
fn protect_borrow_owner(
    bindings: &mut LocalBindings<'_>,
    source: &Expr,
    span: Span,
) -> SemanticResult<BindingInfo> {
    let root = source.borrow_root();
    let missing = || Diagnostic::new("borrow requires a local binding or parameter", root.span);
    let ExprKind::Variable(name) = &root.kind else {
        return Err(missing());
    };
    let mut owner = bindings.lookup(name).cloned().ok_or_else(missing)?;
    owner.borrowed_at = Some(span);
    bindings.insert(name.clone(), owner.clone());
    Ok(owner)
}

fn borrow_array(
    model: &SemanticModel,
    bindings: &mut LocalBindings<'_>,
    source: &Expr,
    span: Span,
) -> SemanticResult<(Type, BindingInfo)> {
    let owner = protect_borrow_owner(bindings, source, span)?;
    let ty = model.read_array_type(source, bindings)?;
    if !matches!(ty, Type::DynamicArray { .. } | Type::Array { .. })
        && let ExprKind::Index { base, .. } = &source.kind
    {
        return Err(Diagnostic::new(
            "this element is not an array. A slice borrow expects a range `[start .. end]`",
            Span::in_source(source.span.source_id(), base.span.end(), source.span.end()),
        ));
    }
    Ok((ty, owner))
}

fn argument_label(parameter: &ParameterDefinition, description: &str) -> String {
    parameter.name.strip_prefix("$arg_").map_or_else(
        || format!("{description} `{}`", parameter.name),
        |i| format!("invoke argument {i}"),
    )
}

fn check_borrow_argument(
    model: &SemanticModel,
    bindings: &mut LocalBindings<'_>,
    argument: &Expr,
    parameter: &ParameterDefinition,
) -> SemanticResult<()> {
    let ExprKind::BorrowSlice(slice) = &argument.kind else {
        return Err(Diagnostic::new(
            format!(
                "{} requires an explicit borrow",
                argument_label(parameter, "parameter")
            ),
            argument.span,
        ));
    };
    let ast::BorrowedSlice { source, bounds } = slice.as_ref();
    if matches!(parameter.ty, Type::Named(_)) {
        if bounds.is_some() {
            return Err(Diagnostic::new(
                "a record borrow takes the whole record",
                argument.span,
            ));
        }
        protect_borrow_owner(bindings, source, argument.span)?;
        let actual = model.expr_type(source, bindings)?;
        if actual != parameter.ty {
            return Err(Diagnostic::new(
                format!(
                    "{} expects {}, found {}",
                    argument_label(parameter, "borrowed record"),
                    model.type_name(parameter.ty.clone()),
                    model.type_name(actual)
                ),
                source.span,
            ));
        }
        return Ok(());
    }
    let (array_type, _) = borrow_array(model, bindings, source, argument.span)?;
    let mut root = source;
    while let ExprKind::FieldAccess { base, .. } = &root.kind {
        root = base;
    }
    if !matches!(root.kind, ExprKind::Variable(_)) && matches!(array_type, Type::Array { .. }) {
        return Err(Diagnostic::new(
            "bind the fixed array field or element to a local before borrowing it as a slice",
            source.span,
        ));
    }
    let Type::DynamicArray { element: expected } = &parameter.ty else {
        return Err(Diagnostic::new(
            "borrowed slice parameters use [T]",
            parameter.span,
        ));
    };
    let (Type::Array { element, .. } | Type::DynamicArray { element }) = &array_type else {
        return Err(Diagnostic::new("borrow requires an array", source.span));
    };
    if element != expected {
        return Err(Diagnostic::new(
            format!(
                "borrowed slice expects elements of type {}",
                model.type_name(*expected.clone())
            ),
            source.span,
        ));
    }
    if let Some(bounds) = bounds {
        let i64_type = Type::Integer(IntegerType::I64);
        for bound in bounds.iter() {
            if model.type_of_expr_expected(bound, bindings, Some(i64_type.clone()))? != i64_type {
                return Err(Diagnostic::new("slice bounds must be i64", bound.span));
            }
        }
    }
    Ok(())
}

const fn scalar_type(ty: ast::Type) -> Type {
    match ty {
        ast::Type::Bool => Type::Bool,
        ast::Type::String => Type::String,
        ast::Type::Integer(integer) => Type::Integer(integer),
        ast::Type::F32 => Type::F32,
        ast::Type::F64 => Type::F64,
    }
}

pub(crate) fn comparison_operand_types(
    left: &Expr,
    right: &Expr,
    bindings: &dyn BindingLookup,
    model: &SemanticModel,
) -> SemanticResult<(Type, Type)> {
    let left_type = type_of_expr_expected(left, bindings, None, model)?;
    let right_type = type_of_expr_expected(right, bindings, None, model)?;

    if left_type == right_type {
        return Ok((left_type, right_type));
    }

    // 片方の期待型で失敗しても、反対側の未指定リテラルを合わせられる場合があります。
    if let Ok(contextual_left) =
        type_of_expr_expected(left, bindings, Some(right_type.clone()), model)
        && contextual_left == right_type
    {
        return Ok((contextual_left, right_type));
    }

    let contextual_right = type_of_expr_expected(right, bindings, Some(left_type.clone()), model)?;

    Ok((left_type, contextual_right))
}

fn operator_name(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::Remainder => "%",
        BinaryOp::BitAnd => "&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        BinaryOp::Wrapping(op) => op.name(),
        BinaryOp::ShiftLeft => "<<",
        BinaryOp::ShiftRight => ">>",
        BinaryOp::Equal => "==",
        BinaryOp::NotEqual => "!=",
        BinaryOp::Less => "<",
        BinaryOp::LessEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterEqual => ">=",
    }
}

const fn is_numeric(ty: &Type) -> bool {
    matches!(ty, Type::Integer(_) | Type::F32 | Type::F64)
}

const fn is_arithmetic(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide
    )
}

const fn is_ordering(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
    )
}

const fn is_integer_operation(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Remainder
            | BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor
            | BinaryOp::Wrapping(_)
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
    )
}

const fn is_comparison(op: BinaryOp) -> bool {
    matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) || is_ordering(op)
}

#[cfg(test)]
mod tests {
    use crate::{lexer::lex, parser::parse, source::Span, types::IntegerType};

    use super::{Type, analyze, check};

    #[test]
    fn explicit_f32_guides_float_literals() {
        let program = parse(lex("x: f32 = 0.1 + 0.2;").unwrap()).unwrap();

        let bindings = check(&program).unwrap();

        assert_eq!(
            bindings.get("x").map(|binding| binding.ty.clone()),
            Some(Type::F32)
        );
    }

    #[test]
    fn explicit_f64_guides_float_literals() {
        let program = parse(lex("x: f64 = 0.1 + 0.2;").unwrap()).unwrap();

        let bindings = check(&program).unwrap();

        assert_eq!(
            bindings.get("x").map(|binding| binding.ty.clone()),
            Some(Type::F64)
        );
    }

    #[test]
    fn infer_defaults_float_to_f64() {
        let program = parse(lex("x: infer = 0.1 + 0.2;").unwrap()).unwrap();

        let bindings = check(&program).unwrap();

        assert_eq!(
            bindings.get("x").map(|binding| binding.ty.clone()),
            Some(Type::F64)
        );
    }

    #[test]
    fn suffix_can_force_f32() {
        let program = parse(lex("x: infer = 0.1f32 + 0.2f32;").unwrap()).unwrap();

        let bindings = check(&program).unwrap();

        assert_eq!(
            bindings.get("x").map(|binding| binding.ty.clone()),
            Some(Type::F32)
        );
    }

    #[test]
    fn rejects_integer_float_mix() {
        let program = parse(lex("x: infer = 1 + 0.1;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "cannot apply `+` to i64 and f64");
        assert_eq!(error.primary_span(), Some(Span::new(11, 18)));
    }

    #[test]
    fn rejects_positive_integer_literal_outside_i64() {
        let program = parse(lex("x: i64 = 9223372036854775808;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "integer literal does not fit in i64");
        assert_eq!(error.primary_span(), Some(Span::new(9, 28)));
    }

    #[test]
    fn accepts_the_minimum_i64_literal() {
        let program = parse(lex("x: i64 = -9223372036854775808;").unwrap()).unwrap();

        let bindings = check(&program).unwrap();

        assert_eq!(
            bindings.get("x").map(|binding| binding.ty.clone()),
            Some(Type::Integer(IntegerType::I64))
        );
    }

    #[test]
    fn rejects_integer_literal_below_i64() {
        let program = parse(lex("x: i64 = -9223372036854775809;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "integer literal does not fit in i64");
        assert_eq!(error.primary_span(), Some(Span::new(9, 29)));
    }

    #[test]
    fn reports_unknown_binding_at_variable() {
        let program = parse(lex("print(missing);").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "unknown binding `missing`");
        assert_eq!(error.primary_span(), Some(Span::new(6, 13)));
    }

    #[test]
    fn reports_duplicate_binding_at_statement() {
        let program = parse(lex("x: i64 = 1; x: i64 = 2;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "duplicate binding `x`");
        assert_eq!(error.primary_span(), Some(Span::new(12, 23)));
    }

    #[test]
    fn reports_binding_type_mismatch_at_value() {
        let program = parse(lex("x: f32 = 1;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "type mismatch for `x`: expected f32, found i64"
        );
        assert_eq!(error.primary_span(), Some(Span::new(9, 10)));
    }

    #[test]
    fn accepts_assignment_to_mutable_binding() {
        let program = parse(lex("mut x: i64 = 1; x = x + 1;").unwrap()).unwrap();

        let bindings = check(&program).unwrap();

        assert_eq!(
            bindings.get("x").map(|binding| binding.ty.clone()),
            Some(Type::Integer(IntegerType::I64))
        );
        assert_eq!(bindings.get("x").map(|binding| binding.mutable), Some(true));
    }

    #[test]
    fn accepts_assignment_to_nested_array_element() {
        let program =
            parse(lex("mut matrix: [[i64; 2]; 2] = [[1, 2], [3, 4]]; matrix[1][0] = 9;").unwrap())
                .unwrap();

        assert!(check(&program).is_ok());
    }

    #[test]
    fn rejects_array_element_assignment_through_immutable_binding() {
        let program = parse(lex("values: [i64; 2] = [1, 2]; values[0] = 3;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "cannot assign to immutable binding `values`"
        );
    }

    #[test]
    fn rejects_indexing_non_array_assignment_target() {
        let program = parse(lex("mut value: i64 = 1; value[0] = 2;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "cannot index assignment target of type i64"
        );
    }

    #[test]
    fn rejects_array_assignment_index_with_non_integer_type() {
        let program =
            parse(lex("mut values: [i64; 2] = [1, 2]; values[true] = 3;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "array index must be i64, found bool");
    }

    #[test]
    fn rejects_array_element_assignment_with_different_type() {
        let program =
            parse(lex("mut values: [i64; 2] = [1, 2]; values[0] = 0.5;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "type mismatch for assignment to `values`: expected i64, found f64"
        );
    }

    #[test]
    fn rejects_assignment_to_immutable_binding() {
        let program = parse(lex("x: i64 = 1; x = 2;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "cannot assign to immutable binding `x`");
        assert_eq!(error.primary_span(), Some(Span::new(12, 13)));
    }

    #[test]
    fn rejects_assignment_to_unknown_binding() {
        let program = parse(lex("missing = 1;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "unknown binding `missing`");
        assert_eq!(error.primary_span(), Some(Span::new(0, 7)));
    }

    #[test]
    fn rejects_assignment_with_different_type() {
        let program = parse(lex("mut x: i64 = 1; x = 0.5;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "type mismatch for assignment to `x`: expected i64, found f64"
        );
        assert_eq!(error.primary_span(), Some(Span::new(20, 23)));
    }

    #[test]
    fn checks_boolean_and_numeric_comparisons() {
        let program =
            parse(lex("a: bool = true == !false; b: bool = 1 < 2; c: bool = 0.1 < 0.2;").unwrap())
                .unwrap();

        let bindings = check(&program).unwrap();

        assert_eq!(
            bindings.get("a").map(|binding| binding.ty.clone()),
            Some(Type::Bool)
        );
        assert_eq!(
            bindings.get("b").map(|binding| binding.ty.clone()),
            Some(Type::Bool)
        );
        assert_eq!(
            bindings.get("c").map(|binding| binding.ty.clone()),
            Some(Type::Bool)
        );
    }

    #[test]
    fn comparison_uses_float_context_from_either_operand() {
        let program =
            parse(lex("value: f32 = 0.5; a: bool = value < 1.0; b: bool = 0.1 < value;").unwrap())
                .unwrap();

        check(&program).unwrap();
    }

    #[test]
    fn rejects_arithmetic_on_booleans() {
        let program = parse(lex("value: bool = true + false;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "cannot apply `+` to bool");
    }

    #[test]
    fn accepts_shadowing_in_nested_blocks() {
        let program =
            parse(lex("x: i64 = 1; if true { x: bool = false; print(x); } print(x);").unwrap())
                .unwrap();

        check(&program).unwrap();
    }

    #[test]
    fn rejects_block_binding_outside_its_scope() {
        let program = parse(lex("if true { local: i64 = 1; } print(local);").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "unknown binding `local`");
    }

    #[test]
    fn requires_boolean_if_condition() {
        let program = parse(lex("if 1 { print(1); }").unwrap()).unwrap();

        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "if condition must be bool, found i64");
    }

    #[test]
    fn requires_boolean_while_condition() {
        let program =
            crate::parser::parse(crate::lexer::lex("while 1 { print(1); }").unwrap()).unwrap();

        let error = check(&program).unwrap_err();
        assert_eq!(error.message(), "while condition must be bool, found i64");
    }

    #[test]
    fn rejects_break_outside_loop() {
        let program = crate::parser::parse(crate::lexer::lex("break;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();
        assert_eq!(error.message(), "break can only be used inside a loop");
    }

    #[test]
    fn rejects_continue_outside_loop() {
        let program = crate::parser::parse(crate::lexer::lex("continue;").unwrap()).unwrap();

        let error = check(&program).unwrap_err();
        assert_eq!(error.message(), "continue can only be used inside a loop");
    }

    #[test]
    fn accepts_loop_control_inside_nested_if() {
        let program = crate::parser::parse(
            crate::lexer::lex(
                "while true {
                    if true { continue; }
                    if false { break; }
                }",
            )
            .unwrap(),
        )
        .unwrap();

        check(&program).unwrap();
    }

    #[test]
    fn resolves_forward_product_type_references_and_fields() {
        let source = "
            type Line { start: Point, end: Point, }
            type Point { x: f64, y: f64 = 0.0, }
            line: Line = Line {
                end: Point { x: 2.0, },
                start: Point { y: 1.0, x: 0.0, },
            };
            print(line.end.x);
        ";
        let program = parse(lex(source).unwrap()).unwrap();
        let model = analyze(&program).unwrap();

        assert_eq!(model.type_definitions[0].id.0, 0);
        assert_eq!(model.type_definitions[0].name, "Line");
        assert_eq!(model.type_definitions[1].id.0, 1);
        assert_eq!(model.type_definitions[1].fields[1].id.0, 1);
        assert_eq!(
            model.bindings.get("line").map(|binding| binding.ty.clone()),
            Some(Type::Named(super::TypeId(0)))
        );
    }

    #[test]
    fn rejects_missing_product_field_without_default() {
        let source = "type Point { x: f64, y: f64, } p: Point = Point { x: 1.0, };";
        let program = parse(lex(source).unwrap()).unwrap();
        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "missing field `y` for type `Point`");
    }

    #[test]
    fn rejects_duplicate_product_fields() {
        let source = "type Point { x: f64, } p: Point = Point { x: 1.0, x: 2.0, };";
        let program = parse(lex(source).unwrap()).unwrap();
        let error = check(&program).unwrap_err();

        assert_eq!(error.message(), "field `x` is specified more than once");
    }

    #[test]
    fn rejects_recursive_product_type_with_infinite_size() {
        let source = "type A { b: B, } type B { a: A, }";
        let program = parse(lex(source).unwrap()).unwrap();
        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "type `B` has infinite size through field `a`"
        );
    }

    #[test]
    fn accepts_nested_arrays_after_preserving_their_type_structure() {
        let source = "values: [[i64; 2]; 2] = [[1, 2], [3, 4]];";
        let program = parse(lex(source).unwrap()).unwrap();

        check(&program).unwrap();
    }

    #[test]
    fn accepts_fixed_array_fields() {
        let source = "type Row { values: [i64; 2], } row: Row = Row { values: [1, 2], };";
        let program = parse(lex(source).unwrap()).unwrap();

        check(&program).unwrap();
    }

    #[test]
    fn accepts_product_type_array_elements() {
        let source = "
            type Point { x: i64, }
            points: [Point; 2] = [Point { x: 1, }, Point { x: 2, }];
        ";
        let program = parse(lex(source).unwrap()).unwrap();

        check(&program).unwrap();
    }

    #[test]
    fn rejects_infinite_size_through_an_array_field() {
        let source = "type Node { children: [Node; 1], }";
        let program = parse(lex(source).unwrap()).unwrap();
        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "type `Node` has infinite size through field `children`"
        );
    }

    #[test]
    fn keeps_named_product_types_distinct() {
        let source = "
            type Point { x: f64, }
            type Velocity { x: f64, }
            point: Point = Velocity { x: 1.0, };
        ";
        let program = parse(lex(source).unwrap()).unwrap();
        let error = check(&program).unwrap_err();

        assert_eq!(
            error.message(),
            "type mismatch for `point`: expected Point, found Velocity"
        );
    }

    #[test]
    fn checks_function_calls_and_returns() {
        check(
            &parse(
                lex(
                    "fn add(left: i64, right: i64) -> i64 { return left + right; }
             answer: i64 = add(20, 22);",
                )
                .unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn deferred_calls_require_void_results_and_owned_arguments() {
        for (source, message) in [
            (
                "fn result()->i64{return 1;} defer result();",
                "result of function `result` must be used",
            ),
            (
                "fn show(borrow a:[i64])->void{} a: = [1]; defer show(borrow a);",
                "borrowed slice",
            ),
            (
                "mut a:[i64]=array_copy([1]); defer array_reserve(a,2);",
                "mutable array binding",
            ),
            (
                "mut a:[i64]=array_copy([1]); defer array_try_push(a,2);",
                "mutable array binding",
            ),
        ] {
            let error = check(&parse(lex(source).unwrap()).unwrap()).unwrap_err();
            assert!(error.message().contains(message), "{source}: {error:?}");
        }
    }

    #[test]
    fn rejects_missing_function_return() {
        let error = check(&parse(lex("fn answer() -> i64 { value: i64 = 42; }").unwrap()).unwrap())
            .expect_err("a value function must return");

        assert_eq!(
            error.message(),
            "function `answer` may finish without returning a value"
        );
    }

    #[test]
    fn accepts_typed_direct_and_indirect_recursion() {
        for source in [
            "fn repeat(value: i64) -> i64 { return repeat(value); }",
            "fn first(value: i64) -> i64 { return second(value); }
             fn second(value: i64) -> i64 { return first(value); }",
        ] {
            check(&parse(lex(source).unwrap()).unwrap()).unwrap();
        }
    }

    #[test]
    fn rejects_explicit_main_with_top_level_statements() {
        let error = check(
            &parse(
                lex("fn main() -> void { print(1); }
             print(2);")
                .unwrap(),
            )
            .unwrap(),
        )
        .expect_err("main and top-level statements must not be mixed");

        assert_eq!(
            error.message(),
            "an explicit `main` function cannot be combined with top-level statements"
        );
    }
}
