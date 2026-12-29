//! Preserve each initializer and its computed value. Both readers check the
//! declarations before executing a program. A match helper is read as data.
pub(super) mod calls;
mod evaluate;
mod frozen;
pub(super) use frozen::typed;
pub(super) mod matches;
use super::{functions::SourceRange, *};
use crate::ir::{ConstantDefinition, builder::constant_order};

pub(super) fn data_version(declarations: &[Declaration]) -> records::Data {
    // The VM executes the frozen value, so the conversion can occur only
    // in the shared declaration table and never in the instruction stream.
    fn needs_conversion(node: &Node<Value>) -> bool {
        match &node.op {
            Value::ConvertInteger { .. } => true,
            Value::Negate { value, .. } | Value::BitNot { value, .. } => needs_conversion(value),
            Value::AddI64(pair)
            | Value::Add { operands: pair, .. }
            | Value::Binary { operands: pair, .. } => pair.iter().any(needs_conversion),
            _ => false,
        }
    }

    let mut data = records::Data::Basic;
    for c in declarations {
        data = data.max(records::Data::Static);
        if let Some(expr) = &c.expression {
            if needs_conversion(expr) {
                return records::Data::Extended;
            }
            data = records::Data::Expressions;
        }
    }
    data
}

// Only an absent field can select the other encoding. An explicit null
// is not a valid expression or a valid IR 26 / VM 21 integer.
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Declaration {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(super) evaluation_steps: Option<usize>,
    name: String,
    span: SourceRange,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    initializer: Option<Node<Integer>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    expression: Option<Box<Node<Value>>>,
    // The field identifies the minimum reader before decoding nested operands.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(super) checked_expression: Option<Box<Node<Value>>>,
    // A bounded initializer that also calls a generated match helper.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(super) match_expression: Option<Box<Node<Value>>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(super) value: Option<Node<Integer>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(super) array_value: Option<Node<Vec<Node<Integer>>>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(super) frozen: Option<Box<Node<Value>>>,
    array_length_uses: Vec<SourceRange>,
}

impl Declaration {
    pub(super) fn needs_data(&self) -> bool {
        // An expression can introduce a new operation even when it produces
        // an integer, e.g. byte_len("abc"). Keep previous encodings readable.
        fn extended(node: &Node<Value>) -> bool {
            match &node.op {
                Value::Integer(_)
                | Value::I64(_)
                | Value::Constant { .. }
                | Value::ArrayConstant { .. }
                | Value::Call(_) => false,
                Value::ConvertInteger { value, .. }
                | Value::Negate { value, .. }
                | Value::BitNot { value, .. } => extended(value),
                Value::Length(value) => !matches!(value.op, Value::ArrayConstant { .. }),
                Value::Array { values, .. } => values.iter().any(extended),
                Value::AddI64(pair)
                | Value::Add { operands: pair, .. }
                | Value::Binary { operands: pair, .. } => pair.iter().any(extended),
                _ => true,
            }
        }
        self.frozen.is_some()
            || self.expression.as_deref().is_some_and(|node| {
                (self.is_array() && !matches!(node.op, Value::Array { .. })) || extended(node)
            })
    }

    pub(super) fn is_match(&self) -> bool {
        self.expression
            .as_ref()
            .is_some_and(|e| matches!(e.op, Value::Call(_)))
    }

    pub(super) fn is_array(&self) -> bool {
        self.array_value.is_some()
    }
}

pub(super) fn encode_use(constant: usize, value: &Expr) -> Result<Value, &'static str> {
    let id = |e: &Expr| u32::try_from(e.id.0).map_err(|_| "constant node exceeds u32");
    if frozen::typed(&value.ty) {
        return frozen::encode_use(constant, value);
    }
    let value_id = id(value)?;
    Ok(match &value.kind {
        ExprKind::Array(items) => Value::ArrayConstant {
            constant,
            value_id,
            element_ids: items.iter().map(id).collect::<Result<_, _>>()?,
        },
        _ => Value::Constant { constant, value_id },
    })
}

fn literal(layout: NodeLayout, expr: &Expr) -> Result<Node<Integer>, &'static str> {
    let ExprKind::Integer(value) = expr.kind else {
        return Err("expected an integer literal in a constant declaration");
    };
    node(
        layout,
        expr.id,
        expr.span,
        Integer {
            ty: Scalar::from_ir(&expr.ty)?,
            value,
        },
    )
}

fn requires_checked_expression(initializer: &Expr) -> bool {
    let mut found = false;
    crate::ir::input::visit_expr(initializer, &mut |e| {
        found |= match &e.kind {
            ExprKind::Conditional { .. } => true,
            ExprKind::Binary {
                op: BinaryOp::Equal | BinaryOp::NotEqual,
                left,
                ..
            } => matches!(left.ty, Type::Array { .. } | Type::Named(_)),
            _ => false,
        };
    });
    found
}

fn match_call(e: &Expr) -> Option<usize> {
    if let ExprKind::Call {
        function_id,
        function_name,
        ..
    } = &e.kind
        && function_name.starts_with("$match_bind")
    {
        return Some(function_id.0);
    }
    None
}

fn has_match_call(expr: &Expr) -> bool {
    let mut found = false;
    crate::ir::input::visit_expr(expr, &mut |e| found |= match_call(e).is_some());
    found
}

pub(super) fn encode(
    layout: NodeLayout,
    program: &Program,
) -> Result<Vec<Declaration>, &'static str> {
    let mut declarations = Vec::new();
    for c in &program.constant_definitions {
        if c.id != declarations.len() || c.ty != c.value.ty {
            return Err("invalid constant id or type");
        }
        let (initializer, expression) = if matches!(c.initializer.kind, ExprKind::Integer(_)) {
            (Some(literal(layout, &c.initializer)?), None)
        } else {
            (None, Some(Box::new(encode_expr(layout, &c.initializer)?)))
        };
        let (expression, checked_expression, match_expression) =
            if c.evaluation_steps.is_some() && has_match_call(&c.initializer) {
                (None, None, expression)
            } else if requires_checked_expression(&c.initializer) {
                (None, expression, None)
            } else {
                (expression, None, None)
            };
        let (value, array_value, frozen) = match &c.value.kind {
            _ if frozen::typed(&c.ty) => {
                (None, None, Some(Box::new(encode_expr(layout, &c.value)?)))
            }
            ExprKind::Array(items) => {
                let frozen = items
                    .iter()
                    .map(|e| literal(layout, e))
                    .collect::<Result<Vec<_>, _>>()?;
                (
                    None,
                    Some(node(layout, c.value.id, c.value.span, frozen)?),
                    None,
                )
            }
            _ => (Some(literal(layout, &c.value)?), None, None),
        };
        declarations.push(Declaration {
            evaluation_steps: c.evaluation_steps,
            name: c.name.clone(),
            span: SourceRange::encode(c.span)?,
            initializer,
            expression,
            checked_expression,
            match_expression,
            value,
            array_value,
            frozen,
            array_length_uses: c
                .array_length_uses
                .iter()
                .copied()
                .map(SourceRange::encode)
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(declarations)
}

fn check_node<T>(
    node: &Node<T>,
    source: &SourceFile,
    ids: &mut HashSet<NodeId>,
    version: u16,
) -> Result<(NodeId, Span), &'static str> {
    node.layout.check(version)?;
    let id = NodeId(node.id as usize);
    let span = checked_span(source, node.file, node.start, node.end)?;
    if id.0 >= ir_node_limit(version) || !ids.insert(id) || node.start >= node.end {
        return Err("invalid constant node");
    }
    Ok((id, span))
}

fn decode_literal(
    node: Node<Integer>,
    source: &SourceFile,
    ids: &mut HashSet<NodeId>,
    version: u16,
) -> Result<Expr, &'static str> {
    let (id, span) = check_node(&node, source, ids, version)?;
    Ok(Expr {
        id,
        span,
        ty: Type::Integer(node.op.checked_type()?),
        kind: ExprKind::Integer(node.op.value),
    })
}

fn decode_row(
    row: Node<Vec<Node<Integer>>>,
    source: &SourceFile,
    ids: &mut HashSet<NodeId>,
    version: u16,
) -> Result<Expr, &'static str> {
    let (id, span) = check_node(&row, source, ids, version)?;
    let first = row.op.first().ok_or("empty constant array")?;
    let ty = Fixed::new(
        Element::from_ir(&Type::Integer(first.op.checked_type()?))?,
        row.op.len(),
    )?;
    let mut items = Vec::with_capacity(row.op.len());
    for n in row.op {
        let item = decode_literal(n, source, ids, version)?;
        if item.span != span || item.ty != ty.element.ir() {
            return Err("invalid frozen array element");
        }
        items.push(item);
    }
    Ok(Expr {
        id,
        span,
        ty: ValueType::Array(ty).ir(),
        kind: ExprKind::Array(items),
    })
}

pub(super) fn restore(
    declarations: Vec<Declaration>,
    sources: &SourceMap,
    ids: &mut HashSet<NodeId>,
    version: u16,
    records: &[records::Record],
    layouts: &[records::Layout],
) -> Result<(Vec<ConstantDefinition>, usize), &'static str> {
    let mut remaining_bytes = MAX_BYTES;
    let version = if version >= IR_LARGE {
        version
    } else {
        IR_CONSTANT_EXPRESSIONS
    };
    let mut constants = Vec::new();
    let mut expressions = Vec::new();
    let mut names = HashSet::new();
    for c in declarations {
        validate_name(&c.name)?;
        if !names.insert(c.name.clone()) {
            return Err("duplicate constant name");
        }
        let source = c.span.source(sources)?;
        let span = c.span.decode(source)?;
        let value = match (c.value, c.array_value, c.frozen) {
            (Some(n), None, None) => decode_literal(n, source, ids, version)?,
            (None, Some(row), None) => decode_row(row, source, ids, version)?,
            (None, None, Some(n)) if version >= IR_DATA_CONSTANTS => {
                let mut decoder = Decoder::new(version, sources, source, &[], std::mem::take(ids));
                decoder.records = records;
                decoder.layouts = layouts;
                decoder.remaining_constant_bytes = remaining_bytes;
                let expr = decoder.frozen(*n)?;
                if !frozen::typed(&expr.ty) {
                    return Err("expected an integer encoding for this constant");
                }
                remaining_bytes = decoder.remaining_constant_bytes;
                *ids = decoder.ids;
                expr
            }
            _ => return Err("expected exactly one frozen value"),
        };
        if !c.span.contains(&SourceRange::encode(value.span)?) {
            return Err("constant value outside declaration");
        }
        // A use can precede its declaration. First register all frozen
        // values, then resolve the expressions against that complete table.
        let checked = c.checked_expression.is_some();
        let mixed = c.match_expression.is_some();
        let initializer = match (
            c.initializer,
            c.expression,
            c.checked_expression,
            c.match_expression,
        ) {
            (Some(n), None, None, None) => decode_literal(n, source, ids, version)?,
            (None, Some(n), None, None)
            | (None, None, Some(n), None)
            | (None, None, None, Some(n)) => {
                if mixed && (version < IR_MATCH_ARGUMENTS || c.evaluation_steps.is_none()) {
                    return Err("invalid match argument encoding");
                }
                expressions.push((constants.len(), source, *n, checked, mixed));
                value.clone()
            }
            _ => return Err("expected exactly one constant initializer"),
        };
        let mut array_length_uses = Vec::new();
        for site in c.array_length_uses {
            if site.is_empty()
                || !matches!(value.kind, ExprKind::Integer(n) if n>0 && n <= i64::MAX as i128)
            {
                return Err("invalid constant array length");
            }
            array_length_uses.push(site.decode(site.source(sources)?)?);
        }
        constants.push(ConstantDefinition {
            evaluation_steps: c.evaluation_steps,
            id: constants.len(),
            name: c.name,
            span,
            ty: value.ty.clone(),
            initializer,
            value,
            array_length_uses,
        });
    }
    if let Some(&(_, first, ..)) = expressions.first() {
        let mut decoder = Decoder::new(version, sources, first, &constants, std::mem::take(ids));
        decoder.records = records;
        decoder.layouts = layouts;
        decoder.remaining_constant_bytes = remaining_bytes;
        let mut decoded = Vec::new();
        for (index, source, node, checked, mixed) in expressions {
            decoder.source = source;
            decoder.constant_operations = (checked || mixed) && version >= IR_CONSTANT_OPERATIONS;
            decoder.constant_calls =
                constants[index].evaluation_steps.is_some() && version >= IR_CONSTANT_FUNCTIONS;
            // Match initializers point to generated helpers. Both loaders
            // check those references once their function tables are available.
            let expr = if let Value::Call(call) = &node.op
                && version >= IR_CONSTANT_MATCHES
                && !decoder.constant_calls
            {
                let (id, span) = check_node(&node, source, &mut decoder.ids, version)?;
                if !call.arguments.is_empty()
                    || call.result != Some(Scalar::I64.into())
                    || call.name != format!("$match_bind{}", call.id)
                {
                    return Err("invalid constant match call");
                }
                Expr {
                    id,
                    span,
                    ty: Scalar::I64.ir(),
                    kind: ExprKind::Call {
                        function_id: crate::ir::FunctionId(call.id as usize),
                        function_name: call.name.clone(),
                        arguments: Vec::new(),
                    },
                }
            } else {
                decoder.value(node)?
            };
            if matches!(expr.kind, ExprKind::Integer(_)) {
                return Err("expected a computed constant initializer");
            }
            if (decoder.constant_calls && has_match_call(&expr)) != mixed
                || (!mixed && requires_checked_expression(&expr) != checked)
            {
                return Err("incorrect constant expression encoding");
            }
            decoded.push((index, expr));
        }
        remaining_bytes = decoder.remaining_constant_bytes;
        *ids = decoder.ids;
        for (index, expr) in decoded {
            constants[index].initializer = expr;
        }
    }
    Ok((constants, remaining_bytes))
}

pub(super) fn check_initializers(
    constants: &[ConstantDefinition],
    records: &[records::Record],
    read: impl Fn(usize, &SourceRange, &SourceRange) -> Option<matches::Part>,
) -> Result<HashSet<usize>, &'static str> {
    let mut seen = HashSet::new();
    let mut match_helpers = HashSet::new();
    let mut dependencies = Vec::with_capacity(constants.len());
    for c in constants {
        let mut references = Vec::new();
        if c.initializer.span != c.value.span || c.initializer.ty != c.value.ty {
            return Err("constant value differs from its initializer");
        }
        match (&c.initializer.kind, &c.value.kind) {
            _ if c.evaluation_steps.is_some() => {
                evaluate::inspect(&c.initializer, &mut references, false, true)?;
                // Check every arm before executing the initializer, even if
                // short circuiting skips the entire match. Keep the original
                // helpers so replay counts the same instructions as the source.
                let mut valid = Ok(());
                crate::ir::input::visit_expr(&c.initializer, &mut |e| {
                    if valid.is_ok()
                        && let Some(id) = match_call(e)
                    {
                        valid =
                            matches::selected(id, e.span, records, &mut seen, |id, site, root| {
                                let part = read(id, site, root)?;
                                match_helpers.insert(id);
                                Some(part)
                            })
                            .map(|_| ());
                    }
                });
                valid?;
            }
            (ExprKind::Call { function_id, .. }, ExprKind::Integer(n)) => {
                let result = matches::selected(
                    function_id.0,
                    c.initializer.span,
                    records,
                    &mut seen,
                    &read,
                )?;
                if i128::from(result) != *n {
                    return Err("constant value differs from its match");
                }
            }
            _ => evaluate::check(&c.initializer, &c.value, &mut references, records)?,
        }
        dependencies.push(references);
    }
    // Equal frozen values alone cannot rule out a cycle such as A = B, B = A.
    constant_order(&dependencies, |i| Some(&constants[i].name))
        .map_err(|_| "cyclic or too deep constant dependency")?;
    Ok(match_helpers)
}

// Reuse the checked literals. Each use has its own span and node IDs,
// including an ID for each copied array element.
impl Decoder<'_> {
    pub(super) fn constant(
        &mut self,
        constant: usize,
        value_id: u32,
        element_ids: Option<Vec<u32>>,
        span: Span,
    ) -> Result<(Type, ExprKind), &'static str> {
        if element_ids.is_some() && span.start() >= span.end() {
            return Err("empty array constant use");
        }
        let c = self.constants.get(constant).ok_or("unknown constant")?;
        if frozen::typed(&c.ty) {
            return Err("invalid constant use encoding");
        }
        let mut checked = |n: u32| {
            let id = NodeId(n as usize);
            if id.0 >= ir_node_limit(self.format_version) || !self.ids.insert(id) {
                return Err("invalid constant use node");
            }
            Ok(id)
        };
        let id = checked(value_id)?;
        let mut value = c.value.clone();
        value.id = id;
        value.span = span;
        match (&mut value.kind, element_ids) {
            (ExprKind::Integer(_), None) => {}
            (ExprKind::Array(items), Some(ids)) if items.len() == ids.len() => {
                for (item, n) in items.iter_mut().zip(ids) {
                    item.id = checked(n)?;
                    item.span = span;
                }
            }
            _ => return Err("constant use does not match its declaration"),
        }
        Ok((
            c.ty.clone(),
            ExprKind::Constant {
                id: constant,
                value: Box::new(value),
            },
        ))
    }
}
