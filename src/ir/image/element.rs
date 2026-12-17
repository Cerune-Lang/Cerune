//! Keep scalar spellings from older images. For a row, store dimensions
//! outermost first. JSON null means dynamic. Depth is bounded before constructing
//! an IR or VM type, including for untrusted images.
use super::{Fixed, MAX_ARRAY_LEN, Scalar, Type, ValueType};
use serde::{Deserialize, Serialize};

pub(super) const MAX_RANK: usize = 8;
pub(super) const MAX_FIXED_ITEMS: usize = MAX_ARRAY_LEN * MAX_ARRAY_LEN;

#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Wire {
    Scalar(Scalar),
    Row {
        leaf: Scalar,
        dimensions: Vec<Option<usize>>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Wire", into = "Wire")]
pub(super) struct Element {
    leaf: Scalar,
    // None marks unused positions. Zero represents a dynamic dimension.
    dimensions: [Option<u8>; MAX_RANK - 1],
}

impl TryFrom<Wire> for Element {
    type Error = &'static str;
    fn try_from(wire: Wire) -> Result<Self, Self::Error> {
        match wire {
            Wire::Scalar(leaf) => Self::new(leaf, &[]),
            Wire::Row { leaf, dimensions } if !dimensions.is_empty() => {
                Self::new(leaf, &dimensions)
            }
            _ => Err("missing row dimensions"),
        }
    }
}

impl From<Element> for Wire {
    fn from(element: Element) -> Self {
        if !element.nested() {
            return Self::Scalar(element.leaf);
        }
        let dimensions = element
            .dimensions
            .into_iter()
            .flatten()
            .map(|n| (n != 0).then_some(n as usize))
            .collect();
        Self::Row {
            leaf: element.leaf,
            dimensions,
        }
    }
}

impl Element {
    pub(super) fn new(leaf: Scalar, dims: &[Option<usize>]) -> Result<Self, &'static str> {
        let mut dimensions = [None; MAX_RANK - 1];
        if dims.len() > dimensions.len() {
            return Err("too many array dimensions");
        }
        for (slot, length) in dimensions.iter_mut().zip(dims) {
            *slot = Some(match length {
                Some(n) if (1..=MAX_ARRAY_LEN).contains(n) => *n as u8,
                Some(_) => return Err("invalid row length"),
                None => 0,
            });
        }
        let element = Self { leaf, dimensions };
        element.check_extent(1)?;
        Ok(element)
    }

    pub(super) fn check_extent(self, outer: usize) -> Result<(), &'static str> {
        // Bound each contiguous block of fixed lengths. A dynamic row has
        // separately budgeted storage and starts a new block.
        let mut items = outer;
        for n in self.dimensions.into_iter().flatten() {
            items = if n == 0 { 1 } else { items * n as usize };
            if items > MAX_FIXED_ITEMS {
                return Err("too many fixed array elements");
            }
        }
        Ok(())
    }

    pub(super) fn fixed_items(self, outer: usize) -> Result<usize, &'static str> {
        // check_extent validated the product when the array was decoded.
        self.dimensions
            .into_iter()
            .flatten()
            .try_fold(outer, |count, length| {
                if length == 0 {
                    Err("dynamic row in record")
                } else {
                    Ok(count * length as usize)
                }
            })
    }

    pub(super) fn from_ir(mut ty: &Type) -> Result<Self, &'static str> {
        let mut dims = Vec::new();
        loop {
            match ty {
                Type::Array { element, length } => {
                    dims.push(Some(*length));
                    ty = element;
                }
                Type::DynamicArray { element } => {
                    dims.push(None);
                    ty = element;
                }
                _ => return Self::new(Scalar::from_ir(ty)?, &dims),
            }
        }
    }

    pub(super) fn nested(self) -> bool {
        self.dimensions[0].is_some()
    }

    pub(super) fn managed(self) -> bool {
        self.leaf == Scalar::String || self.dimensions.contains(&Some(0))
    }

    pub(super) fn ir(self) -> Type {
        self.dimensions
            .into_iter()
            .rev()
            .flatten()
            .fold(self.leaf.ir(), |ty, n| {
                let element = Box::new(ty);
                if n == 0 {
                    Type::DynamicArray { element }
                } else {
                    Type::Array {
                        element,
                        length: n as usize,
                    }
                }
            })
    }

    pub(super) fn width(self) -> u64 {
        crate::ir::element_width(&[], &self.ir())
    }
}

impl From<Element> for ValueType {
    fn from(mut row: Element) -> Self {
        let Some(n) = row.dimensions[0] else {
            return Self::Scalar(row.leaf);
        };
        row.dimensions.rotate_left(1);
        row.dimensions[MAX_RANK - 2] = None;
        if n == 0 {
            Self::Dynamic { dynamic: row }
        } else {
            Self::Array(Fixed {
                element: row,
                length: n as usize,
            })
        }
    }
}
