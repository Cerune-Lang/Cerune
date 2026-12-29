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
#[cfg(feature = "tls")]
mod https;
pub(crate) mod language;
mod listener;
#[cfg(feature = "tls")]
mod tls;
pub mod wasm;
pub(crate) const MAX_NAME_BYTES: usize = 256;
pub(crate) const READ_CHUNK: usize = 8192;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub name: String,
    pub address: SocketAddr,
    pub timeout_ms: NonZeroU32,
    /// None denies the operation. Some(0) permits only an empty transfer.
    pub send_bytes: Option<u32>,
    pub receive_bytes: Option<u32>,
}

// Configuration serialization intentionally includes the destination. Debug
// output can appear in diagnostics and should only describe the limits.
impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("timeout_ms", &self.timeout_ms)
            .field("send_bytes", &self.send_bytes)
            .field("receive_bytes", &self.receive_bytes)
            .finish_non_exhaustive()
    }
}

enum Role {
    Client,
    #[cfg(feature = "tls")]
    Tls(tls::Client),
    #[cfg(feature = "tls")]
    Https(https::Client),
    Server(Option<TcpListener>),
}

struct Target {
    endpoint: Endpoint,
    id: usize,
    role: Role,
    stream: Option<TcpStream>,
    task: Option<super::task::Control>,
    leased: std::sync::Weak<()>,
    close_owner: Option<u64>,
    eof: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Connect,
    Send,
    Receive,
    ReceiveExact,
    Disconnect,
    Listen,
    Accept,
    CloseListener,
    ConnectTls,
    HttpsGet,
    Claim,
    Transfer,
    Close,
}

impl Operation {
    pub(crate) fn uses_lease(self) -> bool {
        self.returns_ticket() || self == Self::Close
    }
    pub(crate) fn returns_ticket(self) -> bool {
        matches!(self, Self::Claim | Self::Transfer)
    }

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
            Self::ConnectTls => 9,
            Self::HttpsGet => 10,
            Self::Claim => 11,
            Self::Transfer => 12,
            Self::Close => 13,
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
            9 => Self::ConnectTls,
            10 => Self::HttpsGet,
            11 => Self::Claim,
            12 => Self::Transfer,
            13 => Self::Close,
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
            Self::ConnectTls => "connect_tls",
            Self::HttpsGet => "https_get",
            Self::Claim => "claim",
            Self::Transfer => "transfer",
            Self::Close => "close",
        }
    }

    pub(crate) fn from_intrinsic(name: &str) -> Option<Self> {
        match name {
            "$tcp_connect" => Some(Self::Connect),
            "$tcp_connect_tls" => Some(Self::ConnectTls),
            "$https_get" => Some(Self::HttpsGet),
            "$tcp_send" => Some(Self::Send),
            "$tcp_receive" => Some(Self::Receive),
            "$tcp_receive_exact" => Some(Self::ReceiveExact),
            "$tcp_disconnect" => Some(Self::Disconnect),
            "$tcp_claim" => Some(Self::Claim),
            "$tcp_transfer" => Some(Self::Transfer),
            "$tcp_close" => Some(Self::Close),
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
    ConnectTls,
    HttpsGet(u64),
    Send(&'a [u8]),
    Receive(u64),
    ReceiveExact(u64),
    Disconnect,
    Claim,
    Transfer(u64),
    Close(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    TlsCertificate,
    TlsProtocol,
    TlsTruncated,
    HttpProtocol,
    HttpTruncated,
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
    /// The final HTTP status once the response header is valid.
    pub http_code: Option<u16>,
    /// Fresh close ticket issued by a successful claim or transfer.
    pub lease: Option<u64>,
    pub failure: Option<Failure>,
}

impl Report {
    // The second ABI scalar carries a count, HTTP code or ticket, according to the operation.
    fn result_count(self) -> u64 {
        if self.operation.returns_ticket() {
            self.lease.unwrap_or(0)
        } else if self.operation == Operation::HttpsGet {
            self.http_code.unwrap_or(0).into()
        } else {
            self.requested
        }
    }
    fn result_flag(self) -> bool {
        if self.operation == Operation::HttpsGet {
            self.failure.is_none()
        } else {
            self.eof
        }
    }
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
    last_lease: u64,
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
            #[cfg(not(feature = "tls"))]
            #[serde(rename = "cerune-tcp-config-v3")]
            NeedsTls(serde::de::IgnoredAny),
            #[cfg(feature = "tls")]
            #[serde(rename = "cerune-tcp-config-v3")]
            Secure {
                endpoints: Vec<Endpoint>,
                listeners: Vec<Endpoint>,
                #[serde(default)]
                tls: Vec<tls::Registration>,
                #[serde(default)]
                https: Vec<https::Registration>,
            },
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
            #[cfg(not(feature = "tls"))]
            Config::NeedsTls(_) => {
                Err("cerune-tcp-config-v3 requires a runtime built with --features tls")
            }
            #[cfg(feature = "tls")]
            Config::Secure {
                endpoints,
                listeners,
                tls,
                https,
            } => {
                let mut net = Self::with_listeners(endpoints, listeners)?;
                for registration in tls {
                    let (endpoint, role) = registration.prepare()?;
                    net.register(endpoint, role)?;
                }
                for registration in https {
                    let (endpoint, role) = registration.prepare()?;
                    net.register(endpoint, role)?;
                }
                Ok(net)
            }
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
        for (endpoint, role) in registrations {
            net.register(endpoint, role)?;
        }
        Ok(net)
    }
    fn register(&mut self, endpoint: Endpoint, role: Role) -> Result<(), &'static str> {
        let id = self.targets.len();
        if !valid_name(&endpoint.name) {
            return Err("invalid TCP endpoint name");
        }
        if endpoint.address.port() == 0 {
            return Err("TCP endpoint requires a nonzero port");
        }
        let name = endpoint.name.clone();
        if self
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
                    close_owner: None,
                    eof: false,
                },
            )
            .is_some()
        {
            return Err("duplicate TCP endpoint name");
        }
        Ok(())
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
            #[cfg(feature = "tls")]
            Role::Tls(_) | Role::Https(_) => clients.contains(name),
            Role::Server(_) => listeners.contains(name),
        });
        self
    }

    // A later error can involve an arbitrary computation on the received bytes.
    // Use the grants after project filtering, independent of tracing or the last call.
    pub(crate) fn can_receive(&self) -> bool {
        self.targets
            .values()
            .any(|t| t.endpoint.receive_bytes.is_some_and(|limit| limit > 0))
    }

    pub(crate) fn result_capacity(&self, name: &str, operation: Operation, count: u64) -> usize {
        match operation {
            #[cfg(feature = "tls")]
            Operation::HttpsGet => self
                .targets
                .get(name)
                .filter(|t| {
                    matches!(t.role, Role::Https(_))
                        && check_limit(count, t.endpoint.receive_bytes).is_ok()
                })
                .map_or(0, |_| count as usize),
            Operation::Receive | Operation::ReceiveExact => self
                .targets
                .get(name)
                // A worker owns this connection until collection. Reject before
                // consulting the TLS buffer or charging the caller for a read.
                .filter(|t| t.leased.upgrade().is_none())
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
            Request::ConnectTls => (Operation::ConnectTls, 0),
            Request::HttpsGet(count) => (Operation::HttpsGet, count),
            Request::Disconnect => (Operation::Disconnect, 0),
            Request::Claim => (Operation::Claim, 0),
            Request::Transfer(_) => (Operation::Transfer, 0),
            Request::Close(_) => (Operation::Close, 0),
            Request::Send(bytes) => (Operation::Send, bytes.len() as u64),
            Request::Receive(count) => (Operation::Receive, count),
            Request::ReceiveExact(count) => (Operation::ReceiveExact, count),
        };
        let next = self.last_lease.checked_add(1);
        let outcome = self.perform(name, operation, requested, origin, |target, out| {
            target.execute(request, out, next)
        });
        if let Some(id) = outcome.report.lease {
            self.last_lease = id;
        }
        outcome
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
                http_code: None,
                lease: None,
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
    fn check_connected(&self) -> Result<(), Failure> {
        #[cfg(feature = "tls")]
        if let Role::Tls(client) = &self.role {
            return client
                .connected()
                .then_some(())
                .ok_or(Failure::NotConnected);
        }
        self.stream
            .as_ref()
            .map(|_| ())
            .ok_or(Failure::NotConnected)
    }
    fn check_send(&self, count: u64) -> Result<(), Failure> {
        check_limit(count, self.endpoint.send_bytes)?;
        self.check_connected()?;
        Ok(())
    }
    fn receive_capacity(&self, operation: Operation, count: u64) -> Result<usize, Failure> {
        check_limit(count, self.endpoint.receive_bytes)?;
        self.check_connected()?;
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
    fn execute(
        &mut self,
        request: Request<'_>,
        out: &mut Outcome,
        next: Option<u64>,
    ) -> Result<(), Failure> {
        if self.leased.upgrade().is_some() {
            return Err(Failure::PermissionDenied);
        }
        let timeout = Duration::from_millis(self.endpoint.timeout_ms.get().into());
        #[cfg(feature = "tls")]
        if let Role::Https(client) = &self.role {
            let Request::HttpsGet(count) = request else {
                return Err(Failure::PermissionDenied);
            };
            check_limit(count, self.endpoint.receive_bytes)?;
            return client.get(
                self.endpoint.address,
                tls::Deadline::new(timeout, self.task.as_ref()),
                out,
            );
        }
        // TLS may discard its stream on a failed or cancelled operation.
        // Reopening a name always starts with an unclaimed connection.
        if self.close_owner.is_some() && self.check_connected().is_err() {
            self.close_owner = None;
        }
        let request = match request {
            Request::Claim | Request::Transfer(_) => {
                self.check_connected()?;
                let expected = match request {
                    Request::Transfer(id) => Some(id),
                    _ => None,
                };
                if self.close_owner != expected {
                    return Err(Failure::PermissionDenied);
                }
                let id = next.ok_or(Failure::AllocationFailed)?;
                self.close_owner = Some(id);
                out.report.lease = Some(id);
                return Ok(());
            }
            Request::Close(id) => {
                self.check_connected()?;
                if self.close_owner != Some(id) {
                    return Err(Failure::PermissionDenied);
                }
                self.close_owner = None;
                Request::Disconnect
            }
            Request::Disconnect if self.close_owner.is_some() => {
                return Err(Failure::PermissionDenied);
            }
            other => other,
        };
        #[cfg(feature = "tls")]
        if let Role::Tls(client) = &self.role {
            match request {
                Request::Send(_) => self.check_send(out.report.requested)?,
                Request::Receive(n) | Request::ReceiveExact(n) => {
                    let capacity = self.receive_capacity(out.report.operation, n)?;
                    if self.eof {
                        out.report.eof = true;
                        return Ok(());
                    }
                    out.bytes
                        .try_reserve_exact(capacity)
                        .map_err(|_| Failure::AllocationFailed)?;
                }
                Request::ConnectTls | Request::Disconnect => (),
                _ => return Err(Failure::PermissionDenied),
            }
            let time = tls::Deadline::new(timeout, self.task.as_ref());
            client.execute(self.endpoint.address, time, request, out)?;
            if !matches!(out.report.operation, Operation::Send) {
                self.eof = out.report.eof;
            }
            return Ok(());
        }
        match request {
            Request::ConnectTls
            | Request::HttpsGet(_)
            | Request::Claim
            | Request::Transfer(_)
            | Request::Close(_) => return Err(Failure::PermissionDenied),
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
