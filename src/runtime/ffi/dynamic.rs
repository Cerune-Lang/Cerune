//! Convert the borrowed std:ffi slice before entering C. Only the selected
//! window is visible to the registry. Return a status for rejected calls.
use super::{Error as Failure, I, N, Origin, Registry, Scalar};
use crate::{
    ir::{Type, TypeDefinition, TypeId},
    runtime::{array_heap::ArrayError, numeric::Number, value::IoValue},
};
#[derive(Debug)]
pub(crate) enum Error {
    Invalid,
    Array(ArrayError),
}

const VALUES: [(&str, Scalar); 10] = [
    ("I8", Scalar::I8(0)),
    ("U8", Scalar::U8(0)),
    ("I16", Scalar::I16(0)),
    ("U16", Scalar::U16(0)),
    ("I32", Scalar::I32(0)),
    ("U32", Scalar::U32(0)),
    ("I64", Scalar::I64(0)),
    ("U64", Scalar::U64(0)),
    ("F32", Scalar::F32(0.0)),
    ("F64", Scalar::F64(0.0)),
];
const STATUS: [&str; 10] = [
    "Ok",
    "Unconfigured",
    "Unregistered",
    "PermissionDenied",
    "SignatureMismatch",
    "LoadFailed",
    "MissingSymbol",
    "InvalidResult",
    "CallFailed",
    "ReleaseFailed",
];

pub(crate) trait Argument: IoValue {
    fn scalar(&self) -> Option<Scalar>;
    fn numeric(n: Number) -> Self;
    fn window(&self) -> Option<&[Self]>;
    fn read<T>(&self, f: impl FnOnce(&[Self]) -> Result<T, Error>) -> Result<T, Error>;
    fn index(&self) -> Option<usize> {
        if let Scalar::I64(n) = self.scalar()? {
            n.try_into().ok()
        } else {
            None
        }
    }
}
macro_rules! array_access {
    () => {
        fn window(&self) -> Option<&[Self]> {
            if let Self::Array { values, .. } = self {
                Some(values)
            } else {
                None
            }
        }
        fn read<T>(&self, f: impl FnOnce(&[Self]) -> Result<T, Error>) -> Result<T, Error> {
            match self {
                Self::DynamicArray { storage, .. } => {
                    f(&storage.borrow_values().map_err(Error::Array)?)
                }
                Self::BorrowedFixed { values, .. } => f(values),
                _ => Err(Error::Invalid),
            }
        }
    };
}
impl Argument for crate::runtime::value::Value {
    array_access!();
    fn scalar(&self) -> Option<Scalar> {
        match self {
            Self::Number(Number::Integer(n, t)) => super::language::integer(*n, *t).ok(),
            Self::Number(Number::F32(n)) => Some(Scalar::F32(*n)),
            Self::Number(Number::F64(n)) => Some(Scalar::F64(*n)),
            _ => None,
        }
    }
    fn numeric(n: Number) -> Self {
        Self::Number(n)
    }
}
impl Argument for crate::vm::Value {
    array_access!();
    fn scalar(&self) -> Option<Scalar> {
        match self {
            Self::Integer(n, t) => super::language::integer(*n, *t).ok(),
            Self::F32(n) => Some(Scalar::F32(*n)),
            Self::F64(n) => Some(Scalar::F64(*n)),
            _ => None,
        }
    }
    fn numeric(n: Number) -> Self {
        match n {
            Number::Integer(n, t) => Self::Integer(n, t),
            Number::F32(n) => Self::F32(n),
            Number::F64(n) => Self::F64(n),
        }
    }
}

pub(crate) fn layout(types: &[TypeDefinition], id: TypeId) -> Option<(TypeId, TypeId)> {
    let outcome = types.get(id.0)?;
    let [status, value] = outcome.fields.as_slice() else {
        return None;
    };
    let (Type::Named(s), Type::Named(v)) = (&status.ty, &value.ty) else {
        return None;
    };
    let st = types.get(s.0)?;
    let vt = types.get(v.0)?;
    let tag = |t: &TypeDefinition| {
        t.fields
            .first()
            .is_some_and(|f| f.name == "$tag" && f.ty == Type::Integer(I::I64))
    };
    if status.name != "status"
        || value.name != "value"
        || outcome.variants.is_some()
        || st.fields.len() != 1
        || !tag(st)
        || !tag(vt)
        || vt.fields.len() != VALUES.len() + 1
        || !st.variants.as_ref()?.iter().eq(STATUS)
        || !vt
            .variants
            .as_ref()?
            .iter()
            .eq(std::iter::once("Void").chain(VALUES.iter().map(|(name, _)| *name)))
    {
        return None;
    }
    for (field, (name, zero)) in vt.fields[1..].iter().zip(VALUES) {
        let expected = match zero.kind() {
            N::Integer(i) => Type::Integer(i),
            N::F32 => Type::F32,
            N::F64 => Type::F64,
        };
        if field.name != format!("${name}$value") || field.ty != expected {
            return None;
        }
    }
    Some((*s, *v))
}

mod bytes;
pub(crate) use bytes::byte_layout;

fn status_code(failure: Option<Failure>) -> i128 {
    match failure {
        None => 0,
        Some(Failure::Unconfigured) => 1,
        Some(Failure::Unregistered) => 2,
        Some(Failure::PermissionDenied) => 3,
        Some(Failure::SignatureMismatch) => 4,
        Some(Failure::LoadFailed) => 5,
        Some(Failure::MissingSymbol) => 6,
        Some(Failure::InvalidResult) => 7,
        Some(Failure::CallFailed) => 8,
        Some(Failure::ReleaseFailed) => 9,
        _ => unreachable!("configuration errors precede execution"),
    }
}
fn range<V: Argument>(window: &V) -> Result<std::ops::Range<usize>, Error> {
    let [start, end] = window.window().ok_or(Error::Invalid)? else {
        return Err(Error::Invalid);
    };
    Ok(start.index().ok_or(Error::Invalid)?..end.index().ok_or(Error::Invalid)?)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute<V: Argument>(
    operation: super::Operation,
    heap: &mut crate::runtime::array_heap::ArrayHeap<V>,
    registry: Option<&mut Registry>,
    trace: Option<&mut crate::runtime::trace::Trace>,
    types: &[TypeDefinition],
    outcome: TypeId,
    args: &[V],
    site: crate::runtime::output::Origin,
) -> Result<V, Error> {
    let origin = Origin {
        node_id: site.node_id,
        span: site.span,
    };
    if operation == super::Operation::CallBytes {
        return bytes::execute(registry, trace, heap, types, outcome, args, origin);
    }
    let (status, value) = layout(types, outcome).ok_or(Error::Invalid)?;
    let [name, storage, window] = args else {
        return Err(Error::Invalid);
    };
    let name = name.text().ok_or(Error::Invalid)?.borrow_text();
    let range = range(window)?;
    // Allocate the complete result before native code can have side effects.
    let index = |n: usize| V::integer(n as i128, I::I64);
    let mut fields = Vec::with_capacity(VALUES.len() + 1);
    fields.push(index(0));
    fields.extend(VALUES.map(|(_, zero)| V::numeric(super::language::number(zero))));
    let mut result = V::aggregate(
        outcome,
        vec![
            V::aggregate(status, vec![index(0)]),
            V::aggregate(value, fields),
        ],
    );
    let (count, scalars) = storage.read(|all| {
        let values = all.get(range).ok_or(Error::Invalid)?;
        if values.len() > super::MAX_PARAMETERS {
            return Ok((values.len(), None));
        }
        let mut scalars = Vec::with_capacity(values.len());
        for arg in values {
            let fields = arg.fields(value).ok_or(Error::Invalid)?;
            let tag = fields
                .first()
                .and_then(Argument::index)
                .ok_or(Error::Invalid)?;
            if tag == 0 {
                return Ok((values.len(), None));
            }
            let n = fields
                .get(tag)
                .and_then(Argument::scalar)
                .ok_or(Error::Invalid)?;
            if VALUES
                .get(tag - 1)
                .is_none_or(|(_, zero)| zero.kind() != n.kind())
            {
                return Err(Error::Invalid);
            }
            scalars.push(n);
        }
        Ok((values.len(), Some(scalars)))
    })?;
    let response = super::language::dispatch(
        registry,
        trace,
        &name,
        None,
        scalars.as_deref(),
        count,
        origin,
    );
    let (_, outer) = result.parts();
    if let Ok(Some(n)) = response {
        let tag = 1 + VALUES
            .iter()
            .position(|(_, zero)| n.kind() == zero.kind())
            .ok_or(Error::Invalid)?;
        let (_, fields) = outer[1].parts();
        fields[0] = index(tag);
        fields[tag] = V::numeric(super::language::number(n));
    }
    outer[0].parts().1[0] = V::integer(status_code(response.err()), I::I64);
    Ok(result)
}
