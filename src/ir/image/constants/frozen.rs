//! A computed value contains only literals, array elements and generated fields.
//! Uses store IDs in the IR visitors' child-first order. The declaration
//! supplies the values and the use site supplies every source span.
use super::*;
use crate::ir::{FieldValueOrigin, aggregates, input};

pub(in crate::ir::image) fn typed(ty: &Type) -> bool {
    !matches!(ty, Type::Integer(_))
        && !matches!(ty, Type::Array {element,..} if matches!(**element,Type::Integer(_)))
}

pub(super) fn encode_use(constant: usize, value: &Expr) -> Result<Value, &'static str> {
    let mut node_ids = Vec::new();
    input::visit_expr(value, &mut |expr| node_ids.push(u32::try_from(expr.id.0)));
    Ok(Value::DataConstant {
        constant,
        node_ids: node_ids
            .into_iter()
            .collect::<Result<_, _>>()
            .map_err(|_| "constant node exceeds u32")?,
    })
}

impl Decoder<'_> {
    pub(in crate::ir::image) fn frozen(&mut self, node: Node<Value>) -> Result<Expr, &'static str> {
        let (id, span) = self.check(&node)?;
        if span.start() >= span.end() {
            return Err("empty constant value");
        }
        let (ty, kind) = match node.op {
            Value::Bool(b) => (Type::Bool, ExprKind::Boolean(b)),
            Value::String(s) => (Type::String, ExprKind::String(s)),
            Value::I64(n) => (I64, ExprKind::Integer(n.into())),
            Value::Integer(n) => (Type::Integer(n.checked_type()?), ExprKind::Integer(n.value)),
            // A computed value may be negative or non-finite. The initializer
            // check compares its value, including the sign bit of zero.
            Value::F32(text) if text.parse::<f32>().is_ok() => {
                (Type::F32, ExprKind::Float { text })
            }
            Value::F64(text) if text.parse::<f64>().is_ok() => {
                (Type::F64, ExprKind::Float { text })
            }
            Value::Array { element, values } => {
                let ty = Fixed::new(element, values.len())?;
                let mut items = Vec::with_capacity(values.len());
                for v in values {
                    let item = self.frozen(v)?;
                    if item.ty != element.ir() || item.span != span {
                        return Err("invalid frozen array element");
                    }
                    items.push(item);
                }
                (ValueType::Array(ty).ir(), ExprKind::Array(items))
            }
            Value::Construct {
                record,
                base: None,
                fields,
            } => self.frozen_record(span, record, fields)?,
            _ => return Err("expected a computed constant value"),
        };
        Ok(Expr { id, span, ty, kind })
    }

    pub(in crate::ir::image) fn data_constant(
        &mut self,
        constant: usize,
        node_ids: Vec<u32>,
        span: Span,
    ) -> Result<(Type, ExprKind), &'static str> {
        let c = self.constants.get(constant).ok_or("unknown constant")?;
        if self.format_version < IR_DATA_CONSTANTS || !typed(&c.ty) || span.start() >= span.end() {
            return Err("invalid data constant use");
        }
        for &n in &node_ids {
            let id = NodeId(n as usize);
            if id.0 >= ir_node_limit(self.format_version) || !self.ids.insert(id) {
                return Err("invalid constant use node");
            }
        }
        // A short reference can expand to a large tree. Check node count
        // and repeated text before allocating any of the copy.
        let mut count = 0;
        let mut bytes = 0;
        input::visit_expr(&c.value, &mut |e| {
            count += 1;
            bytes += match &e.kind {
                ExprKind::String(s) | ExprKind::Float { text: s } => s.len(),
                ExprKind::Construct {
                    type_name, fields, ..
                } => type_name.len() + fields.iter().map(|f| f.name.len()).sum::<usize>(),
                _ => 0,
            };
        });
        if count != node_ids.len() {
            return Err("constant use has the wrong number of nodes");
        }
        self.reserve_constant_bytes(bytes)?;
        let mut value = c.value.clone();
        let mut ids = node_ids.into_iter();
        aggregates::visit_expr(&mut value, &mut |e| {
            e.id = NodeId(ids.next().expect("checked constant tree") as usize);
            e.span = span;
            if let ExprKind::Construct { fields, .. } = &mut e.kind {
                for f in fields {
                    f.origin = FieldValueOrigin::Generated { span };
                }
            }
        });
        Ok((
            c.ty.clone(),
            ExprKind::Constant {
                id: constant,
                value: Box::new(value),
            },
        ))
    }

    pub(in crate::ir::image) fn reserve_constant_bytes(
        &mut self,
        n: usize,
    ) -> Result<(), &'static str> {
        self.remaining_constant_bytes = self
            .remaining_constant_bytes
            .checked_sub(n)
            .ok_or("too much expanded constant data")?;
        Ok(())
    }
}
