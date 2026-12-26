//! Preserve the expression and its frozen integer. Checking a declaration can
//! use integer primitives, never a function, an instruction stream or source text.
use super::{functions::SourceRange, *};
use crate::ir::{ConstantDefinition, builder::constant_order};
use crate::runtime::{numeric::Number, value as runtime};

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
    value: Node<Integer>,
    array_length_uses: Vec<SourceRange>,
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
        declarations.push(Declaration {
            name: c.name.clone(),
            span: SourceRange::encode(c.span)?,
            initializer,
            expression,
            value: literal(layout, &c.value)?,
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

fn decode_literal(
    node: Node<Integer>,
    source: &SourceFile,
    ids: &mut HashSet<NodeId>,
    version: u16,
) -> Result<Expr, &'static str> {
    node.layout.check(version)?;
    let id = NodeId(node.id as usize);
    let span = checked_span(source, node.file, node.start, node.end)?;
    if id.0 >= ir_node_limit(version) || !ids.insert(id) || node.start >= node.end {
        return Err("invalid constant node");
    }
    Ok(Expr {
        id,
        span,
        ty: Type::Integer(node.op.checked_type()?),
        kind: ExprKind::Integer(node.op.value),
    })
}

pub(super) fn restore(
    declarations: Vec<Declaration>,
    sources: &SourceMap,
    ids: &mut HashSet<NodeId>,
    version: u16,
) -> Result<Vec<ConstantDefinition>, &'static str> {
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
        let value = decode_literal(c.value, source, ids, version)?;
        if !c.span.contains(&SourceRange::encode(value.span)?) {
            return Err("constant value outside declaration");
        }
        // A use can precede its declaration. First register all frozen
        // integers, then resolve the expressions against that complete table.
        let initializer = match (c.initializer, c.expression) {
            (Some(n), None) => decode_literal(n, source, ids, version)?,
            (None, Some(n)) => {
                expressions.push((constants.len(), source, *n));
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
            id: constants.len(),
            name: c.name,
            span,
            ty: value.ty.clone(),
            initializer,
            value,
            array_length_uses,
        });
    }
    if let Some(&(_, first, _)) = expressions.first() {
        let mut decoder = Decoder::new(version, sources, first, &constants, std::mem::take(ids));
        let mut decoded = Vec::new();
        for (index, source, node) in expressions {
            decoder.source = source;
            let expr = decoder.value(node)?;
            if matches!(expr.kind, ExprKind::Integer(_)) {
                return Err("expected a computed constant initializer");
            }
            decoded.push((index, expr));
        }
        *ids = decoder.ids;
        for (index, expr) in decoded {
            constants[index].initializer = expr;
        }
    }
    check_initializers(&constants)?;
    Ok(constants)
}

fn check_initializers(constants: &[ConstantDefinition]) -> Result<(), &'static str> {
    let mut dependencies = Vec::with_capacity(constants.len());
    for c in constants {
        let mut references = Vec::new();
        let computed = evaluate(&c.initializer, &mut references)?;
        if c.initializer.span != c.value.span
            || c.initializer.ty != c.value.ty
            || c.value.kind != ExprKind::Integer(computed)
        {
            return Err("constant value differs from its initializer");
        }
        dependencies.push(references);
    }
    // Equal frozen integers alone cannot rule out a cycle such as A = B, B = A.
    constant_order(&dependencies, |i| &constants[i].name)
        .map_err(|_| "cyclic or too deep constant dependency")?;
    Ok(())
}

fn evaluate(expr: &Expr, references: &mut Vec<(usize, Span)>) -> Result<i128, &'static str> {
    let Type::Integer(ty) = expr.ty else {
        return Err("expected an integer constant");
    };
    let span = expr.span;
    if span.start() >= span.end() {
        return Err("empty constant expression");
    }
    let operand = |child: &Expr, expected: IntegerType, refs: &mut Vec<_>| {
        if child.ty != Type::Integer(expected)
            || child.span.source_id() != span.source_id()
            || child.span.start() < span.start()
            || child.span.end() > span.end()
        {
            return Err("invalid constant operand");
        }
        let n = evaluate(child, refs)?;
        Ok(runtime::Value::Number(Number::Integer(n, expected)))
    };
    let result = match &expr.kind {
        ExprKind::Integer(n) if ty.contains(*n) => return Ok(*n),
        ExprKind::Constant { id, value } => {
            // Decoder::constant has already looked up the declaration
            // and copied its frozen integer to this use.
            references.push((*id, span));
            let ExprKind::Integer(n) = value.kind else {
                return Err("expected frozen integer");
            };
            return Ok(n);
        }
        ExprKind::ConvertInteger {
            syntax: ConversionSyntax::Compact | ConversionSyntax::Explicit,
            from,
            to,
            value,
        } if *to == ty => {
            let n = operand(value, *from, references)?
                .integer(*from)
                .map_err(|_| "invalid constant conversion")?;
            return ty
                .contains(n)
                .then_some(n)
                .ok_or("constant conversion out of range");
        }
        ExprKind::Unary { op, value } => runtime::unary(*op, operand(value, ty, references)?),
        ExprKind::Binary { op, left, right } => {
            if left.span.end() > right.span.start() {
                return Err("misordered constant operands");
            }
            runtime::binary(
                *op,
                operand(left, ty, references)?,
                operand(right, ty, references)?,
            )
        }
        _ => return Err("unsupported integer constant expression"),
    };
    result
        .and_then(|v| v.integer(ty))
        .map_err(|_| "invalid constant arithmetic")
}

// A use has its own node and a second node for the copied literal. Reuse
// the checked value from the declaration, keeping the position of this use.
impl Decoder<'_> {
    pub(super) fn constant(
        &mut self,
        constant: usize,
        value_id: u32,
        span: Span,
    ) -> Result<(Type, ExprKind), &'static str> {
        let c = self.constants.get(constant).ok_or("unknown constant")?;
        let id = NodeId(value_id as usize);
        if id.0 >= ir_node_limit(self.format_version) || !self.ids.insert(id) {
            return Err("invalid constant use node");
        }
        let value = Expr {
            id,
            span,
            ty: c.ty.clone(),
            kind: c.value.kind.clone(),
        };
        Ok((
            c.ty.clone(),
            ExprKind::Constant {
                id: constant,
                value: Box::new(value),
            },
        ))
    }
}
