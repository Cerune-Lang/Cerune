//! 配列型の定数長を、既存の定数評価器で確定してから通常の型検査へ渡します。
use crate::{
    ast::*,
    diagnostic::Diagnostic,
    ir::builder::is_constant_builtin,
    source::{SourceMap, Span},
};
use std::collections::{HashMap, HashSet};

// Resolving a constant can invoke the IR builder again. Keep the declaring
// modules available for type names in diagnostics from that smaller program.
#[derive(Clone, Copy)]
pub(crate) struct Input<'a> {
    pub program: &'a Program,
    pub sources: &'a SourceMap,
}

pub(crate) struct LengthUse {
    pub length: usize,
    pub name: String,
    pub span: Span,
}

/// 元のASTは保持し、生成経路へ渡すコピーだけを数値の長さへ解決します。
pub(crate) fn resolve(
    program: &Program,
    sources: &SourceMap,
) -> Result<(Program, Vec<LengthUse>), Diagnostic> {
    let mut resolver = resolver(Input { program, sources });
    let mut output = program.clone();
    for item in &mut output.items {
        resolver.item(item)?;
    }
    Ok((output, resolver.uses))
}

pub(crate) fn validate_alias_lengths(
    program: &Program,
    sources: &SourceMap,
    lengths: &[&ArrayLengthRef],
) -> Result<(), Diagnostic> {
    if !lengths.is_empty() {
        let mut resolver = resolver(Input { program, sources });
        for length in lengths {
            resolver.length(&length.name, length.span)?;
        }
    }
    Ok(())
}

pub(crate) fn resolve_length(
    input: Input<'_>,
    name: &str,
    span: Span,
) -> Result<usize, Diagnostic> {
    resolver(input).length(name, span)
}
pub(crate) fn resolve_type(
    input: Input<'_>,
    ty: &mut TypeRef,
) -> Result<Vec<LengthUse>, Diagnostic> {
    let mut resolver = resolver(input);
    resolver.ty(ty, false)?;
    Ok(resolver.uses)
}
fn resolver(input: Input<'_>) -> Resolver<'_> {
    let Input { program, sources } = input;
    let mut constant_names = HashSet::new();
    let mut declarations = HashMap::new();
    for item in &program.items {
        match item {
            Item::ConstantDefinition(d) => {
                constant_names.insert(d.name.as_str());
            }
            Item::FunctionDefinition(f) => {
                declarations.insert(f.name.as_str(), f);
            }
            _ => {}
        }
    }
    Resolver {
        source: program,
        sources,
        constant_names,
        declarations,
        functions: HashMap::new(),
        local_names: Vec::new(),
        constants: HashMap::new(),
        types: HashMap::new(),
        lengths: HashMap::new(),
        stack: Vec::new(),
        uses: Vec::new(),
    }
}

struct Resolver<'a> {
    source: &'a Program,
    sources: &'a SourceMap,
    constant_names: HashSet<&'a str>,
    declarations: HashMap<&'a str, &'a FunctionDefinition>,
    functions: HashMap<&'a str, FunctionDefinition>,
    local_names: Vec<String>,
    constants: HashMap<String, ConstantDefinition>,
    types: HashMap<String, TypeDefinition>,
    lengths: HashMap<String, usize>,
    stack: Vec<String>,
    uses: Vec<LengthUse>,
}

impl<'a> Resolver<'a> {
    fn enter(&mut self, key: String, span: Span) -> Result<(), Diagnostic> {
        if self.stack.contains(&key) {
            return Err(Diagnostic::new(
                format!("cyclic array length dependency through {key}"),
                span,
            ));
        }
        if self.stack.len() >= 128 {
            return Err(Diagnostic::new(
                "array length dependency depth exceeds 128",
                span,
            ));
        }
        self.stack.push(key);
        Ok(())
    }

    fn length(&mut self, name: &str, span: Span) -> Result<usize, Diagnostic> {
        if let Some(value) = self.lengths.get(name) {
            return Ok(*value);
        }
        self.constant(name, span)?;
        // 長さの計算に使う定数、型、定数関数をソースの宣言順に並べます。
        let mut items = Vec::new();
        for item in &self.source.items {
            match item {
                Item::ConstantDefinition(d) => {
                    if let Some(d) = self.constants.get(&d.name) {
                        items.push(Item::ConstantDefinition(d.clone()));
                    }
                }
                Item::FunctionDefinition(f) => {
                    if let Some(function) = self.functions.get(f.name.as_str()) {
                        items.push(Item::FunctionDefinition(function.clone()));
                    }
                }
                Item::TypeDefinition(d) => {
                    if let Some(d) = self.types.get(&d.name) {
                        items.push(Item::TypeDefinition(d.clone()));
                    }
                }
                _ => {}
            }
        }
        let ir = crate::ir::builder::build_with_sources(&Program { items }, self.sources)?;
        let definition = ir
            .constant_definitions
            .iter()
            .find(|d| d.name == name)
            .unwrap();
        let crate::ir::ExprKind::Integer(value) = definition.value.kind else {
            return Err(Diagnostic::new(
                "array length constant must have an integer type",
                span,
            ));
        };
        if value <= 0 {
            return Err(Diagnostic::new(
                "array length must be greater than zero",
                span,
            ));
        }
        if value > i64::MAX as i128 {
            return Err(Diagnostic::new("array length is too large", span));
        }
        let length = usize::try_from(value)
            .map_err(|_| Diagnostic::new("array length is too large", span))?;
        self.lengths.insert(name.to_owned(), length);
        Ok(length)
    }

    fn constant(&mut self, name: &str, span: Span) -> Result<(), Diagnostic> {
        if self.constants.contains_key(name) {
            return Ok(());
        }
        let mut matches = self.source.items.iter().filter_map(|item| match item {
            Item::ConstantDefinition(d) if d.name == name => Some(d.clone()),
            _ => None,
        });
        let mut definition = matches.next().ok_or_else(|| {
            Diagnostic::new(
                format!("array length requires a constant: unknown constant {name}"),
                span,
            )
        })?;
        if matches.next().is_some() {
            return Err(Diagnostic::new(
                format!("duplicate constant {name}"),
                definition.name_span,
            ));
        }
        self.enter(format!("constant {name}"), span)?;
        self.ty(&mut definition.type_ref, true)?;
        let mut budget = 100_000;
        let local_names = std::mem::take(&mut self.local_names);
        let result = self.constant_expr(&mut definition.value, &mut budget, 0);
        self.local_names = local_names;
        result?;
        self.stack.pop();
        self.constants.insert(name.to_owned(), definition);
        Ok(())
    }

    // 定数関数の引数とローカル変数は定数名と重複できないため、宣言された定数だけをたどります。
    fn include_const_fn(&mut self, name: &str, span: Span) -> Result<bool, Diagnostic> {
        if self.functions.contains_key(name) {
            return Ok(true);
        }
        let Some(&function) = self.declarations.get(name) else {
            // 総称関数の長さ引数は wrapping_add などを演算子に変換する前に調べることがあります。
            return Ok(crate::types::WrappingOp::from_name(name).is_some());
        };
        if !function.is_const {
            return Ok(false);
        }
        self.enter(format!("const fn {name}"), span)?;
        enum Input<'b> {
            Value(&'b Expr),
            Arm(&'b MatchArm),
            LeaveArm(usize),
        }
        let mut pending: Vec<_> = crate::ir::builder::const_function_inputs(function)?
            .into_iter()
            .rev()
            .map(Input::Value)
            .collect();
        let mut bindings = Vec::new();
        let mut defaults = HashMap::new();
        let mut budget = 100_000;
        while let Some(input) = pending.pop() {
            let expr = match input {
                Input::Value(expr) => expr,
                Input::Arm(arm) => {
                    self.match_type(arm)?;
                    // この枝のガードと結果式だけで、パターンから取り出した名前が使えます。
                    pending.push(Input::LeaveArm(bindings.len()));
                    bindings.extend(arm.bindings().into_iter().map(|(name, _)| name));
                    if let Some(result) = &arm.result {
                        pending.push(Input::Value(result));
                    }
                    if let Some(guard) = &arm.guard {
                        pending.push(Input::Value(guard));
                    }
                    continue;
                }
                Input::LeaveArm(previous) => {
                    bindings.truncate(previous);
                    continue;
                }
            };
            if budget == 0 {
                return Err(Diagnostic::new(
                    "constant expression expansion exceeds 100000 nodes",
                    expr.span,
                ));
            }
            budget -= 1;
            match &expr.kind {
                ExprKind::Variable(name) => {
                    if self.constant_names.contains(name.as_str())
                        && !bindings.contains(&name.as_str())
                    {
                        self.constant(name, expr.span)?;
                    }
                }
                ExprKind::Call {
                    name, arguments, ..
                } => {
                    if !is_constant_builtin(name) && !self.include_const_fn(name, expr.span)? {
                        return Err(Diagnostic::new(
                            "const fn can only call another const fn, array_len, byte_len or concat",
                            expr.span,
                        ));
                    }
                    pending.extend(arguments.iter().rev().map(Input::Value));
                }
                ExprKind::Match { value, arms } => {
                    pending.extend(arms.iter().rev().map(Input::Arm));
                    pending.push(Input::Value(value));
                }
                ExprKind::Conditional {
                    condition,
                    then_value,
                    else_value,
                    ..
                } => {
                    pending.push(Input::Value(else_value));
                    pending.push(Input::Value(then_value));
                    pending.push(Input::Value(condition));
                }
                ExprKind::Convert { target, value, .. } => {
                    crate::ir::builder::check_const_scalar(target)?;
                    pending.push(Input::Value(value));
                }
                ExprKind::Construct {
                    type_name,
                    type_name_span,
                    base,
                    fields,
                    ..
                } => {
                    let record = self.constructor_type(type_name, *type_name_span)?;
                    self.named_type(&record.name, *type_name_span)?;
                    if record.variants.is_none() && base.is_none() {
                        for (index, field) in record.fields.iter().enumerate().rev() {
                            if !fields.iter().any(|f| f.name == field.name)
                                && let Some(default) = &field.default
                            {
                                pending.push(Input::Value(default));
                                defaults.insert((record.name.as_str(), index), default);
                            }
                        }
                    }
                    pending.extend(fields.iter().rev().map(|f| Input::Value(&f.value)));
                    if let Some(base) = base {
                        pending.push(Input::Value(base));
                    }
                }
                ExprKind::Array(values) => pending.extend(values.iter().rev().map(Input::Value)),
                ExprKind::Unary { value, .. } | ExprKind::FieldAccess { base: value, .. } => {
                    pending.push(Input::Value(value))
                }
                ExprKind::Binary { left, right, .. }
                | ExprKind::Logical { left, right, .. }
                | ExprKind::Index {
                    base: left,
                    index: right,
                } => {
                    pending.push(Input::Value(right));
                    pending.push(Input::Value(left));
                }
                ExprKind::Boolean(_)
                | ExprKind::String(_)
                | ExprKind::Integer(_)
                | ExprKind::Float { .. } => {}
                _ => {
                    return Err(Diagnostic::new(
                        "const fn expressions require numbers, bool, string, records, enums or fixed arrays",
                        expr.span,
                    ));
                }
            }
        }
        // 引数、戻り値、ローカル変数の型も長さの計算に必要です。
        // 関数名をスタックに残したまま解決し、型を経由する循環も検出します。
        let mut resolved = function.clone();
        self.function(&mut resolved)?;
        // 引数の配列長を決める途中で別の定数を評価することがあります。
        // 既定値に必要な定数と関数がそろった時点で、使う既定値だけを型に戻します。
        for ((record, index), default) in defaults {
            self.types.get_mut(record).unwrap().fields[index].default = Some(default.clone());
        }
        self.stack.pop();
        self.functions.insert(&function.name, resolved);
        Ok(true)
    }

    fn match_type(&mut self, arm: &MatchArm) -> Result<(), Diagnostic> {
        if let Some((name, _)) = arm.variant.rsplit_once("::") {
            self.named_type(name, arm.variant_span)?;
        }
        Ok(())
    }

    fn constructor_type(&self, name: &str, span: Span) -> Result<&'a TypeDefinition, Diagnostic> {
        let variant = name.rsplit_once("::");
        let root = self
            .source
            .items
            .iter()
            .find_map(|item| {
                let Item::TypeDefinition(d) = item else {
                    return None;
                };
                (d.name == name
                    || variant.is_some_and(|(root, case)| {
                        d.name == root
                            && d.variants
                                .as_ref()
                                .is_some_and(|v| v.iter().any(|v| v.name == case))
                    }))
                .then_some(d)
            })
            .ok_or_else(|| Diagnostic::new(format!("unknown type or variant {name}"), span))?;
        // 配列長の計算は通常の型名検査より先に行うため、型名の重複をここで報告します。
        if Type::from_name(&root.name).is_some() {
            return Err(Diagnostic::new(
                format!("type name `{}` is reserved for a built-in type", root.name),
                root.name_span,
            ));
        }
        Ok(root)
    }

    fn named_type(&mut self, name: &str, span: Span) -> Result<(), Diagnostic> {
        if Type::from_name(name).is_some() || self.types.contains_key(name) {
            return Ok(());
        }
        let mut matches = self.source.items.iter().filter_map(|item| match item {
            Item::TypeDefinition(d) if d.name == name => Some(d.clone()),
            _ => None,
        });
        let mut definition = matches
            .next()
            .ok_or_else(|| Diagnostic::new(format!("unknown type {name}"), span))?;
        if matches.next().is_some() {
            return Err(Diagnostic::new(
                format!("duplicate type {name}"),
                definition.name_span,
            ));
        }
        self.enter(format!("type {name}"), span)?;
        for field in definition.fields.iter_mut().chain(
            definition
                .variants
                .iter_mut()
                .flatten()
                .flat_map(|v| &mut v.fields),
        ) {
            self.ty(&mut field.type_ref, true)?;
            // 定数式と定数関数では、各レコードを作るときに使う既定値だけをたどります。
            field.default = None;
        }
        self.stack.pop();
        self.types.insert(name.to_owned(), definition);
        Ok(())
    }

    fn ty(&mut self, ty: &mut TypeRef, dependencies: bool) -> Result<(), Diagnostic> {
        match &mut ty.kind {
            TypeRefKind::Named(name) if dependencies || !self.stack.is_empty() => {
                self.named_type(name, ty.span)?
            }
            TypeRefKind::Array { element, .. } | TypeRefKind::DynamicArray { element } => {
                self.ty(element, dependencies)?
            }
            TypeRefKind::ArrayConstant { element, constant } => {
                self.ty(element, dependencies)?;
                let length = self.length(&constant.name, constant.span)?;
                // ソースの型を処理したときにだけ、長さの使用位置を記録します。
                if !dependencies && self.stack.is_empty() {
                    self.uses.push(LengthUse {
                        length,
                        name: constant.name.clone(),
                        span: constant.span,
                    });
                }
                ty.kind = TypeRefKind::Array {
                    element: element.clone(),
                    length,
                };
            }
            _ => {}
        }
        Ok(())
    }

    /// 定数に実際に使う既定値を明示した評価専用AST。元の式とそのSpanは変えません。
    fn constant_expr(
        &mut self,
        expr: &mut Expr,
        budget: &mut usize,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        if *budget == 0 || depth >= 128 {
            return Err(Diagnostic::new(
                "array length constant expansion exceeds 100000 nodes or depth 128",
                expr.span,
            ));
        }
        *budget -= 1;
        match &mut expr.kind {
            ExprKind::FunctionRef { .. } | ExprKind::GenericCall(_) => {
                return Err(Diagnostic::new(
                    "function calls are not allowed in constant expressions",
                    expr.span,
                ));
            }
            ExprKind::Variable(name) => {
                if !self.local_names.contains(name) {
                    self.constant(name, expr.span)?;
                }
            }
            ExprKind::Match { value, arms } => {
                self.constant_expr(value, budget, depth + 1)?;
                for arm in arms {
                    self.match_type(arm)?;
                    let previous = self.local_names.len();
                    self.local_names
                        .extend(arm.bindings().into_iter().map(|(name, _)| name.to_owned()));
                    if let Some(guard) = &mut arm.guard {
                        self.constant_expr(guard, budget, depth + 1)?;
                    }
                    if let Some(result) = &mut arm.result {
                        self.constant_expr(result, budget, depth + 1)?;
                    }
                    self.local_names.truncate(previous);
                }
            }
            ExprKind::Let {
                name, value, body, ..
            } => {
                self.constant_expr(value, budget, depth + 1)?;
                self.local_names.push(name.clone());
                self.constant_expr(body, budget, depth + 1)?;
                self.local_names.pop();
            }
            ExprKind::Conditional {
                condition,
                then_value,
                else_value,
                ..
            } => {
                self.constant_expr(condition, budget, depth + 1)?;
                self.constant_expr(then_value, budget, depth + 1)?;
                self.constant_expr(else_value, budget, depth + 1)?;
            }
            ExprKind::Call {
                name, arguments, ..
            } => {
                if !is_constant_builtin(name) && !self.include_const_fn(name, expr.span)? {
                    return Err(Diagnostic::new(
                        "function calls are not allowed in constant expressions",
                        expr.span,
                    ));
                }
                for arg in arguments {
                    self.constant_expr(arg, budget, depth + 1)?;
                }
            }
            ExprKind::Construct {
                type_name,
                type_name_span,
                base,
                fields,
                ..
            } => {
                let root = self.constructor_type(type_name, *type_name_span)?;
                self.named_type(&root.name, *type_name_span)?;
                if let Some(base) = base {
                    self.constant_expr(base, budget, depth + 1)?;
                } else if root.name == *type_name {
                    for field in &root.fields {
                        if !fields.iter().any(|f| f.name == field.name)
                            && let Some(default) = &field.default
                        {
                            fields.push(FieldValue {
                                generated: false,
                                name: field.name.clone(),
                                name_span: field.name_span,
                                value: default.clone(),
                                span: field.span,
                            });
                        }
                    }
                }
                for field in fields {
                    self.constant_expr(&mut field.value, budget, depth + 1)?;
                }
            }
            ExprKind::Convert { target, value, .. } => {
                self.ty(target, true)?;
                self.constant_expr(value, budget, depth + 1)?;
            }
            ExprKind::Array(values) => {
                for value in values {
                    self.constant_expr(value, budget, depth + 1)?;
                }
            }
            ExprKind::Unary { value, .. } | ExprKind::FieldAccess { base: value, .. } => {
                self.constant_expr(value, budget, depth + 1)?
            }
            ExprKind::Binary { left, right, .. }
            | ExprKind::Logical { left, right, .. }
            | ExprKind::Index {
                base: left,
                index: right,
            } => {
                self.constant_expr(left, budget, depth + 1)?;
                self.constant_expr(right, budget, depth + 1)?;
            }
            ExprKind::BorrowSlice(_) => {
                return Err(Diagnostic::new(
                    "a borrow argument requires a function call",
                    expr.span,
                ));
            }
            ExprKind::Boolean(_)
            | ExprKind::String(_)
            | ExprKind::Integer(_)
            | ExprKind::Float { .. } => {}
        }
        Ok(())
    }

    fn item(&mut self, item: &mut Item) -> Result<(), Diagnostic> {
        match item {
            Item::ConstantDefinition(d) => {
                self.ty(&mut d.type_ref, false)?;
                self.expr(&mut d.value)?;
            }
            Item::TypeDefinition(d) => {
                for field in d
                    .fields
                    .iter_mut()
                    .chain(d.variants.iter_mut().flatten().flat_map(|v| &mut v.fields))
                {
                    self.ty(&mut field.type_ref, false)?;
                    if let Some(value) = &mut field.default {
                        self.expr(value)?;
                    }
                }
            }
            Item::FunctionDefinition(d) => self.function(d)?,
            Item::TypeAlias(_) => {}
            Item::Statement(s) => self.statement(s)?,
        }
        Ok(())
    }
    fn function(&mut self, function: &mut FunctionDefinition) -> Result<(), Diagnostic> {
        for parameter in &mut function.parameters {
            self.ty(&mut parameter.type_ref, false)?;
        }
        if let ReturnTypeRef::Value(ty) = &mut function.return_type {
            self.ty(ty, false)?;
        }
        self.statements(&mut function.body)
    }
    fn spec(&mut self, spec: &mut TypeSpec) -> Result<(), Diagnostic> {
        if let TypeSpec::Explicit(ty) = spec {
            self.ty(ty, false)?;
        }
        Ok(())
    }
    fn statements(&mut self, statements: &mut [Stmt]) -> Result<(), Diagnostic> {
        for s in statements {
            self.statement(s)?;
        }
        Ok(())
    }
    fn match_arm(&mut self, arm: &mut MatchArm) -> Result<(), Diagnostic> {
        if let Some(guard) = &mut arm.guard {
            self.expr(guard)?;
        }
        if let Some(result) = &mut arm.result {
            self.expr(result)?;
        }
        self.statements(&mut arm.body)?;
        Ok(())
    }

    fn statement(&mut self, statement: &mut Stmt) -> Result<(), Diagnostic> {
        match &mut statement.kind {
            StmtKind::Propagate { operator, .. } => {
                return Err(crate::modules::invalid_propagation(*operator));
            }
            StmtKind::TupleBinding { .. } => {
                unreachable!("tuple bindings expand before type checking")
            }
            StmtKind::Block(body) => self.statements(body)?,
            StmtKind::Binding {
                type_spec, value, ..
            } => {
                self.spec(type_spec)?;
                self.expr(value)?;
            }
            StmtKind::Assignment { target, value } => {
                for AssignmentProjection::Index { index, .. } in &mut target.projections {
                    self.expr(index)?;
                }
                self.expr(value)?;
            }
            StmtKind::Print { value } | StmtKind::Call { value } | StmtKind::Defer { value } => {
                self.expr(value)?
            }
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
                self.statement(initializer)?;
                self.expr(condition)?;
                self.statement(update)?;
                self.statements(body)?;
            }
            StmtKind::ForEach {
                index,
                element,
                mode,
                value,
                body,
                ..
            } => {
                for binding in index.iter_mut().chain(std::iter::once(element)) {
                    self.spec(&mut binding.type_spec)?;
                }
                self.expr(value)?;
                if let crate::ast::IterationMode::BorrowRange(bounds) = mode {
                    for bound in bounds.iter_mut() {
                        self.expr(bound)?;
                    }
                }
                self.statements(body)?;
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
        match &mut expr.kind {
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

            ExprKind::Convert { target, value, .. } => {
                self.ty(target, false)?;
                self.expr(value)?;
            }
            ExprKind::Construct { base, fields, .. } => {
                if let Some(base) = base {
                    self.expr(base)?;
                }
                for f in fields {
                    self.expr(&mut f.value)?;
                }
            }
            ExprKind::GenericCall(call) if call.is_array_constructor() => {
                for argument in &mut call.arguments {
                    self.expr(argument)?;
                }
            }
            ExprKind::Call { arguments, .. } | ExprKind::Array(arguments) => {
                for arg in arguments {
                    self.expr(arg)?;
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
