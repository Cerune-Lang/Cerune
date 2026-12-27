//! Share the conversion names and type checks between IR and VM readers.
use super::Scalar;
use crate::types::{ConversionMode, NumericType};
use serde::{Deserialize, Deserializer, Serializer, de::Error};

pub(super) fn serialize<S: Serializer>(mode: &ConversionMode, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(mode.name())
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ConversionMode, D::Error> {
    let name = String::deserialize(d)?;
    // The source spells an exact conversion as either f64(x) or convert<f64>(x).
    // Both store the mode "exact". IR also retains the spelling.
    if name == ConversionMode::Exact.name() {
        return Ok(ConversionMode::Exact);
    }
    ConversionMode::from_name(&name)
        .filter(|m| m.name() == name)
        .ok_or_else(|| D::Error::custom("unknown numeric conversion mode"))
}

impl From<NumericType> for Scalar {
    fn from(value: NumericType) -> Self {
        match value {
            NumericType::Integer(t) => Self::Integer(t),
            NumericType::F32 => Self::F32,
            NumericType::F64 => Self::F64,
        }
    }
}

pub(super) fn checked(
    from: Scalar,
    to: Scalar,
    mode: ConversionMode,
) -> Result<(NumericType, NumericType), &'static str> {
    let number = |t| match t {
        Scalar::Integer(i) => Ok(NumericType::Integer(i)),
        Scalar::F32 => Ok(NumericType::F32),
        Scalar::F64 => Ok(NumericType::F64),
        Scalar::Bool | Scalar::String => Err("expected a numeric type"),
    };
    let pair = (number(from)?, number(to)?);
    match pair {
        (NumericType::Integer(_), NumericType::Integer(_)) => Err("expected an integer conversion"),
        (NumericType::F32 | NumericType::F64, NumericType::Integer(_)) => Ok(pair),
        _ if mode == ConversionMode::Exact => Ok(pair),
        _ => Err("rounding requires a float input and integer result"),
    }
}
