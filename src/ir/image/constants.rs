//! Integer constants in images are data. The loader can check a literal and
//! its frozen value without running any of the stored program.
use super::{functions::SourceRange, *};
use crate::ir::ConstantDefinition;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Declaration {
    name: String,
    span: SourceRange,
    initializer: Node<Integer>,
    value: Node<Integer>,
    array_length_uses: Vec<SourceRange>,
}

fn literal(expr: &Expr) -> Result<Node<Integer>, &'static str> {
    let ExprKind::Integer(value) = expr.kind else {
        return Err("expected an integer literal in a constant declaration");
    };
    node(
        expr.id,
        expr.span,
        Integer {
            ty: Scalar::from_ir(&expr.ty)?,
            value,
        },
    )
}

pub(super) fn encode(program: &Program) -> Result<Vec<Declaration>, &'static str> {
    let mut declarations = Vec::new();
    for c in &program.constant_definitions {
        if c.id != declarations.len() || c.ty != c.value.ty {
            return Err("invalid constant id or type");
        }
        declarations.push(Declaration {
            name: c.name.clone(),
            span: SourceRange::encode(c.span)?,
            initializer: literal(&c.initializer)?,
            value: literal(&c.value)?,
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
) -> Result<Expr, &'static str> {
    let id = NodeId(node.id as usize);
    let span = checked_span(source, node.file, node.start, node.end)?;
    if id.0 >= NESTED_NODES || !ids.insert(id) || node.start >= node.end {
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
) -> Result<Vec<ConstantDefinition>, &'static str> {
    let mut constants = Vec::new();
    let mut names = HashSet::new();
    for c in declarations {
        validate_name(&c.name)?;
        if !names.insert(c.name.clone()) {
            return Err("duplicate constant name");
        }
        let source = c.span.source(sources)?;
        let span = c.span.decode(source)?;
        let initializer = decode_literal(c.initializer, source, ids)?;
        let value = decode_literal(c.value, source, ids)?;
        if !c.span.contains(&SourceRange::encode(initializer.span)?)
            || initializer.span != value.span
            || initializer.ty != value.ty
            || initializer.kind != value.kind
        {
            return Err("constant value differs from its initializer");
        }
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
    Ok(constants)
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
