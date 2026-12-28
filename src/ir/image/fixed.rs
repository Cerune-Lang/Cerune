//! Arrays have value semantics. A scalar keeps its old
//! spelling ("i64", "string", ...), while an array records its element and, when fixed, its length.
use super::*;
use crate::ir::AssignmentProjection;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ValueType {
    Scalar(Scalar),
    Record { record: usize },
    Array(Fixed),
    Dynamic { dynamic: Element },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "FixedWire")]
pub(super) struct Fixed {
    pub element: Element,
    pub length: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixedWire {
    element: Element,
    length: usize,
}

impl TryFrom<FixedWire> for Fixed {
    type Error = &'static str;
    fn try_from(value: FixedWire) -> Result<Self, Self::Error> {
        Self::new(value.element, value.length)
    }
}

impl Fixed {
    pub(super) fn new(element: Element, length: usize) -> Result<Self, &'static str> {
        if !(1..=MAX_ARRAY_LEN).contains(&length) {
            return Err("invalid fixed array length");
        }
        element.check_extent(length)?;
        Ok(Self { element, length })
    }
}

impl From<Scalar> for ValueType {
    fn from(ty: Scalar) -> Self {
        Self::Scalar(ty)
    }
}

impl ValueType {
    pub(super) fn from_ir(ty: &Type) -> Result<Self, &'static str> {
        match ty {
            Type::Named(id) => Ok(Self::Record { record: id.0 }),
            Type::DynamicArray { element } => Ok(Self::Dynamic {
                dynamic: Element::from_ir(element)?,
            }),
            Type::Array { element, length } => Ok(Self::Array(Fixed::new(
                Element::from_ir(element)?,
                *length,
            )?)),
            _ => Ok(Self::Scalar(Scalar::from_ir(ty)?)),
        }
    }

    pub(super) fn ir(self) -> Type {
        match self {
            Self::Scalar(ty) => ty.ir(),
            Self::Record { record } => Type::Named(crate::ir::TypeId(record)),
            Self::Dynamic { dynamic } => Type::DynamicArray {
                element: Box::new(dynamic.ir()),
            },
            Self::Array(a) => Type::Array {
                element: Box::new(a.element.ir()),
                length: a.length,
            },
        }
    }

    pub(super) fn nested(self) -> bool {
        self.element().is_ok_and(Element::nested)
    }

    pub(super) fn ir_version(self) -> u16 {
        match self {
            Self::Scalar(t) => t.ir_version(),
            Self::Record { .. } => 6,
            Self::Array(_) => 12,
            Self::Dynamic { .. } => 16,
        }
    }

    pub(super) fn element(self) -> Result<Element, &'static str> {
        match self {
            Self::Array(a) => Ok(a.element),
            Self::Dynamic { dynamic } => Ok(dynamic),
            _ => Err("expected an array"),
        }
    }

    pub(super) fn at_depth(mut self, depth: usize) -> Result<Self, &'static str> {
        for _ in 0..depth {
            self = self.element()?.into();
        }
        Ok(self)
    }

    pub(super) fn array(self) -> Result<Fixed, &'static str> {
        match self {
            Self::Array(a) => Ok(a),
            _ => Err("expected a fixed array"),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Subscript {
    pub range: functions::SourceRange,
    pub index: Node<Value>,
}

impl Subscript {
    pub(super) fn encode(
        layout: NodeLayout,
        part: &AssignmentProjection,
    ) -> Result<Self, &'static str> {
        let (AssignmentProjection::Index { index, span, .. }
        | AssignmentProjection::DynamicIndex { index, span, .. }) = part;
        Ok(Self {
            range: functions::SourceRange::encode(*span)?,
            index: encode_expr(layout, index)?,
        })
    }
}

impl Decoder<'_> {
    pub(super) fn array_write(
        &mut self,
        statement: Span,
        target: Binding,
        indices: impl Iterator<Item = Subscript>,
        value: Node<Value>,
    ) -> Result<StatementKind, &'static str> {
        use functions::SourceRange;
        let (id, mutable) = self.resolve(&target)?;
        if !mutable {
            return Err("assignment to immutable array");
        }
        let statement_span = statement;
        let statement = SourceRange::encode(statement)?;
        let mut ty = target.ty;
        let mut projections = Vec::new();
        let mut previous: Option<SourceRange> = None;
        for Subscript { range, index } in indices {
            let child = ty.element()?;
            let element = child.ir();
            let span = range.decode(self.source)?;
            let index = self.typed_value(index, Scalar::I64)?;
            if !statement.contains(&range)
                || !range.contains(&SourceRange::encode(index.span)?)
                || previous.is_some_and(|last| !last.precedes(&range))
            {
                return Err("invalid array assignment positions");
            }
            projections.push(match ty {
                ValueType::Dynamic { .. } => AssignmentProjection::DynamicIndex {
                    index,
                    element,
                    span,
                },
                _ => AssignmentProjection::Index {
                    index,
                    element,
                    length: ty.array()?.length,
                    span,
                },
            });
            ty = child.into();
            previous = Some(range);
        }
        let value = self.typed_value(value, ty)?;
        let last = previous.ok_or("missing array index")?;
        if matches!(target.ty, ValueType::Array(_))
            && target.ty.contains_dynamic(self.layouts)
            && records::temporary(&target.name)
        {
            // A generated row copy keeps the same origin for index and value.
            // Owners::verify must match this write to the whole counted loop.
            if projections.len() != 1 || last != statement || value.span != statement_span {
                return Err("invalid fixed row copy position");
            }
            self.pending_copies.insert(value.id);
        } else if !last.precedes(&SourceRange::encode(value.span)?) {
            return Err("invalid array assignment positions");
        }
        Ok(StatementKind::Assignment {
            target: AssignmentTarget {
                id,
                name: target.name,
                root_ty: target.ty.ir(),
                ty: ty.ir(),
                projections,
            },
            value,
        })
    }
}
