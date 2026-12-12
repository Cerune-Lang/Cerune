use super::{Argument, Error, STATUS};
use crate::{
    ir::{Type, TypeDefinition, TypeId},
    runtime::{
        array_heap::{ArrayError, ArrayHeap},
        ffi::{ByteReport, I, Origin, Owner, Registry},
        trace::{Event, Trace},
    },
};

pub(crate) fn byte_layout(types: &[TypeDefinition], id: TypeId) -> Option<(TypeId, TypeId)> {
    let ty = types.get(id.0)?;
    let [
        status,
        owner,
        called,
        code,
        processed,
        written,
        released,
        release_code,
        bytes,
    ] = ty.fields.as_slice()
    else {
        return None;
    };
    let (Type::Named(s), Type::Named(o)) = (&status.ty, &owner.ty) else {
        return None;
    };
    let check = |id: TypeId, names: &[&str]| {
        types.get(id.0).is_some_and(|d| {
            matches!(d.fields.as_slice(), [f] if f.ty==Type::Integer(I::I64) && f.name=="$tag")
                && d.variants
                    .as_ref()
                    .is_some_and(|v| v.iter().eq(names.iter().copied()))
        })
    };
    if ty.variants.is_some()
        || !ty.fields.iter().map(|f| f.name.as_str()).eq([
            "status",
            "owner",
            "called",
            "code",
            "processed",
            "written",
            "release_called",
            "release_code",
            "bytes",
        ])
        || !check(*s, &STATUS)
        || !check(*o, &["None", "Cerune", "C"])
        || called.ty != Type::Bool
        || code.ty != Type::Integer(I::I32)
        || processed.ty != Type::Integer(I::U64)
        || written.ty != processed.ty
        || released.ty != called.ty
        || release_code.ty != code.ty
        || !matches!(&bytes.ty,Type::DynamicArray {element} if **element==Type::Integer(I::U8))
    {
        return None;
    }
    Some((*s, *o))
}

pub(super) fn execute<V: Argument>(
    registry: Option<&mut Registry>,
    trace: Option<&mut Trace>,
    heap: &mut ArrayHeap<V>,
    types: &[TypeDefinition],
    outcome: TypeId,
    args: &[V],
    origin: Origin,
) -> Result<V, Error> {
    let (status, owner) = byte_layout(types, outcome).ok_or(Error::Invalid)?;
    let [target, backing, window, capacity] = args else {
        return Err(Error::Invalid);
    };
    let name = target.text().ok_or(Error::Invalid)?.borrow_text();
    let capacity = capacity.unsigned(I::U64).ok_or(Error::Invalid)?;
    let range = super::range(window)?;
    let input = backing.read(|all| {
        let values = all.get(range).ok_or(Error::Invalid)?;
        let mut input = Vec::new();
        input
            .try_reserve_exact(values.len())
            .map_err(|_| Error::Array(ArrayError::AllocationFailed))?;
        for value in values {
            input.push(value.unsigned(I::U8).ok_or(Error::Invalid)? as u8);
        }
        Ok(input)
    })?;
    // Reserve the entire Cerune result and the contiguous transfer area
    // before calling C. A failed reservation has no external side effect.
    let mut fields = Vec::with_capacity(9);
    fields.push(V::aggregate(status, vec![V::integer(0, I::I64)]));
    fields.push(V::aggregate(owner, vec![V::integer(0, I::I64)]));
    let array = heap.reserve(None, capacity, 8).map_err(Error::Array)?;
    let mut output = Vec::new();
    if output.try_reserve_exact(capacity as usize).is_err() {
        heap.discard_unpublished(&array);
        return Err(Error::Array(ArrayError::AllocationFailed));
    }
    output.resize(capacity as usize, 0);
    let pending = || ByteReport::pending(input.len() as u64, capacity, origin);
    #[cfg(any(unix, windows))]
    let r = registry.map_or_else(pending, |r| {
        r.call_bytes(&name, &input, &mut output, origin)
    });
    #[cfg(not(any(unix, windows)))]
    let r = {
        let _ = (registry, name);
        pending()
    };
    if let Some(trace) = trace {
        trace.record(Event::FfiBytes(r));
    }
    heap.finish_byte_array(&array, &output[..r.copied as usize], V::byte);
    fields[0].parts().1[0] = V::integer(super::status_code(r.outcome.err()), I::I64);
    fields[1].parts().1[0] = V::integer(
        match r.owner {
            None => 0,
            Some(Owner::Cerune) => 1,
            Some(Owner::C) => 2,
        },
        I::I64,
    );
    fields.extend([
        V::boolean(r.code.is_some()),
        V::integer(r.code.unwrap_or_default().into(), I::I32),
        V::integer(r.processed.into(), I::U64),
        V::integer(r.written.into(), I::U64),
        V::boolean(r.release_code.is_some()),
        V::integer(r.release_code.unwrap_or_default().into(), I::I32),
        V::byte_array(array),
    ]);
    Ok(V::aggregate(outcome, fields))
}
