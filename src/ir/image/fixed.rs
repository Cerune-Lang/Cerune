//! One-dimensional arrays have value semantics. A scalar keeps its old
//! spelling ("i64", "string", ...), while an array records its element and, when fixed, its length.
use super::*;
use crate::ir::AssignmentProjection;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ValueType {
    Scalar(Scalar),
    Array(Fixed),
    Dynamic { dynamic: Scalar },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fixed {
    pub element: Scalar,
    #[serde(deserialize_with = "length")]
    pub length: usize,
}

fn length<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<usize, D::Error> {
    let n = usize::deserialize(reader)?;
    if !(1..=MAX_ARRAY_LEN).contains(&n) {
        return Err(serde::de::Error::custom("invalid fixed array length"));
    }
    Ok(n)
}

impl From<Scalar> for ValueType {
    fn from(ty: Scalar) -> Self {
        Self::Scalar(ty)
    }
}

impl ValueType {
    pub(super) fn from_ir(ty: &Type) -> Result<Self, &'static str> {
        match ty {
            Type::DynamicArray { element } => Ok(Self::Dynamic {
                dynamic: Scalar::from_ir(element)?,
            }),
            Type::Array { element, length } => Ok(Self::Array(Fixed {
                element: Scalar::from_ir(element)?,
                length: *length,
            })),
            _ => Ok(Self::Scalar(Scalar::from_ir(ty)?)),
        }
    }

    pub(super) fn ir(self) -> Type {
        match self {
            Self::Scalar(ty) => ty.ir(),
            Self::Dynamic { dynamic } => Type::DynamicArray {
                element: Box::new(dynamic.ir()),
            },
            Self::Array(a) => Type::Array {
                element: Box::new(a.element.ir()),
                length: a.length,
            },
        }
    }

    pub(super) fn ir_version(self) -> u16 {
        match self {
            Self::Scalar(t) => t.ir_version(),
            Self::Array(_) => 12,
            Self::Dynamic { .. } => 16,
        }
    }

    pub(super) fn element(self) -> Result<Scalar, &'static str> {
        match self {
            Self::Array(a) => Ok(a.element),
            Self::Dynamic { dynamic } => Ok(dynamic),
            _ => Err("expected an array"),
        }
    }

    pub(super) fn array(self) -> Result<Fixed, &'static str> {
        match self {
            Self::Array(a) => Ok(a),
            _ => Err("expected a fixed array"),
        }
    }
}

impl Decoder<'_> {
    pub(super) fn array_write(
        &mut self,
        statement: Span,
        target: Binding,
        range: functions::SourceRange,
        index: Node<Value>,
        value: Node<Value>,
    ) -> Result<StatementKind, &'static str> {
        let (id, mutable) = self.resolve(&target)?;
        if !mutable {
            return Err("assignment to immutable array");
        }
        let scalar = target.ty.element()?;
        let element = scalar.ir();
        let span = range.decode(self.source)?;
        let index = self.typed_value(index, Scalar::I64)?;
        let value = self.typed_value(value, scalar)?;
        if !functions::SourceRange::encode(statement)?.contains(&range)
            || !range.contains(&functions::SourceRange::encode(index.span)?)
            || !range.precedes(&functions::SourceRange::encode(value.span)?)
        {
            return Err("invalid array assignment positions");
        }
        Ok(StatementKind::Assignment {
            target: AssignmentTarget {
                id,
                name: target.name,
                root_ty: target.ty.ir(),
                ty: element.clone(),
                projections: vec![match target.ty {
                    ValueType::Dynamic { .. } => AssignmentProjection::DynamicIndex {
                        index,
                        element,
                        span,
                    },
                    _ => AssignmentProjection::Index {
                        index,
                        element,
                        length: target.ty.array()?.length,
                        span,
                    },
                }],
            },
            value,
        })
    }
}
