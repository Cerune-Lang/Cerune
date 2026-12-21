//! IR 40 records each node's fields in a fixed order. A map and an array
//! carry the same values. Check the actual shape against the file version.
use super::{
    Binding, IR_BUNDLED, IR_COMPACT, IR_ORDERED_BINDINGS, MAX_SOURCE_BYTES, Node, Value, ValueType,
    records, sources,
};
use serde::{
    Deserialize, Serialize,
    de::{MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};
use std::{fmt, marker::PhantomData};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum NodeLayout {
    #[default]
    #[serde(skip)]
    Named,
    #[serde(rename = "id,file,start,end,op")]
    Ordered,
    #[serde(rename = "id,file,start,end,op;read=id,name,ty")]
    OrderedReads,
    #[serde(rename = "id,file,start,end,op;read=id,name,ty;bind=id,name,ty,borrowed,mutable,value")]
    OrderedBindings,
}

impl NodeLayout {
    pub(super) fn named(&self) -> bool {
        *self == Self::Named
    }

    pub(super) fn for_program(
        self,
        inputs: &sources::Inputs<'_>,
        records: &[records::Record],
    ) -> Self {
        if self == Self::OrderedBindings {
            self
        } else if sources::total_bytes(inputs.entry.text(), &inputs.imports) > MAX_SOURCE_BYTES {
            Self::OrderedReads
        } else if records::has_enum_arrays(records) {
            Self::Ordered
        } else {
            self
        }
    }

    pub(super) fn check_header(self, version: u16) -> Result<(), &'static str> {
        if (self == Self::OrderedBindings) != (version >= IR_ORDERED_BINDINGS) {
            return Err("binding fields do not match IR format");
        }
        if (self == Self::OrderedReads) != (version == IR_BUNDLED) {
            return Err("read fields do not match IR format");
        }
        self.check(version)
    }

    pub(super) fn check(self, version: u16) -> Result<(), &'static str> {
        if self.named() != (version < IR_COMPACT) {
            return Err("node fields do not match IR format");
        }
        Ok(())
    }
}

// Assignment targets and fixed borrows retain their named fields.
// For a variable read, try the tuple first because
// serde's derived struct reader can also consume a sequence.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Read {
    Row(u32, String, ValueType),
    Named(Binding),
}

impl Read {
    pub(super) fn encode(layout: NodeLayout, binding: Binding) -> Self {
        if matches!(
            layout,
            NodeLayout::OrderedReads | NodeLayout::OrderedBindings
        ) {
            Self::Row(binding.id, binding.name, binding.ty)
        } else {
            Self::Named(binding)
        }
    }

    pub(super) fn id(&self) -> u32 {
        match self {
            Self::Row(id, ..) => *id,
            Self::Named(binding) => binding.id,
        }
    }

    pub(super) fn binding(self, version: u16) -> Result<Binding, &'static str> {
        match self {
            Self::Row(id, name, ty) if version >= IR_BUNDLED => Ok(Binding { id, name, ty }),
            Self::Named(binding) if version < IR_BUNDLED => Ok(binding),
            _ => Err("variable read does not match IR format"),
        }
    }
}

// The remote derive on Node implements the original named fields. Select
// the shape before descending into op so nested expressions are read once.
impl<T: Serialize> Serialize for Node<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.layout {
            NodeLayout::Named => Node::serialize(self, serializer),
            NodeLayout::Ordered | NodeLayout::OrderedReads | NodeLayout::OrderedBindings => {
                (self.id, self.file, self.start, self.end, &self.op).serialize(serializer)
            }
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Node<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(NodeVisitor(PhantomData))
    }
}

struct NodeVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for NodeVisitor<T> {
    type Value = Node<T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an IR node with id, file, start, end and op")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        Node::deserialize(MapAccessDeserializer::new(map))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        let (id, file, start, end, op) =
            Deserialize::deserialize(serde::de::value::SeqAccessDeserializer::new(seq))?;
        Ok(Node {
            id,
            file,
            start,
            end,
            op,
            layout: NodeLayout::Ordered,
        })
    }
}

// Read the initializer exactly once. The map form omits a false borrowed
// flag. An ordered declaration always has both flags in the header order.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub(super) struct Bind {
    #[serde(skip)]
    pub(super) ordered: bool,
    pub(super) declaration: Binding,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) borrowed: bool,
    pub(super) mutable: bool,
    pub(super) value: Node<Value>,
}

impl Serialize for Bind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.ordered {
            let d = &self.declaration;
            (
                d.id,
                &d.name,
                d.ty,
                self.borrowed,
                self.mutable,
                &self.value,
            )
                .serialize(serializer)
        } else {
            Bind::serialize(self, serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Bind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(BindVisitor)
    }
}

struct BindVisitor;

impl<'de> Visitor<'de> for BindVisitor {
    type Value = Bind;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a binding with a declaration, flags and initializer")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Bind, A::Error> {
        Bind::deserialize(MapAccessDeserializer::new(map))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Bind, A::Error> {
        let (id, name, ty, borrowed, mutable, value) =
            Deserialize::deserialize(serde::de::value::SeqAccessDeserializer::new(seq))?;
        Ok(Bind {
            ordered: true,
            declaration: Binding { id, name, ty },
            borrowed,
            mutable,
            value,
        })
    }
}
