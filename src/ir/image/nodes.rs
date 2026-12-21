//! IR 40 records each node's fields in a fixed order. A map and an array
//! carry the same values. Check the actual shape against the file version.
use super::{IR_COMPACT, Node};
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
}

impl NodeLayout {
    pub(super) fn named(&self) -> bool {
        *self == Self::Named
    }

    pub(super) fn check(self, version: u16) -> Result<(), &'static str> {
        if (self == Self::Ordered) != (version == IR_COMPACT) {
            return Err("node fields do not match IR format");
        }
        Ok(())
    }
}

// The remote derive on Node implements the original named fields. Select
// the shape before descending into op so nested expressions are read once.
impl<T: Serialize> Serialize for Node<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.layout {
            NodeLayout::Named => Node::serialize(self, serializer),
            NodeLayout::Ordered => {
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
