//! Named TCP clients for an execution. Reading a report never touches a socket.
use super::output::Origin;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    num::NonZeroU32,
    time::{Duration, Instant},
};

#[cfg(feature = "tcp-c-abi")]
mod abi;
pub(crate) mod language;
mod listener;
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

enum Role {
    Client,
    Server(Option<TcpListener>),
}

struct Target {
    endpoint: Endpoint,
    id: usize,
    role: Role,
    stream: Option<TcpStream>,
    task: Option<super::task::Control>,
    leased: std::sync::Weak<()>,
    eof: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Connect,
    Send,
    Receive,
    ReceiveExact,
    Disconnect,
    Listen,
    Accept,
    CloseListener,
}

impl Operation {
    pub(crate) fn code(self) -> u64 {
        match self {
            Self::Connect => 1,
            Self::Send => 2,
            Self::Receive => 3,
            Self::ReceiveExact => 4,
            Self::Disconnect => 5,
            Self::Listen => 6,
            Self::Accept => 7,
            Self::CloseListener => 8,
        }
    }
    fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            1 => Self::Connect,
            2 => Self::Send,
            3 => Self::Receive,
            4 => Self::ReceiveExact,
            5 => Self::Disconnect,
            6 => Self::Listen,
            7 => Self::Accept,
            8 => Self::CloseListener,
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
            Self::Listen => "listen",
            Self::Accept => "accept",
            Self::CloseListener => "close_listener",
        }
    }

    pub(crate) fn from_intrinsic(name: &str) -> Option<Self> {
        match name {
            "$tcp_connect" => Some(Self::Connect),
            "$tcp_send" => Some(Self::Send),
            "$tcp_receive" => Some(Self::Receive),
            "$tcp_receive_exact" => Some(Self::ReceiveExact),
            "$tcp_disconnect" => Some(Self::Disconnect),
            "$tcp_listen" => Some(Self::Listen),
            "$tcp_accept" => Some(Self::Accept),
            "$tcp_close_listener" => Some(Self::CloseListener),
            _ => None,
        }
    }
}

pub enum Request<'a> {
    Listen,
    Accept,
    CloseListener,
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
    include_in_trace: bool,
    last: Option<Report>,
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME_BYTES && !name.chars().any(char::is_control)
}

impl Network {
    pub const MAX_CONFIG_BYTES: usize = 65536;

    pub fn from_config(bytes: &[u8]) -> Result<Self, &'static str> {
        #[derive(Deserialize)]
        #[serde(tag = "schema", deny_unknown_fields)]
        enum Config {
            #[serde(rename = "cerune-tcp-config-v1")]
            Client { endpoints: Vec<Endpoint> },
            #[serde(rename = "cerune-tcp-config-v2")]
            WithListeners {
                endpoints: Vec<Endpoint>,
                listeners: Vec<Endpoint>,
            },
        }
        if bytes.len() > Self::MAX_CONFIG_BYTES {
            return Err("TCP configuration exceeds 65536 bytes");
        }
        let config: Config =
            serde_json::from_slice(bytes).map_err(|_| "invalid TCP configuration")?;
        match config {
            Config::Client { endpoints } => Self::new(endpoints),
            Config::WithListeners {
                endpoints,
                listeners,
            } => Self::with_listeners(endpoints, listeners),
        }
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
        Self::with_listeners(endpoints, Vec::new())
    }

    pub fn with_listeners(
        endpoints: Vec<Endpoint>,
        listeners: Vec<Endpoint>,
    ) -> Result<Self, &'static str> {
        let mut net = Self::default();
        let registrations = endpoints
            .into_iter()
            .map(|e| (e, Role::Client))
            .chain(listeners.into_iter().map(|e| (e, Role::Server(None))));
        for (id, (endpoint, role)) in registrations.enumerate() {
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
                        role,
                        stream: None,
                        task: None,
                        leased: std::sync::Weak::new(),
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
    pub fn restrict_names(self, names: &std::collections::BTreeSet<String>) -> Self {
        self.restrict_roles(names, &Default::default())
    }

    pub fn restrict_roles(
        mut self,
        clients: &std::collections::BTreeSet<String>,
        listeners: &std::collections::BTreeSet<String>,
    ) -> Self {
        self.targets.retain(|name, target| match target.role {
            Role::Client => clients.contains(name),
            Role::Server(_) => listeners.contains(name),
        });
        self
    }

    pub(crate) fn result_capacity(&self, name: &str, operation: Operation, count: u64) -> usize {
        match operation {
            Operation::Receive | Operation::ReceiveExact => self
                .targets
                .get(name)
                .and_then(|t| t.receive_capacity(operation, count).ok())
                .unwrap_or(0),
            _ => 0,
        }
    }

    /// Include completed socket operations in the executor's bounded event log.
    pub fn set_trace_enabled(&mut self, enabled: bool) {
        self.include_in_trace = enabled;
    }

    pub fn last_report(&self) -> Option<&Report> {
        self.last.as_ref()
    }

    pub fn execute(&mut self, name: &str, request: Request<'_>, origin: Origin) -> Outcome {
        let (operation, requested) = match request {
            Request::Listen => (Operation::Listen, 0),
            Request::Accept => (Operation::Accept, 0),
            Request::CloseListener => (Operation::CloseListener, 0),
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
        if self.leased.upgrade().is_some() {
            return Err(Failure::PermissionDenied);
        }
        let timeout = Duration::from_millis(self.endpoint.timeout_ms.get().into());
        match request {
            Request::Listen => {
                let Role::Server(listener) = &mut self.role else {
                    return Err(Failure::PermissionDenied);
                };
                if listener.is_none() {
                    let socket = listener::bind(self.endpoint.address).map_err(classify)?;
                    socket.set_nonblocking(true).map_err(classify)?;
                    *listener = Some(socket);
                }
            }
            Request::Accept => {
                let Role::Server(listener) = &self.role else {
                    return Err(Failure::PermissionDenied);
                };
                let socket = listener.as_ref().ok_or(Failure::NotConnected)?;
                if self.stream.is_some() {
                    return Err(Failure::AlreadyConnected);
                }
                let deadline = Instant::now() + timeout;
                loop {
                    match socket.accept() {
                        Ok((stream, _)) => {
                            stream.set_nonblocking(false).map_err(classify)?;
                            self.stream = Some(stream);
                            self.eof = false;
                            break;
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            std::thread::sleep(
                                Duration::from_millis(2)
                                    .min(deadline.saturating_duration_since(Instant::now())),
                            );
                        }
                        Err(e) => return Err(classify(e)),
                    }
                    if Instant::now() >= deadline {
                        return Err(Failure::TimedOut);
                    }
                }
            }
            Request::CloseListener => {
                let Role::Server(listener) = &mut self.role else {
                    return Err(Failure::PermissionDenied);
                };
                drop(listener.take());
            }
            Request::Connect => {
                if !matches!(self.role, Role::Client) {
                    return Err(Failure::PermissionDenied);
                }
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
                transfer_controlled(
                    &mut out.report,
                    timeout,
                    self.task.as_ref(),
                    |offset, remaining_time| {
                        stream.set_write_timeout(Some(remaining_time))?;
                        stream.write(&bytes[offset..])
                    },
                )?;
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
                transfer_controlled(
                    &mut out.report,
                    timeout,
                    self.task.as_ref(),
                    |offset, remaining_time| {
                        stream.set_read_timeout(Some(remaining_time))?;
                        let wanted = buf.len().min(count - offset);
                        let n = stream.read(&mut buf[..wanted])?;
                        out.bytes.extend_from_slice(&buf[..n]);
                        Ok(n)
                    },
                )?;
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

#[cfg(test)]
fn transfer(
    report: &mut Report,
    timeout: Duration,
    step: impl FnMut(usize, Duration) -> io::Result<usize>,
) -> Result<(), Failure> {
    transfer_controlled(report, timeout, None, step)
}

fn transfer_controlled(
    report: &mut Report,
    timeout: Duration,
    control: Option<&super::task::Control>,
    mut step: impl FnMut(usize, Duration) -> io::Result<usize>,
) -> Result<(), Failure> {
    let start = Instant::now();
    while report.transferred < report.requested {
        let remaining = match control {
            Some(c) if c.cancelled() => break,
            Some(c) => c.remaining(timeout).min(super::task::SLICE),
            None => timeout.saturating_sub(start.elapsed()),
        };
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
            Err(e)
                if control.is_some()
                    && matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
            {
                continue;
            }
            Err(e) => return Err(classify(e)),
        }
    }
    Ok(())
}

pub(crate) mod task;
#[cfg(test)]
mod tests;
