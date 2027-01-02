//! Field storage for records, enum payloads and function values.
use super::Value;
use std::rc::Rc;

// Loads share ordinary fields. I/O reserves a Vec before it touches the
// outside world, then fills that allocation without another conversion.
#[derive(Debug, Clone)]
pub(crate) enum AggregateFields<V> {
    Shared(Rc<[V]>),
    Prepared(Vec<V>),
}

impl<V> std::ops::Deref for AggregateFields<V> {
    type Target = [V];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Shared(fields) => fields,
            Self::Prepared(fields) => fields,
        }
    }
}

impl<V: Clone> AggregateFields<V> {
    pub(crate) fn as_mut_slice(&mut self) -> &mut [V] {
        match self {
            Self::Shared(fields) => Rc::make_mut(fields),
            Self::Prepared(fields) => fields,
        }
    }

    pub(crate) fn into_field(self, index: usize) -> Option<V> {
        match self {
            Self::Shared(values) => values.get(index).cloned(),
            Self::Prepared(mut values) => (index < values.len()).then(|| values.swap_remove(index)),
        }
    }
}

// HIR, MIR, SSA and saved constants supply fields in source order. A
// constructor checks for omissions after evaluating every supplied field.
// An update starts with the actual base layout and detaches on first write.
// A run reuses the temporary slots between constructors. Both interpreters
// finish evaluating child expressions before they start filling the slots.
pub(crate) enum FieldBuilder<'a> {
    New(&'a mut Vec<Option<Value>>),
    Update(AggregateFields<Value>),
}

impl<'a> FieldBuilder<'a> {
    pub(crate) fn new(
        slots: &'a mut Vec<Option<Value>>,
        count: usize,
        base: Option<AggregateFields<Value>>,
    ) -> Self {
        match base {
            Some(fields) => Self::Update(fields),
            None => {
                slots.clear();
                slots.resize_with(count, || None);
                Self::New(slots)
            }
        }
    }

    pub(crate) fn set(&mut self, index: usize, value: Value) -> Option<()> {
        match self {
            Self::New(slots) => *slots.get_mut(index)? = Some(value),
            Self::Update(fields) => *fields.as_mut_slice().get_mut(index)? = value,
        }
        Some(())
    }

    pub(crate) fn finish(self) -> Option<AggregateFields<Value>> {
        match self {
            Self::Update(fields) => Some(fields),
            Self::New(slots) => {
                let values = slots.drain(..);
                if values.as_slice().iter().any(Option::is_none) {
                    return None;
                }
                Some(AggregateFields::Shared(
                    values.map(Option::unwrap).collect(),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Type, TypeId};
    use crate::runtime::value::AggregateValue;

    #[test]
    fn updates_detach_once_and_share_unchanged_values() {
        let row: Rc<[Value]> = Rc::from([Value::Bool(true)]);
        let mut slots = Vec::new();
        let mut initial = FieldBuilder::new(&mut slots, 2, None);
        initial
            .set(
                1,
                Value::Array {
                    element: Type::Bool,
                    values: row.clone(),
                },
            )
            .unwrap();
        initial.set(0, Value::Bool(false)).unwrap();
        let saved = initial.finish().unwrap();

        let copy = FieldBuilder::new(&mut slots, 2, Some(saved.clone()))
            .finish()
            .unwrap();
        assert_eq!(copy.as_ptr(), saved.as_ptr());
        let mut update = FieldBuilder::new(&mut slots, 2, Some(copy));
        update.set(0, Value::Bool(true)).unwrap();
        let mut changed = update.finish().unwrap();
        assert_ne!(saved.as_ptr(), changed.as_ptr());
        assert!(matches!(saved[0], Value::Bool(false)));
        assert!(matches!(changed[0], Value::Bool(true)));
        let Value::Array { values, .. } = &changed[1] else {
            panic!()
        };
        assert!(Rc::ptr_eq(&row, values));
        let unique = changed.as_ptr();
        changed.as_mut_slice()[0] = Value::Bool(false);
        assert_eq!(unique, changed.as_ptr());
    }

    #[test]
    fn constructor_uses_the_last_write_and_requires_all_fields() {
        let mut slots = Vec::new();
        let mut fields = FieldBuilder::new(&mut slots, 2, None);
        fields.set(1, Value::Bool(false)).unwrap();
        assert!(fields.set(2, Value::Bool(true)).is_none());
        assert!(fields.finish().is_none());
        assert!(slots.is_empty());
        let start = slots.as_ptr();

        let mut fields = FieldBuilder::new(&mut slots, 1, None);
        fields.set(0, Value::Bool(false)).unwrap();
        fields.set(0, Value::Bool(true)).unwrap();
        let base = fields.finish().unwrap();
        assert!(slots.is_empty());
        assert_eq!(start, slots.as_ptr());
        let mut update = FieldBuilder::new(&mut slots, 2, Some(base));
        assert!(update.set(1, Value::Bool(false)).is_none());
        assert!(matches!(&*update.finish().unwrap(), [Value::Bool(true)]));
    }

    #[test]
    fn prepared_io_fields_keep_the_original_buffer() {
        let fields = vec![Value::Bool(false), Value::Bool(true)];
        let start = fields.as_ptr();
        let mut result = Value::aggregate(TypeId(0), fields);
        assert_eq!(result.parts().1.as_ptr(), start);
        let Value::Aggregate { fields, .. } = result else {
            panic!()
        };
        assert!(fields.clone().into_field(2).is_none());
        assert!(matches!(fields.into_field(1), Some(Value::Bool(true))));
    }
}
