//! Named TCP clients for an execution. Reading a report never touches a socket.
use super::output::Origin;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    num::NonZeroU32,
    time::{Duration, Instant},
};

#[cfg(feature = "tcp-c-abi")]
mod abi;
pub(crate) mod language;
pub mod wasm;
pub(crate) const MAX_NAME_BYTES: usize = 256;
pub(crate) const READ_CHUNK: usize = 8192;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub name: String,
    pub address: SocketAddr,
    pub timeout_ms: NonZeroU32,
    /// None denies the operation. Some(0) permits only an empty transfer.
    pub send_bytes: Option<u32>,
    pub receive_bytes: Option<u32>,
}

struct Target {
    endpoint: Endpoint,
    id: usize,
    stream: Option<TcpStream>,
    eof: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Connect,
    Send,
    Receive,
    ReceiveExact,
    Disconnect,
}

impl Operation {
    pub(crate) fn code(self) -> u64 {
        match self {
            Self::Connect => 1,
            Self::Send => 2,
            Self::Receive => 3,
            Self::ReceiveExact => 4,
            Self::Disconnect => 5,
        }
    }
    fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            1 => Self::Connect,
            2 => Self::Send,
            3 => Self::Receive,
            4 => Self::ReceiveExact,
            5 => Self::Disconnect,
            _ => return None,
        })
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::Send => "send",
            Self::Receive => "receive",
            Self::ReceiveExact => "receive_exact",
            Self::Disconnect => "disconnect",
        }
    }

    pub(crate) fn from_intrinsic(name: &str) -> Option<Self> {
        match name {
            "$tcp_connect" => Some(Self::Connect),
            "$tcp_send" => Some(Self::Send),
            "$tcp_receive" => Some(Self::Receive),
            "$tcp_receive_exact" => Some(Self::ReceiveExact),
            "$tcp_disconnect" => Some(Self::Disconnect),
            _ => None,
        }
    }
}

pub enum Request<'a> {
    Connect,
    Send(&'a [u8]),
    Receive(u64),
    ReceiveExact(u64),
    Disconnect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Unregistered,
    AlreadyConnected,
    NotConnected,
    PermissionDenied,
    ByteLimit,
    AllocationFailed,
    ConnectionRefused,
    TimedOut,
    Transport,
    NoProgress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Zero-based position in the host's registration list.
    pub endpoint: Option<usize>,
    pub operation: Operation,
    pub origin: Origin,
    pub requested: u64,
    pub transferred: u64,
    pub eof: bool,
    pub failure: Option<Failure>,
}

pub struct Outcome {
    pub report: Report,
    /// Confirmed prefix, including on timeout or failure after a partial receive.
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct Network {
    targets: BTreeMap<String, Target>,
    last: Option<Report>,
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME_BYTES && !name.chars().any(char::is_control)
}

impl Network {
    pub const MAX_CONFIG_BYTES: usize = 65536;

    pub fn from_config(bytes: &[u8]) -> Result<Self, &'static str> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Config {
            schema: String,
            endpoints: Vec<Endpoint>,
        }
        if bytes.len() > Self::MAX_CONFIG_BYTES {
            return Err("TCP configuration exceeds 65536 bytes");
        }
        let config: Config =
            serde_json::from_slice(bytes).map_err(|_| "invalid TCP configuration")?;
        if config.schema != "cerune-tcp-config-v1" {
            return Err("unsupported TCP configuration version");
        }
        Self::new(config.endpoints)
    }

    pub fn load_config(path: &std::path::Path) -> Result<Self, String> {
        let file =
            std::fs::File::open(path).map_err(|_| "tcp-config-v1: cannot open configuration")?;
        let mut bytes = Vec::new();
        file.take(Self::MAX_CONFIG_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "tcp-config-v1: cannot read configuration")?;
        Self::from_config(&bytes).map_err(|e| format!("tcp-config-v1: {e}"))
    }

    /// Validating registrations performs no socket I/O.
    pub fn new(endpoints: Vec<Endpoint>) -> Result<Self, &'static str> {
        let mut net = Self::default();
        for (id, endpoint) in endpoints.into_iter().enumerate() {
            if !valid_name(&endpoint.name) {
                return Err("invalid TCP endpoint name");
            }
            if endpoint.address.port() == 0 {
                return Err("TCP endpoint requires a nonzero port");
            }
            let name = endpoint.name.clone();
            if net
                .targets
                .insert(
                    name,
                    Target {
                        endpoint,
                        id,
                        stream: None,
                        eof: false,
                    },
                )
                .is_some()
            {
                return Err("duplicate TCP endpoint name");
            }
        }
        Ok(net)
    }

    /// Keep the operator registrations requested by this application.
    pub fn restrict_names(mut self, names: &std::collections::BTreeSet<String>) -> Self {
        self.targets.retain(|name, _| names.contains(name));
        self
    }

    fn result_capacity(&self, name: &str, operation: Operation, count: u64) -> usize {
        match operation {
            Operation::Receive | Operation::ReceiveExact => self
                .targets
                .get(name)
                .and_then(|t| t.receive_capacity(operation, count).ok())
                .unwrap_or(0),
            _ => 0,
        }
    }

    pub fn last_report(&self) -> Option<&Report> {
        self.last.as_ref()
    }

    pub fn execute(&mut self, name: &str, request: Request<'_>, origin: Origin) -> Outcome {
        let (operation, requested) = match request {
            Request::Connect => (Operation::Connect, 0),
            Request::Disconnect => (Operation::Disconnect, 0),
            Request::Send(bytes) => (Operation::Send, bytes.len() as u64),
            Request::Receive(count) => (Operation::Receive, count),
            Request::ReceiveExact(count) => (Operation::ReceiveExact, count),
        };
        self.perform(name, operation, requested, origin, |target, out| {
            target.execute(request, out)
        })
    }

    fn perform(
        &mut self,
        name: &str,
        operation: Operation,
        requested: u64,
        origin: Origin,
        action: impl FnOnce(&mut Target, &mut Outcome) -> Result<(), Failure>,
    ) -> Outcome {
        let target = self.targets.get_mut(name);
        let mut out = Outcome {
            report: Report {
                endpoint: target.as_ref().map(|t| t.id),
                operation,
                origin,
                requested,
                transferred: 0,
                eof: false,
                failure: None,
            },
            bytes: Vec::new(),
        };
        out.report.failure = target
            .ok_or(Failure::Unregistered)
            .and_then(|target| action(target, &mut out))
            .err();
        self.last = Some(out.report);
        out
    }
}

impl Target {
    fn check_send(&self, count: u64) -> Result<(), Failure> {
        check_limit(count, self.endpoint.send_bytes)?;
        self.stream.as_ref().ok_or(Failure::NotConnected)?;
        Ok(())
    }
    fn receive_capacity(&self, operation: Operation, count: u64) -> Result<usize, Failure> {
        check_limit(count, self.endpoint.receive_bytes)?;
        self.stream.as_ref().ok_or(Failure::NotConnected)?;
        if self.eof {
            return Ok(0);
        }
        let count = usize::try_from(count).map_err(|_| Failure::ByteLimit)?;
        Ok(if operation == Operation::Receive {
            count.min(READ_CHUNK)
        } else {
            count
        })
    }
    fn execute(&mut self, request: Request<'_>, out: &mut Outcome) -> Result<(), Failure> {
        let timeout = Duration::from_millis(self.endpoint.timeout_ms.get().into());
        match request {
            Request::Connect => {
                if self.stream.is_some() {
                    return Err(Failure::AlreadyConnected);
                }
                self.stream = Some(
                    TcpStream::connect_timeout(&self.endpoint.address, timeout)
                        .map_err(classify)?,
                );
                self.eof = false;
            }
            Request::Disconnect => {
                drop(self.stream.take().ok_or(Failure::NotConnected)?);
                self.eof = false;
            }
            Request::Send(bytes) => {
                self.check_send(out.report.requested)?;
                let stream = self.stream.as_mut().ok_or(Failure::NotConnected)?;
                transfer(&mut out.report, timeout, |offset, remaining_time| {
                    stream.set_write_timeout(Some(remaining_time))?;
                    stream.write(&bytes[offset..])
                })?;
            }
            Request::Receive(count) | Request::ReceiveExact(count) => {
                let capacity = self.receive_capacity(out.report.operation, count)?;
                let stream = self.stream.as_mut().ok_or(Failure::NotConnected)?;
                if self.eof {
                    out.report.eof = true;
                    return Ok(());
                }
                let count = usize::try_from(count).map_err(|_| Failure::ByteLimit)?;
                let mut buf = [0; READ_CHUNK];
                out.bytes
                    .try_reserve_exact(capacity)
                    .map_err(|_| Failure::AllocationFailed)?;
                transfer(&mut out.report, timeout, |offset, remaining_time| {
                    stream.set_read_timeout(Some(remaining_time))?;
                    let wanted = buf.len().min(count - offset);
                    let n = stream.read(&mut buf[..wanted])?;
                    out.bytes.extend_from_slice(&buf[..n]);
                    Ok(n)
                })?;
                self.eof = out.report.eof;
            }
        }
        Ok(())
    }
}

fn check_limit(count: u64, limit: Option<u32>) -> Result<(), Failure> {
    if count > u64::from(limit.ok_or(Failure::PermissionDenied)?) {
        return Err(Failure::ByteLimit);
    }
    Ok(())
}

fn classify(err: io::Error) -> Failure {
    match err.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Failure::TimedOut,
        io::ErrorKind::ConnectionRefused => Failure::ConnectionRefused,
        _ => Failure::Transport,
    }
}

fn transfer(
    report: &mut Report,
    timeout: Duration,
    mut step: impl FnMut(usize, Duration) -> io::Result<usize>,
) -> Result<(), Failure> {
    let start = Instant::now();
    while report.transferred < report.requested {
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(Failure::TimedOut);
        }
        match step(report.transferred as usize, remaining) {
            Ok(0)
                if matches!(
                    report.operation,
                    Operation::Receive | Operation::ReceiveExact
                ) =>
            {
                report.eof = true;
                break;
            }
            Ok(0) => return Err(Failure::NoProgress),
            Ok(n) => {
                report.transferred += n as u64;
                if report.operation == Operation::Receive {
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(classify(e)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
