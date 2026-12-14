//! Convert arguments on the executor thread. Only owned request bytes enter a worker.
use super::{Operation as Op, Origin, Report, Slot, State};
use crate::{
    ir::{Type, TypeDefinition, TypeId},
    runtime::{
        array_heap::{
            ArrayError, ArrayHeap, ArrayValue, byte_outputs::ReservedByteOutputs,
            io_values::Element,
        },
        net::{self, task::Data},
        process::{
            self,
            access::Connection,
            language_values::{PreparedOutcome, PreparedRequest},
        },
        trace::{Event, Trace},
        value::IoValue,
    },
    types::IntegerType,
};
pub(crate) use process::language_values::Error;
use std::{sync::Arc, time::Duration};
type Result<T> = std::result::Result<T, Error>;
const INVALID: Error = Error::InvalidValue;

pub(crate) struct Tasks<V> {
    process: Slot<process::Outcome>,
    tcp: Slot<net::Outcome>,
    outputs: Option<[ArrayValue<V>; 2]>,
    received: Option<(ArrayValue<V>, Arc<()>)>,
}
impl<V> Default for Tasks<V> {
    fn default() -> Self {
        // Even and odd tickets keep a TCP id from cancelling a child process.
        Self {
            process: Slot::default(),
            tcp: Slot { next: 1, job: None },
            outputs: None,
            received: None,
        }
    }
}
fn state_value<V: IoValue>(defs: &[TypeDefinition], ty: TypeId, state: State) -> Result<V> {
    let tag = defs
        .get(ty.0)
        .and_then(|d| d.variants.as_ref())
        .and_then(|vs| vs.iter().position(|s| s == state.name()))
        .ok_or(INVALID)?;
    Ok(V::aggregate(
        ty,
        vec![V::integer(tag as i128, IntegerType::I64)],
    ))
}
fn registration<V: IoValue>(defs: &[TypeDefinition], ty: TypeId, r: Report) -> Result<V> {
    let Type::Named(state) = defs
        .get(ty.0)
        .and_then(|d| d.fields.get(1))
        .ok_or(INVALID)?
        .ty
    else {
        return Err(INVALID);
    };
    Ok(V::aggregate(
        ty,
        vec![
            V::integer(r.ticket.into(), IntegerType::U64),
            state_value(defs, state, r.state)?,
        ],
    ))
}
impl Report {
    pub(super) fn new(op: Op, origin: Origin) -> Self {
        Report {
            operation: op,
            ticket: 0,
            origin,
            state: State::Unconfigured,
            timeout_ms: 0,
            sent: 0,
            received: 0,
            stderr: 0,
            timed_out: false,
            progress_known: None,
            discarded: false,
        }
    }
    fn process_result(&mut self, out: &process::Outcome) {
        self.progress_known = Some(out.report.progress_known);
        self.sent = out.report.stdin_accepted as u64;
        self.received = out.report.stdout_read as u64;
        self.stderr = out.report.stderr_read as u64;
        self.timed_out = out
            .report
            .failure
            .is_some_and(|f| f.code == process::Code::Timeout);
    }
    fn tcp_result(&mut self, out: &net::Outcome) {
        if out.report.operation == net::Operation::Send {
            self.sent = out.report.transferred
        } else {
            self.received = out.report.transferred
        }
        self.timed_out = out.report.failure == Some(net::Failure::TimedOut);
    }
    pub(super) fn identify(&mut self, slot: Option<(Origin, Duration)>) {
        if let Some((origin, timeout)) = slot {
            self.origin = origin;
            self.timeout_ms = timeout.as_millis().min(u128::from(u64::MAX)) as u64;
        }
    }
    fn submitted(&mut self, result: std::result::Result<u64, State>) {
        match result {
            Ok(id) => {
                self.ticket = id;
                self.state = State::Pending
            }
            Err(state) => self.state = state,
        }
    }
}
impl<V: IoValue> Tasks<V> {
    /// Signal both workers before joining either. Dropping a window can leave
    /// a ready result or an unfinished transfer, both with reserved VM storage.
    pub(crate) fn shutdown(
        &mut self,
        heap: &mut ArrayHeap<V>,
        network: Option<&mut net::Network>,
        mut trace: Option<&mut Trace>,
    ) {
        self.process.request_stop();
        self.tcp.request_stop();
        if let Some((mut r, result)) = self.process.drain(Op::ProcessTake) {
            if let Some(out) = result {
                r.process_result(&out);
            }
            if let Some(trace) = trace.as_deref_mut() {
                trace.record(Event::Task(r));
            }
        }
        if let Some(outputs) = self.outputs.take() {
            drop(ReservedByteOutputs::resume(heap, outputs));
        }
        if let Some((mut r, result)) = self.tcp.drain(Op::TcpTake)
            && let Some(network) = network
        {
            let tracing = network.task_trace_enabled();
            if let Some(out) = result {
                network.finish_task(out.report, r.state);
                r.tcp_result(&out);
                if tracing && let Some(t) = trace.as_deref_mut() {
                    t.record(Event::Tcp(out.report));
                }
            }
            if tracing && let Some(t) = trace {
                t.record(Event::Task(r));
            }
        }
        if let Some((array, _lease)) = self.received.take() {
            heap.discard_unpublished(&array);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn execute(
        &mut self,
        connection: Option<&Connection<'_, V>>,
        net: Option<&mut net::Network>,
        trace: Option<&mut Trace>,
        defs: &[TypeDefinition],
        ty: TypeId,
        op: Op,
        args: &[V],
        heap: &mut ArrayHeap<V>,
        origin: Origin,
    ) -> Result<V> {
        if args.len() != op.arity() {
            return Err(INVALID);
        }
        let tcp_trace = net
            .as_ref()
            .is_some_and(|network| network.task_trace_enabled());
        let mut trace = trace.filter(|_| match op {
            Op::TcpSend
            | Op::TcpReceive
            | Op::TcpExact
            | Op::TcpCancel
            | Op::TcpStatus
            | Op::TcpWait
            | Op::TcpTake => tcp_trace,
            _ => true,
        });
        let mut r = Report::new(op, origin);
        let result = match op {
            Op::ProcessStart => {
                if self.process.busy() {
                    r.state = State::Busy
                } else if let Some(c) = connection {
                    self.start_process(c, defs, &args[0], heap, &mut r)?;
                }
                registration(defs, ty, r)?
            }
            Op::TcpSend | Op::TcpReceive | Op::TcpExact => {
                if self.tcp.busy() {
                    r.state = State::Busy
                } else if let Some(network) = net {
                    self.start_tcp(network, args, heap, &mut r)?
                }
                registration(defs, ty, r)?
            }
            Op::ProcessCancel | Op::ProcessStatus | Op::ProcessWait => {
                let id = args[0].unsigned(IntegerType::U64).ok_or(INVALID)?;
                r.ticket = id;
                r.identify(self.process.origin(id));
                r.state = match op {
                    Op::ProcessCancel => self.process.cancel(id),
                    Op::ProcessWait => self.process.wait(id),
                    _ => self.process.state(id),
                };
                // A failed worker has no value to take. Reclaim the reservations now.
                if r.state == State::Unavailable {
                    let _ = self.process.take(id);
                    drop(ReservedByteOutputs::resume(
                        heap,
                        self.outputs.take().ok_or(INVALID)?,
                    ));
                }
                state_value(defs, ty, r.state)?
            }
            Op::TcpCancel | Op::TcpStatus | Op::TcpWait => {
                let id = args[0].unsigned(IntegerType::U64).ok_or(INVALID)?;
                r.ticket = id;
                r.identify(self.tcp.origin(id));
                r.state = match op {
                    Op::TcpCancel => self.tcp.cancel(id),
                    Op::TcpWait => self.tcp.wait(id),
                    _ => self.tcp.state(id),
                };
                if r.state == State::Unavailable {
                    let _ = self.tcp.take(id);
                    let (array, _lease) = self.received.take().ok_or(INVALID)?;
                    heap.discard_unpublished(&array);
                }
                state_value(defs, ty, r.state)?
            }
            Op::ProcessTake => {
                let id = args[0].unsigned(IntegerType::U64).ok_or(INVALID)?;
                r.ticket = id;
                r.identify(self.process.origin(id));
                let (state, out) = self.process.take(id).map_err(|_| INVALID)?;

                r.state = state;
                r.process_result(&out);
                let outputs =
                    ReservedByteOutputs::resume(heap, self.outputs.take().ok_or(INVALID)?);
                PreparedOutcome::with_outputs(defs, ty, outputs)?.finish(&out)?
            }
            Op::TcpTake => {
                let id = args[0].unsigned(IntegerType::U64).ok_or(INVALID)?;
                r.ticket = id;
                r.identify(self.tcp.origin(id));
                let (state, out) = self.tcp.take(id).map_err(|_| INVALID)?;
                r.state = state;
                r.tcp_result(&out);
                net.ok_or(INVALID)?.finish_task(out.report, state);
                if let Some(trace) = trace.as_deref_mut() {
                    trace.record(Event::Tcp(out.report));
                }
                let (array, _lease) = self.received.take().ok_or(INVALID)?;
                let tag = net::language::layout(defs, ty).map_err(|_| INVALID)?;
                net::language::finish(
                    heap,
                    array,
                    out,
                    tag,
                    ty,
                    Vec::with_capacity(5),
                    Vec::with_capacity(1),
                )
                .map_err(|_| INVALID)?
            }
        };
        if let Some(trace) = trace {
            trace.record(Event::Task(r));
        }
        Ok(result)
    }
    fn start_process(
        &mut self,
        c: &Connection<'_, V>,
        defs: &[TypeDefinition],
        arg: &V,
        heap: &mut ArrayHeap<V>,
        r: &mut Report,
    ) -> Result<()> {
        let Some(config) = c.access.registration() else {
            r.state = State::Unavailable;
            return Ok(());
        };
        let ty = defs
            .iter()
            .find(|d| arg.fields(d.id).is_some())
            .ok_or(INVALID)?
            .id;
        let request = PreparedRequest::new(defs, ty, arg)?;
        let (timeout, stdout, stderr) = request.with_request(|request| {
            if c.access.accepts(&request) {
                (request.timeout, request.stdout_limit, request.stderr_limit)
            } else {
                (request.timeout, 0, 0)
            }
        })?;
        let outputs = heap.reserve_byte_outputs(stdout as u64, stderr as u64)?;
        let (available, origin) = (c.available, r.origin);
        r.submitted(self.process.start(origin, timeout, move |control| {
            config.run_task(control, request, available, origin)
        }));
        if r.state == State::Pending {
            self.outputs = Some(outputs.suspend());
            r.identify(self.process.origin(r.ticket));
        }
        Ok(())
    }
    fn start_tcp(
        &mut self,
        net: &mut net::Network,
        args: &[V],
        heap: &mut ArrayHeap<V>,
        r: &mut Report,
    ) -> Result<()> {
        let name = args[0].text().ok_or(INVALID)?.borrow_text();
        let (data, capacity) = match r.operation {
            Op::TcpSend => {
                let values = args[1]
                    .array(Element::Byte)
                    .ok_or(INVALID)?
                    .borrow_values()?;
                let mut payload = Vec::new();
                payload
                    .try_reserve_exact(values.len())
                    .map_err(|_| ArrayError::AllocationFailed)?;
                for x in values.iter() {
                    payload.push(x.unsigned(IntegerType::U8).ok_or(INVALID)? as u8)
                }
                (Data::Send(payload), 0)
            }
            Op::TcpReceive | Op::TcpExact => {
                let count = args[1].unsigned(IntegerType::U64).ok_or(INVALID)?;
                let (data, op) = if r.operation == Op::TcpExact {
                    (Data::ReceiveExact(count), net::Operation::ReceiveExact)
                } else {
                    (Data::Receive(count), net::Operation::Receive)
                };
                (data, net.result_capacity(&name, op, count))
            }
            _ => return Err(INVALID),
        };
        let (transfer, timeout, lease) = match net.prepare_task(&name, data, r.origin) {
            Ok(t) => t,
            Err(error) => {
                r.state = error;
                return Ok(());
            }
        };
        let array = heap.reserve(None, capacity as u64, 8)?;
        r.submitted(self.tcp.start(r.origin, timeout, move |control| {
            Some(transfer.run(control))
        }));
        if r.state == State::Pending {
            r.identify(self.tcp.origin(r.ticket));
            self.received = Some((array, lease));
        } else {
            heap.discard_unpublished(&array)
        }
        Ok(())
    }
}
