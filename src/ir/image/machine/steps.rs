//! VM 35 keeps the column names once per image. A missing origin is
//! encoded as null, as in the named instruction format.
use super::{SourceRange, Step};
use serde::{
    Deserialize, Serialize,
    de::{
        MapAccess, SeqAccess, Visitor,
        value::{MapAccessDeserializer, SeqAccessDeserializer},
    },
};
use std::fmt;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Layout {
    #[default]
    #[serde(skip)]
    Named,
    #[serde(skip)]
    OmitNullCondition,
    #[serde(rename = "[id,file,start,end],if_condition,op")]
    Ordered,
}

impl Layout {
    pub(super) fn named(&self) -> bool {
        *self != Self::Ordered
    }
}

impl Serialize for Step {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        if self.layout == Layout::Ordered {
            let origin = self
                .origin
                .as_ref()
                .map(|(id, span)| (*id, span.file, span.start, span.end));
            return (origin, self.if_condition, &self.op).serialize(serializer);
        }
        // Older versions included an explicit null on non-branches.
        let condition = self.layout == Layout::Named || self.if_condition.is_some();
        let mut step = serializer.serialize_struct("Step", 2 + usize::from(condition))?;
        step.serialize_field("origin", &self.origin)?;
        if condition {
            step.serialize_field("if_condition", &self.if_condition)?;
        }
        step.serialize_field("op", &self.op)?;
        step.end()
    }
}

impl<'de> Deserialize<'de> for Step {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StepVisitor)
    }
}

struct StepVisitor;
impl<'de> Visitor<'de> for StepVisitor {
    type Value = Step;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a VM instruction with origin, condition and operation")
    }
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Step, A::Error> {
        Step::deserialize(MapAccessDeserializer::new(map))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Step, A::Error> {
        let (origin, if_condition, op): (Option<(usize, u32, u32, u32)>, _, _) =
            Deserialize::deserialize(SeqAccessDeserializer::new(seq))?;
        Ok(Step {
            origin: origin.map(|(id, file, start, end)| (id, SourceRange { file, start, end })),
            if_condition,
            op,
            layout: Layout::Ordered,
        })
    }
}
