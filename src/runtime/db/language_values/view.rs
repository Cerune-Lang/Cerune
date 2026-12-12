use crate::{
    ir,
    runtime::{
        array_heap::ArrayValue, numeric::Number, string_heap::StringValue, value::AggregateValue,
    },
};

pub(crate) enum View<'a, V> {
    Fields(&'a [V]),
    Number(Number),
    Text(&'a StringValue),
    Array(&'a ArrayValue<V>),
    Other,
}
pub(crate) trait DbValue: AggregateValue + Clone {
    fn view(&self) -> View<'_, Self>;
    fn from_real(n: f64) -> Self;
    fn from_text(text: StringValue) -> Self;
    fn from_array(element: &ir::Type, storage: ArrayValue<Self>) -> Self;
}
impl DbValue for crate::runtime::value::Value {
    fn view(&self) -> View<'_, Self> {
        match self {
            Self::Aggregate { fields, .. } => View::Fields(fields),
            Self::DynamicArray { storage, .. } => View::Array(storage),
            Self::String(text) => View::Text(text),
            Self::Number(n) => View::Number(*n),
            _ => View::Other,
        }
    }
    fn from_real(n: f64) -> Self {
        Self::Number(Number::F64(n))
    }
    fn from_text(text: StringValue) -> Self {
        Self::String(text)
    }
    fn from_array(element: &ir::Type, storage: ArrayValue<Self>) -> Self {
        Self::DynamicArray {
            element: element.clone(),
            storage,
        }
    }
}
impl DbValue for crate::vm::Value {
    fn view(&self) -> View<'_, Self> {
        match self {
            Self::Aggregate { fields, .. } => View::Fields(fields),
            Self::DynamicArray { storage, .. } => View::Array(storage),
            Self::String(text) => View::Text(text),
            Self::Integer(n, t) => View::Number(Number::Integer(*n, *t)),
            Self::F64(n) => View::Number(Number::F64(*n)),
            _ => View::Other,
        }
    }
    fn from_real(n: f64) -> Self {
        Self::F64(n)
    }
    fn from_text(text: StringValue) -> Self {
        Self::String(text)
    }
    fn from_array(element: &ir::Type, storage: ArrayValue<Self>) -> Self {
        Self::DynamicArray {
            element: element.clone().into(),
            storage,
        }
    }
}
