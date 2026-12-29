use super::{Failure, Network, Operation, Origin, Request};
use crate::{
    ir::{Type, TypeDefinition, TypeId},
    runtime::{
        array_heap::{ArrayError, ArrayHeap, io_values::Element},
        value::IoValue as Value,
    },
    types::IntegerType,
};

pub(crate) const STATUS: [&str; 11] = [
    "Ok",
    "Unregistered",
    "AlreadyConnected",
    "NotConnected",
    "PermissionDenied",
    "ByteLimit",
    "AllocationFailed",
    "ConnectionRefused",
    "TimedOut",
    "Transport",
    "NoProgress",
];

pub(crate) fn status(failure: Option<Failure>) -> &'static str {
    match failure {
        None => "Ok",
        Some(Failure::Unregistered) => "Unregistered",
        Some(Failure::AlreadyConnected) => "AlreadyConnected",
        Some(Failure::NotConnected) => "NotConnected",
        Some(Failure::PermissionDenied) => "PermissionDenied",
        Some(Failure::ByteLimit) => "ByteLimit",
        Some(Failure::AllocationFailed) => "AllocationFailed",
        Some(Failure::ConnectionRefused) => "ConnectionRefused",
        Some(Failure::TimedOut) => "TimedOut",
        Some(
            Failure::Transport
            | Failure::TlsCertificate
            | Failure::TlsProtocol
            | Failure::TlsTruncated
            | Failure::HttpProtocol
            | Failure::HttpTruncated,
        ) => "Transport",
        Some(Failure::NoProgress) => "NoProgress",
    }
}

pub(super) fn status_code(failure: Option<Failure>) -> usize {
    STATUS
        .iter()
        .position(|&s| s == status(failure))
        .expect("every TCP status has an ABI code")
}

#[derive(Debug)]
pub(crate) enum Error {
    Invalid,
    Array(ArrayError),
}
impl From<ArrayError> for Error {
    fn from(e: ArrayError) -> Self {
        Self::Array(e)
    }
}

pub(crate) fn layout(definitions: &[TypeDefinition], id: TypeId) -> Result<&TypeDefinition, Error> {
    layout_for(definitions, id, Operation::Send)
}
pub(crate) fn layout_for(
    definitions: &[TypeDefinition],
    id: TypeId,
    operation: Operation,
) -> Result<&TypeDefinition, Error> {
    let ty = definitions
        .get(id.0)
        .filter(|t| t.id == id && t.variants.is_none())
        .ok_or(Error::Invalid)?;
    let status = if operation.returns_ticket() {
        let [status, id] = ty.fields.as_slice() else {
            return Err(Error::Invalid);
        };
        if id.name != "id" || id.ty != Type::Integer(IntegerType::U64) {
            return Err(Error::Invalid);
        }
        status
    } else {
        let https = operation == Operation::HttpsGet;
        let [status, requested, transferred, eof, bytes] = ty.fields.as_slice() else {
            return Err(Error::Invalid);
        };
        if requested.name != if https { "code" } else { "requested" }
            || transferred.name != "transferred"
            || eof.name != if https { "complete" } else { "eof" }
            || bytes.name != "bytes"
            || requested.ty != Type::Integer(IntegerType::U64)
            || transferred.ty != requested.ty
            || eof.ty != Type::Bool
            || !matches!(&bytes.ty,Type::DynamicArray{element} if **element == Type::Integer(IntegerType::U8))
        {
            return Err(Error::Invalid);
        }
        status
    };
    let Type::Named(tag) = status.ty else {
        return Err(Error::Invalid);
    };
    if status.name != "status" {
        return Err(Error::Invalid);
    }
    let t = definitions
        .get(tag.0)
        .filter(|t| t.id == tag)
        .ok_or(Error::Invalid)?;
    let variants = t.variants.as_ref().ok_or(Error::Invalid)?;
    if variants.len() != STATUS.len()
        || !STATUS.iter().all(|s| variants.iter().any(|v| v == s))
        || !matches!(t.fields.as_slice(),[f] if f.name=="$tag" && f.ty==Type::Integer(IntegerType::I64))
    {
        return Err(Error::Invalid);
    }
    Ok(t)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute<V: Value>(
    network: Option<&mut Network>,
    trace: Option<&mut crate::runtime::trace::Trace>,
    definitions: &[TypeDefinition],
    outcome_type: TypeId,
    operation: Operation,
    args: &[V],
    heap: &mut ArrayHeap<V>,
    origin: Origin,
) -> Result<V, Error> {
    let tag = layout_for(definitions, outcome_type, operation)?;
    let (name, rest) = args.split_first().ok_or(Error::Invalid)?;
    let name = name.text().ok_or(Error::Invalid)?.borrow_text();
    let mut missing = Network::default();
    let network = network.unwrap_or(&mut missing);
    let mut payload = Vec::new();
    let request = match (operation, rest) {
        (Operation::Listen, []) => Request::Listen,
        (Operation::Accept, []) => Request::Accept,
        (Operation::CloseListener, []) => Request::CloseListener,
        (Operation::Connect, []) => Request::Connect,
        (Operation::ConnectTls, []) => Request::ConnectTls,
        (Operation::Disconnect, []) => Request::Disconnect,
        (Operation::Claim, []) => Request::Claim,
        (Operation::Transfer, [n]) => {
            Request::Transfer(n.unsigned(IntegerType::U64).ok_or(Error::Invalid)?)
        }
        (Operation::Close, [n]) => {
            Request::Close(n.unsigned(IntegerType::U64).ok_or(Error::Invalid)?)
        }
        (Operation::Send, [bytes]) => {
            let storage = bytes.array(Element::Byte).ok_or(Error::Invalid)?;
            let values = storage.borrow_values()?;
            payload
                .try_reserve_exact(values.len())
                .map_err(|_| ArrayError::AllocationFailed)?;
            for v in values.iter() {
                payload.push(v.unsigned(IntegerType::U8).ok_or(Error::Invalid)? as u8);
            }
            Request::Send(&payload)
        }
        (Operation::HttpsGet, [n]) => {
            Request::HttpsGet(n.unsigned(IntegerType::U64).ok_or(Error::Invalid)?)
        }
        (Operation::Receive, [n]) => {
            Request::Receive(n.unsigned(IntegerType::U64).ok_or(Error::Invalid)?)
        }
        (Operation::ReceiveExact, [n]) => {
            Request::ReceiveExact(n.unsigned(IntegerType::U64).ok_or(Error::Invalid)?)
        }
        _ => return Err(Error::Invalid),
    };
    // Reserve the language result before the first byte can leave or enter the socket.
    // A rejected read returns an empty array even if its requested count is huge.
    let capacity = match &request {
        Request::Receive(n) | Request::ReceiveExact(n) | Request::HttpsGet(n) => {
            network.result_capacity(&name, operation, *n)
        }
        _ => 0,
    };
    let mut fields = Vec::new();
    fields
        .try_reserve_exact(if operation.returns_ticket() { 2 } else { 5 })
        .map_err(|_| ArrayError::AllocationFailed)?;
    let mut tag_fields = Vec::new();
    tag_fields
        .try_reserve_exact(1)
        .map_err(|_| ArrayError::AllocationFailed)?;
    let array = heap.reserve(None, capacity as u64, 8)?;
    let result = network.execute(&name, request, origin);
    let r = result.report;
    if network.include_in_trace
        && let Some(trace) = trace
    {
        trace.record(crate::runtime::trace::Event::Tcp(r));
    }
    finish(heap, array, result, tag, outcome_type, fields, tag_fields)
}

pub(crate) fn finish<V: Value>(
    heap: &mut ArrayHeap<V>,
    array: crate::runtime::array_heap::ArrayValue<V>,
    result: super::Outcome,
    tag: &TypeDefinition,
    outcome_type: TypeId,
    mut fields: Vec<V>,
    mut tag_fields: Vec<V>,
) -> Result<V, Error> {
    let r = result.report;
    heap.finish_byte_array(&array, &result.bytes, V::byte);
    let number = tag
        .variants
        .as_ref()
        .unwrap()
        .iter()
        .position(|s| s == status(r.failure))
        .expect("validated TCP status");
    tag_fields.push(V::integer(number as i128, IntegerType::I64));
    fields.extend([
        V::aggregate(tag.id, tag_fields),
        V::integer(r.result_count().into(), IntegerType::U64),
    ]);
    if !r.operation.returns_ticket() {
        fields.extend([
            V::integer(r.transferred.into(), IntegerType::U64),
            V::boolean(r.result_flag()),
            V::byte_array(array),
        ]);
    }
    Ok(V::aggregate(outcome_type, fields))
}
