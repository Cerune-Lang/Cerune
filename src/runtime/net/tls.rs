//! A registration owns one authenticated stream. Workers borrow that stream
//! through the same lease as TCP. Cloning only a socket would lose buffered
//! plaintext and the TLS record sequence.
use super::{Endpoint, Failure, Outcome, READ_CHUNK, Request, classify};
use crate::runtime::task::{Control, SLICE};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore,
    pki_types::{CertificateDer, ServerName, pem::PemObject},
};
use serde::Deserialize;
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    num::NonZeroU32,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registration {
    name: String,
    address: SocketAddr,
    timeout_ms: NonZeroU32,
    send_bytes: Option<u32>,
    receive_bytes: Option<u32>,
    server_name: String,
    ca_pem: Option<String>,
}

impl Registration {
    pub(super) fn prepare(self) -> Result<(Endpoint, super::Role), &'static str> {
        let peer = Peer::new(self.server_name, self.ca_pem.as_deref())?;
        let endpoint = Endpoint {
            name: self.name,
            address: self.address,
            timeout_ms: self.timeout_ms,
            send_bytes: self.send_bytes,
            receive_bytes: self.receive_bytes,
        };
        Ok((
            endpoint,
            super::Role::Tls(Client {
                peer,
                session: Arc::default(),
            }),
        ))
    }
}

#[derive(Clone)]
pub(super) struct Peer {
    name: ServerName<'static>,
    config: Arc<ClientConfig>,
}

impl Peer {
    pub(super) fn new(name: String, ca: Option<&str>) -> Result<Self, &'static str> {
        if !name.is_ascii() || name.ends_with('.') || name.contains('_') {
            return Err("invalid TLS server name");
        }
        let name = ServerName::try_from(name).map_err(|_| "invalid TLS server name")?;
        let mut roots = RootCertStore::empty();
        if let Some(pem) = ca {
            // A private CA replaces the public roots for this registration only.
            let pem = pem.trim();
            const INVALID: &str = "expected one TLS CA certificate";
            if !pem.starts_with("-----BEGIN CERTIFICATE-----")
                || !pem.ends_with("-----END CERTIFICATE-----")
                || pem.matches("-----BEGIN ").count() != 1
                || pem.matches("-----END ").count() != 1
            {
                return Err(INVALID);
            }
            let cert = CertificateDer::from_pem_slice(pem.as_bytes()).map_err(|_| INVALID)?;
            roots.add(cert).map_err(|_| INVALID)?;
        } else {
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        }
        let mut config = ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|_| "TLS protocol unavailable")?
        .with_root_certificates(roots)
        .with_no_client_auth();
        config.enable_early_data = false;
        config.resumption = rustls::client::Resumption::disabled();
        Ok(Self {
            name,
            config: Arc::new(config),
        })
    }

    pub(super) fn connect(
        &self,
        address: SocketAddr,
        time: &Deadline<'_>,
    ) -> Result<Stream, Failure> {
        let tls = ClientConnection::new(self.config.clone(), self.name.clone())
            .map_err(|_| Failure::TlsProtocol)?;
        let socket = TcpStream::connect_timeout(&address, time.remaining()?).map_err(classify)?;
        let mut stream = Stream { socket, tls };
        while stream.tls.is_handshaking() {
            stream.flush(time)?;
            if stream.tls.is_handshaking() {
                stream.read_record(time)?;
            }
        }
        stream.flush(time)?;
        time.remaining()?;
        Ok(stream)
    }
}

pub(super) struct Deadline<'a> {
    start: Instant,
    timeout: Duration,
    task: Option<&'a Control>,
}
impl<'a> Deadline<'a> {
    pub(super) fn new(timeout: Duration, task: Option<&'a Control>) -> Self {
        Self {
            start: Instant::now(),
            timeout,
            task,
        }
    }

    fn remaining(&self) -> Result<Duration, Failure> {
        let remaining = match self.task {
            Some(task) if task.cancelled() => return Err(Failure::Transport),
            Some(task) => task.remaining(self.timeout).min(SLICE),
            None => self.timeout.saturating_sub(self.start.elapsed()),
        };
        if remaining.is_zero() {
            Err(Failure::TimedOut)
        } else {
            Ok(remaining)
        }
    }

    fn io(&self, mut attempt: impl FnMut(Duration) -> io::Result<usize>) -> Result<usize, Failure> {
        loop {
            match attempt(self.remaining()?) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
                Err(e)
                    if self.task.is_some()
                        && matches!(
                            e.kind(),
                            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                        ) => {}
                Err(e) => return Err(classify(e)),
            }
        }
    }
}

pub(super) struct Stream {
    socket: TcpStream,
    tls: ClientConnection,
}
impl Stream {
    fn flush(&mut self, time: &Deadline<'_>) -> Result<(), Failure> {
        while self.tls.wants_write() {
            let n = time.io(|left| {
                self.socket.set_write_timeout(Some(left))?;
                self.tls.write_tls(&mut self.socket)
            })?;
            if n == 0 {
                return Err(Failure::NoProgress);
            }
        }
        Ok(())
    }

    fn read_record(&mut self, time: &Deadline<'_>) -> Result<(), Failure> {
        let n = time.io(|left| {
            self.socket.set_read_timeout(Some(left))?;
            self.tls.read_tls(&mut self.socket)
        })?;
        if n == 0 {
            return Err(Failure::TlsTruncated);
        }
        self.tls.process_new_packets().map_err(|e| match e {
            rustls::Error::InvalidCertificate(_) | rustls::Error::NoCertificatesPresented => {
                Failure::TlsCertificate
            }
            _ => Failure::TlsProtocol,
        })?;
        self.flush(time)
    }

    pub(super) fn read(&mut self, time: &Deadline<'_>, bytes: &mut [u8]) -> Result<usize, Failure> {
        loop {
            time.remaining()?;
            match self.tls.reader().read(bytes) {
                Ok(n) => return Ok(n), // For a nonempty buffer, zero requires close_notify.
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.read_record(time)?,
                Err(_) => return Err(Failure::TlsTruncated),
            }
        }
    }

    pub(super) fn send(
        &mut self,
        time: &Deadline<'_>,
        bytes: &[u8],
        sent: &mut u64,
    ) -> Result<(), Failure> {
        for block in bytes.chunks(READ_CHUNK) {
            time.remaining()?;
            self.tls.writer().write_all(block).map_err(classify)?;
            self.flush(time)?;
            *sent += block.len() as u64;
        }
        Ok(())
    }

    pub(super) fn close(mut self, time: &Deadline<'_>) -> Result<(), Failure> {
        self.tls.send_close_notify();
        self.flush(time)
    }
}

#[derive(Clone)]
pub(super) struct Client {
    peer: Peer,
    session: Arc<Mutex<Option<Stream>>>,
}
impl Client {
    pub(super) fn discard(&self) {
        // Collection joins the only worker before releasing its lease.
        self.session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
    }

    pub(super) fn connected(&self) -> bool {
        self.session
            .try_lock()
            .is_ok_and(|session| session.is_some())
    }

    pub(super) fn execute(
        &self,
        address: SocketAddr,
        time: Deadline<'_>,
        request: Request<'_>,
        out: &mut Outcome,
    ) -> Result<(), Failure> {
        let mut slot = self
            .session
            .try_lock()
            .map_err(|_| Failure::PermissionDenied)?;
        if matches!(request, Request::ConnectTls) {
            if slot.is_some() {
                return Err(Failure::AlreadyConnected);
            }
            *slot = Some(self.peer.connect(address, &time)?);
            return Ok(());
        }
        // Never resume after a failed or cancelled encrypted transfer. A partial
        // write may already have reached the peer and must not be retried.
        let mut stream = slot.take().ok_or(Failure::NotConnected)?;
        match request {
            Request::Disconnect => return stream.close(&time),
            Request::Send(bytes) => stream.send(&time, bytes, &mut out.report.transferred)?,
            Request::Receive(count) | Request::ReceiveExact(count) => {
                let mut buf = [0; READ_CHUNK];
                while out.report.transferred < count {
                    let wanted = (count - out.report.transferred).min(READ_CHUNK as u64) as usize;
                    let n = stream.read(&time, &mut buf[..wanted])?;
                    if n == 0 {
                        out.report.eof = true;
                        break;
                    }
                    out.bytes.extend_from_slice(&buf[..n]);
                    out.report.transferred += n as u64;
                    if matches!(request, Request::Receive(_)) {
                        break;
                    }
                }
            }
            _ => return Err(Failure::PermissionDenied),
        }
        *slot = Some(stream);
        Ok(())
    }
}

// Drive both orders explicitly. A zero-byte send takes and restores a TLS
// stream without handshaking or writing any bytes on the loopback socket.
#[test]
fn cancellation_between_transfer_and_publication_retires_the_session() {
    use super::{Network, Role, task::Data, tests::origin};
    use crate::runtime::task::{Slot, State};
    use std::{net::TcpListener, sync::mpsc};

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    for cancel_first in [false, true] {
        let peer = Peer::new("localhost".into(), None).unwrap();
        let socket = TcpStream::connect(address).unwrap();
        let (_server, _) = listener.accept().unwrap();
        let tls = ClientConnection::new(peer.config.clone(), peer.name.clone()).unwrap();
        let client = Client {
            peer,
            session: Arc::new(Mutex::new(Some(Stream { socket, tls }))),
        };
        let endpoint = Endpoint {
            name: "test".into(),
            address,
            timeout_ms: NonZeroU32::new(5000).unwrap(),
            send_bytes: Some(1),
            receive_bytes: None,
        };
        let mut net = Network::default();
        net.register(endpoint, Role::Tls(client.clone())).unwrap();
        let (work, timeout, lease) = net
            .prepare_task("test", Data::Send(vec![]), origin(1))
            .unwrap();
        let (done, completed) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let mut slot = Slot::default();
        let id = slot
            .start(origin(1), timeout, move |control| {
                let out = work.run(control);
                done.send(()).unwrap();
                wait.recv_timeout(timeout).ok()?;
                Some(out)
            })
            .unwrap();
        completed.recv_timeout(timeout).unwrap();
        assert!(client.connected());
        let expected = if cancel_first {
            assert_eq!(slot.cancel(id), State::Cancelling);
            State::Cancelled
        } else {
            State::Ready
        };
        release.send(()).unwrap();
        assert_eq!(slot.wait(id), expected);
        assert_eq!(slot.cancel(id), expected);
        let (state, out) = slot.take(id).unwrap();
        assert_eq!(state, expected);
        assert_eq!(out.report.failure, None);
        net.finish_task(out.report, state);
        drop(lease);
        assert_eq!(client.connected(), !cancel_first);
    }
}
