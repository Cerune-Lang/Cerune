//! Keep scalar spellings from older images. For a row, store dimensions
//! outermost first. JSON null means dynamic. Depth is bounded before constructing
//! an IR or VM type, including for untrusted images.
use super::{Fixed, MAX_ARRAY_LEN, Scalar, Type, ValueType};
use serde::{Deserialize, Serialize};

pub(super) const MAX_RANK: usize = 8;
// A wider dimension still shares the original storage budget with its rows.
pub(super) const MAX_FIXED_ITEMS: usize = 4_096;

#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Wire {
    Item(Leaf),
    Row {
        leaf: Leaf,
        dimensions: Vec<Option<usize>>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Leaf {
    Scalar(Scalar),
    Record { record: usize },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Wire", into = "Wire")]
pub(super) struct Element {
    leaf: Leaf,
    // None marks unused positions. Zero represents a dynamic dimension.
    dimensions: [Option<u8>; MAX_RANK - 1],
}

impl TryFrom<Wire> for Element {
    type Error = &'static str;
    fn try_from(wire: Wire) -> Result<Self, Self::Error> {
        match wire {
            Wire::Item(leaf) => Self::new(leaf, &[]),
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
            return Self::Item(element.leaf);
        }
        Self::Row {
            leaf: element.leaf,
            dimensions: element.dimensions(),
        }
    }
}

impl Element {
    pub(super) fn new(leaf: Leaf, dims: &[Option<usize>]) -> Result<Self, &'static str> {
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

    pub(super) fn has_wide_dimension(self) -> bool {
        self.dimensions
            .into_iter()
            .flatten()
            .any(|n| usize::from(n) > super::LEGACY_ARRAY_LEN)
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

    // Only the descriptor of a dynamic row lives inside the record.
    // check_extent bounds each block, and Data::include checks the leaf type.
    pub(super) fn fixed_items(self, outer: usize) -> usize {
        self.dimensions
            .into_iter()
            .flatten()
            .take_while(|&length| length != 0)
            .fold(outer, |count, length| count * length as usize)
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
                Type::Named(id) => return Self::new(Leaf::Record { record: id.0 }, &dims),
                _ => return Self::new(Leaf::Scalar(Scalar::from_ir(ty)?), &dims),
            }
        }
    }

    pub(super) fn nested(self) -> bool {
        self.dimensions[0].is_some()
    }

    pub(super) fn dynamic_row(self) -> bool {
        self.dimensions.contains(&Some(0))
    }

    // A fixed field with these elements can be copied by value at a push.
    // A dynamic row or string needs its own copy or retain instructions.
    pub(super) fn plain_values(self) -> bool {
        !self.dynamic_row() && matches!(self.leaf, Leaf::Scalar(kind) if kind != Scalar::String)
    }

    pub(super) fn managed(self, layouts: &[super::records::Layout]) -> bool {
        self.leaf == Leaf::Scalar(Scalar::String)
            || self.dynamic_row()
            || self
                .record()
                .is_some_and(|record| super::ValueType::Record { record }.managed(layouts))
    }

    // The innermost block holds the records themselves. Outer dynamic
    // dimensions store a reference and have their own allocation limits.
    pub(super) fn leaf_count(self, outer: usize) -> usize {
        self.dimensions
            .into_iter()
            .flatten()
            .fold(outer, |n, len| if len == 0 { 1 } else { n * len as usize })
    }

    pub(super) fn record(self) -> Option<usize> {
        match self.leaf {
            Leaf::Record { record } => Some(record),
            Leaf::Scalar(_) => None,
        }
    }

    pub(super) fn dimensions(self) -> Vec<Option<usize>> {
        self.dimensions
            .into_iter()
            .flatten()
            .map(|n| (n != 0).then_some(n as usize))
            .collect()
    }

    pub(super) fn item(self) -> ValueType {
        match self.leaf {
            Leaf::Record { record } => ValueType::Record { record },
            Leaf::Scalar(ty) => ValueType::Scalar(ty),
        }
    }

    pub(super) fn ir(self) -> Type {
        self.dimensions
            .into_iter()
            .rev()
            .flatten()
            .fold(self.item().ir(), |ty, n| {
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

    pub(super) fn width(self, layouts: &[super::records::Layout]) -> Result<u64, &'static str> {
        if self.record().is_some_and(|id| id >= layouts.len()) {
            return Err("unknown array record");
        }
        Ok(crate::ir::element_width_by(&self.ir(), |id| {
            layouts[id.0].bytes
        }))
    }
}

impl From<Element> for ValueType {
    fn from(mut row: Element) -> Self {
        let Some(n) = row.dimensions[0] else {
            return row.item();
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
