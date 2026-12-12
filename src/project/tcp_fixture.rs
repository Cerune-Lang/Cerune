//! A fresh loopback peer for a declared project test exchange.
use cerune_lang::runtime::net::{Endpoint, Network};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BYTES: usize = 16 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TcpFixture {
    pub target: String,
    steps: Vec<Step>,
    send_limit: u32,
    receive_limit: u32,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    Send(Vec<u8>),
    Expect(Vec<u8>),
}

impl TcpFixture {
    pub fn validate(&self) -> Result<(), String> {
        if !cerune_lang::runtime::net::valid_name(&self.target) {
            return Err("invalid TCP fixture target name".into());
        }
        if self.steps.len() > 64 {
            return Err("TCP fixture allows up to 64 exchange steps".into());
        }
        let total: usize = self
            .steps
            .iter()
            .map(|step| match step {
                Step::Send(data) | Step::Expect(data) => data.len(),
            })
            .sum();
        if total > MAX_BYTES
            || self.send_limit as usize > MAX_BYTES
            || self.receive_limit as usize > MAX_BYTES
        {
            return Err("TCP fixture transfers are limited to 16384 bytes".into());
        }
        Ok(())
    }

    pub fn start(&self) -> Result<Peer, String> {
        self.validate()?;
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| peer_error("bind", e))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| peer_error("listener nonblocking", e))?;
        let address = listener
            .local_addr()
            .map_err(|e| peer_error("local address", e))?;
        let steps = self.steps.clone();
        let worker = thread::Builder::new()
            .spawn(move || {
                let deadline = Instant::now() + TIMEOUT;
                let mut stream = loop {
                    match listener.accept() {
                        Ok((socket, _)) => break socket,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
                        Err(e)
                            if e.kind() == io::ErrorKind::WouldBlock
                                && Instant::now() < deadline =>
                        {
                            thread::sleep(Duration::from_millis(2))
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            return Err("TCP fixture did not receive a connection".into());
                        }
                        Err(e) => return Err(peer_error("accept", e)),
                    }
                };
                exchange(&mut stream, &steps)
            })
            .map_err(|e| peer_error("spawn worker", e))?;
        Ok(Peer {
            address,
            worker: Some(worker),
        })
    }

    fn endpoint(&self, address: SocketAddr) -> Endpoint {
        Endpoint {
            name: self.target.clone(),
            address,
            timeout_ms: (TIMEOUT.as_millis() as u32).try_into().unwrap(),
            send_bytes: Some(self.send_limit),
            receive_bytes: Some(self.receive_limit),
        }
    }

    pub fn network(&self, peer: &Peer) -> Result<Network, String> {
        Network::new(vec![self.endpoint(peer.address)]).map_err(str::to_owned)
    }

    pub fn config(&self, peer: &Peer) -> serde_json::Value {
        serde_json::json!({"schema":"cerune-tcp-config-v1", "endpoints":[self.endpoint(peer.address)]})
    }
}

fn peer_error(operation: &str, e: io::Error) -> String {
    format!("TCP test peer ({operation}): {e}")
}

fn remaining(deadline: Instant) -> Result<Duration, String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("TCP test peer deadline reached".into());
    }
    Ok(remaining)
}

fn exchange(socket: &mut TcpStream, steps: &[Step]) -> Result<(), String> {
    socket
        .set_nonblocking(false)
        .map_err(|e| peer_error("stream blocking", e))?;
    let deadline = Instant::now() + TIMEOUT;
    let mut offset = 0;
    let mut chunk = [0; 1024];
    for step in steps {
        match step {
            Step::Send(data) => {
                socket
                    .set_write_timeout(Some(remaining(deadline)?))
                    .map_err(|e| peer_error("write timeout", e))?;
                socket.write_all(data).map_err(|e| peer_error("send", e))?;
            }
            Step::Expect(data) => {
                let mut rest = data.as_slice();
                while !rest.is_empty() {
                    socket
                        .set_read_timeout(Some(remaining(deadline)?))
                        .map_err(|e| peer_error("read timeout", e))?;
                    let wanted = chunk.len().min(rest.len());
                    let n = match socket.read(&mut chunk[..wanted]) {
                        Ok(n) => n,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(e) => return Err(peer_error("receive", e)),
                    };
                    if n == 0 {
                        return Err(format!("TCP peer reply ended at byte {offset}"));
                    }
                    if let Some(index) = chunk[..n].iter().zip(rest).position(|(a, b)| a != b) {
                        return Err(format!("TCP peer reply differs at byte {}", offset + index));
                    }
                    offset += n;
                    rest = &rest[n..];
                }
            }
        }
    }
    // Once both peers have closed their write halves Darwin rejects setsockopt.
    // Configure the final read first and keep checking the original deadline.
    socket
        .set_nonblocking(true)
        .map_err(|e| peer_error("stream nonblocking", e))?;
    socket
        .shutdown(Shutdown::Write)
        .map_err(|e| peer_error("shutdown write", e))?;
    loop {
        let wait = remaining(deadline)?;
        match socket.read(&mut chunk[..1]) {
            Ok(0) => return Ok(()),
            Ok(_) => return Err(format!("unexpected TCP peer reply at byte {offset}")),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(wait.min(Duration::from_millis(2)));
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(peer_error("check EOF", e)),
        }
    }
}

pub struct Peer {
    address: SocketAddr,
    worker: Option<JoinHandle<Result<(), String>>>,
}

impl Peer {
    pub fn finish(mut self) -> Result<(), String> {
        self.worker
            .take()
            .unwrap()
            .join()
            .map_err(|_| "TCP test peer stopped unexpectedly")?
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_diagnostics_distinguish_operations_with_the_same_os_error() {
        for operation in ["bind", "accept", "send", "receive", "check EOF"] {
            let error = io::Error::from_raw_os_error(2);
            let expected = format!("TCP test peer ({operation}): {error}");
            assert_eq!(peer_error(operation, error), expected);
        }
    }

    #[test]
    fn exchange_checks_trailing_bytes_when_client_has_sent_eof() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        for trailing in [false, true] {
            let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (mut server, _) = listener.accept().unwrap();
            if trailing {
                client.write_all(&[0xff]).unwrap();
            }
            client.shutdown(Shutdown::Write).unwrap();
            server.set_read_timeout(Some(TIMEOUT)).unwrap();
            assert_eq!(server.peek(&mut [0; 1]).unwrap(), usize::from(trailing));
            let result = exchange(&mut server, &[]);
            if trailing {
                assert_eq!(result.unwrap_err(), "unexpected TCP peer reply at byte 0");
            } else {
                result.unwrap();
            }
        }
    }
}
