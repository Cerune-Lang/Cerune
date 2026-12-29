//! Version 1 of the scalar TCP imports for WebAssembly modules with private memory.
use super::{Failure, Network, Operation, Origin, Outcome, Report, Request, language};
use crate::{
    ir::NodeId,
    source::{SourceId, Span},
};

type Result<T> = std::result::Result<T, &'static str>;

/// One Wasm instance owns one session and its registered sockets.
#[derive(Default)]
pub struct Session {
    network: Network,
    phase: Phase,
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Name {
        call: Call,
        length: usize,
        bytes: Vec<u8>,
    },
    Prepared {
        call: Call,
        name: String,
        send: Vec<u8>,
        refused: Option<Failure>,
        capacity: usize,
    },
    Finished(Outcome),
}
struct Call {
    operation: Operation,
    count: u64,
    origin: Origin,
}

impl Session {
    pub fn new(network: Network) -> Self {
        Self {
            network,
            phase: Phase::Idle,
        }
    }
    pub fn last_report(&self) -> Option<&Report> {
        self.network.last_report()
    }

    pub fn begin(
        &mut self,
        operation: i32,
        count: i64,
        name_len: i32,
        site: [i64; 4],
    ) -> Result<()> {
        if !matches!(self.phase, Phase::Idle) {
            return Err("TCP request already active");
        }
        let operation = Operation::from_code(operation as u64).ok_or("unknown TCP operation")?;
        if matches!(
            operation,
            Operation::Connect
                | Operation::ConnectTls
                | Operation::Disconnect
                | Operation::Claim
                | Operation::Listen
                | Operation::Accept
                | Operation::CloseListener
        ) && count != 0
        {
            return Err("unexpected TCP byte count");
        }
        let length = usize::try_from(name_len)
            .ok()
            .filter(|&n| n <= super::MAX_NAME_BYTES)
            .ok_or("invalid TCP name length")?;
        let [node, source, start, end] = site.map(usize::try_from);
        let start = start.map_err(|_| "invalid TCP span")?;
        let end = end.map_err(|_| "invalid TCP span")?;
        if start > end {
            return Err("invalid TCP span");
        }
        let origin = Origin {
            node_id: NodeId(node.map_err(|_| "invalid TCP node")?),
            span: Span::in_source(
                SourceId::from_index(source.map_err(|_| "invalid TCP source")?),
                start,
                end,
            ),
        };
        self.phase = Phase::Name {
            call: Call {
                operation,
                count: count as u64,
                origin,
            },
            length,
            bytes: Vec::with_capacity(length),
        };
        Ok(())
    }

    /// Each chunk carries its first byte in the low eight bits.
    pub fn chunk(&mut self, bits: i64, n: i32) -> Result<i32> {
        let n = usize::try_from(n)
            .ok()
            .filter(|n| (1..=8).contains(n))
            .ok_or("invalid TCP chunk size")?;
        let packed = bits.to_le_bytes();
        if packed[n..].iter().any(|&b| b != 0) {
            return Err("nonzero TCP chunk padding");
        }
        let (bytes, limit) = match &mut self.phase {
            Phase::Name { bytes, length, .. } => (bytes, *length),
            Phase::Prepared {
                call,
                send,
                refused: None,
                ..
            } if call.operation == Operation::Send => (
                send,
                usize::try_from(call.count).map_err(|_| "invalid TCP send size")?,
            ),
            _ => return Err("unexpected TCP chunk"),
        };
        if n > limit - bytes.len() {
            return Err("excess TCP bytes");
        }
        if bytes.try_reserve(n).is_err() {
            return Ok(1);
        }
        bytes.extend_from_slice(&packed[..n]);
        Ok(0)
    }

    /// Returns the required receive capacity and whether to copy the send payload.
    pub fn prepare(&mut self) -> Result<(i64, i32)> {
        let (call, length, bytes) = match std::mem::take(&mut self.phase) {
            Phase::Name {
                call,
                length,
                bytes,
            } => (call, length, bytes),
            other => {
                self.phase = other;
                return Err("unexpected TCP prepare");
            }
        };
        if bytes.len() != length {
            return Err("incomplete TCP name");
        }
        let name = String::from_utf8(bytes).map_err(|_| "invalid TCP name encoding")?;
        let capacity = self
            .network
            .result_capacity(&name, call.operation, call.count);
        let refused = if call.operation == Operation::Send {
            self.network
                .targets
                .get(&name)
                .ok_or(Failure::Unregistered)
                .and_then(|t| t.check_send(call.count))
                .err()
        } else {
            None
        };
        let copy = call.operation == Operation::Send && refused.is_none();
        self.phase = Phase::Prepared {
            call,
            name,
            send: Vec::new(),
            refused,
            capacity,
        };
        Ok((capacity as i64, i32::from(copy)))
    }

    /// Only this call connects, transfers bytes or disconnects.
    pub fn execute(&mut self, reserved: i64) -> Result<(i32, i64, i32)> {
        let (call, name, send, refused, capacity) = match std::mem::take(&mut self.phase) {
            Phase::Prepared {
                call,
                name,
                send,
                refused,
                capacity,
            } => (call, name, send, refused, capacity),
            other => {
                self.phase = other;
                return Err("unexpected TCP execute");
            }
        };
        if reserved != capacity as i64 {
            return Err("TCP reservation mismatch");
        }
        let out = if let Some(failure) = refused {
            self.network
                .perform(&name, call.operation, call.count, call.origin, |_, _| {
                    Err(failure)
                })
        } else {
            let request = match call.operation {
                Operation::Send if send.len() as u64 == call.count => Request::Send(&send),
                Operation::Send => return Err("incomplete TCP payload"),
                Operation::Listen => Request::Listen,
                Operation::Accept => Request::Accept,
                Operation::CloseListener => Request::CloseListener,
                Operation::Connect => Request::Connect,
                Operation::ConnectTls => Request::ConnectTls,
                Operation::HttpsGet => Request::HttpsGet(call.count),
                Operation::Disconnect => Request::Disconnect,
                Operation::Claim => Request::Claim,
                Operation::Transfer => Request::Transfer(call.count),
                Operation::Close => Request::Close(call.count),
                Operation::Receive => Request::Receive(call.count),
                Operation::ReceiveExact => Request::ReceiveExact(call.count),
            };
            self.network.execute(&name, request, call.origin)
        };
        let r = out.report;
        self.phase = Phase::Finished(out);
        Ok((
            language::status_code(r.failure) as i32,
            if r.operation.returns_ticket() {
                r.result_count()
            } else {
                r.transferred
            } as i64,
            i32::from(r.result_flag()),
        ))
    }
    pub fn https_code(&self) -> Result<i32> {
        match &self.phase {
            Phase::Finished(out) if out.report.operation == Operation::HttpsGet => {
                Ok(out.report.http_code.unwrap_or(0).into())
            }
            _ => Err("HTTPS result unavailable"),
        }
    }
    pub fn copy(&self, offset: i64, count: i32) -> Result<i64> {
        let Phase::Finished(out) = &self.phase else {
            return Err("TCP result unavailable");
        };
        let start = usize::try_from(offset).map_err(|_| "invalid TCP result offset")?;
        let n = usize::try_from(count)
            .ok()
            .filter(|n| (1..=8).contains(n))
            .ok_or("invalid TCP result count")?;
        let bytes = out
            .bytes
            .get(start..)
            .and_then(|s| s.get(..n))
            .ok_or("TCP result range exceeded")?;
        let mut bits = [0; 8];
        bits[..n].copy_from_slice(bytes);
        Ok(i64::from_le_bytes(bits))
    }
    pub fn release(&mut self) -> Result<()> {
        if !matches!(self.phase, Phase::Finished(_)) {
            return Err("TCP result unavailable");
        }
        self.phase = Phase::Idle;
        Ok(())
    }
}
