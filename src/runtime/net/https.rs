//! One GET per fresh authenticated connection. Only the host can choose a
//! destination and request target. Redirects and cookies never cause I/O.
use super::{
    Endpoint, Failure, Outcome, READ_CHUNK, Role,
    tls::{Deadline, Peer},
};
use serde::Deserialize;
use std::{net::SocketAddr, num::NonZeroU32};

#[cfg(test)]
mod tests;

const MAX_HEAD: usize = 16 * 1024;
const MAX_FRAMING: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registration {
    name: String,
    address: SocketAddr,
    server_name: String,
    path: String,
    ca_pem: Option<String>,
    timeout_ms: NonZeroU32,
    send_bytes: u32,
    receive_bytes: u32,
}

impl Registration {
    pub(super) fn prepare(self) -> Result<(Endpoint, Role), &'static str> {
        if !self.path.starts_with('/')
            || self.path.starts_with("//")
            || self
                .path
                .bytes()
                .any(|c| !c.is_ascii_graphic() || matches!(c, b'\\' | b'#'))
        {
            return Err("invalid HTTPS request target");
        }
        let host = match self.server_name.parse::<std::net::Ipv6Addr>() {
            Ok(ip) => format!("[{ip}]"),
            Err(_) => self.server_name.clone(),
        };
        let peer = Peer::new(self.server_name, self.ca_pem.as_deref())?;
        let authority = if self.address.port() == 443 {
            host
        } else {
            format!("{host}:{}", self.address.port())
        };
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: {authority}\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
            self.path
        );
        if request.len() > MAX_HEAD || request.len() > self.send_bytes as usize {
            return Err("HTTPS request exceeds send limit");
        }
        let endpoint = Endpoint {
            name: self.name,
            address: self.address,
            timeout_ms: self.timeout_ms,
            send_bytes: None,
            receive_bytes: Some(self.receive_bytes),
        };
        Ok((endpoint, Role::Https(Client { peer, request })))
    }
}

pub(super) struct Client {
    peer: Peer,
    request: String,
}
impl Client {
    pub(super) fn get(
        &self,
        address: SocketAddr,
        time: Deadline<'_>,
        out: &mut Outcome,
    ) -> Result<(), Failure> {
        out.bytes
            .try_reserve_exact(out.report.requested as usize)
            .map_err(|_| Failure::AllocationFailed)?;
        let mut stream = self.peer.connect(address, &time)?;
        let mut sent = 0;
        stream.send(&time, self.request.as_bytes(), &mut sent)?;
        let mut response = Response::new(|buf: &mut [u8]| stream.read(&time, buf));
        let result = response.receive(out);
        out.report.transferred = out.bytes.len() as u64;
        // RFC 9112 §9.8. Send close_notify within the original deadline. A peer
        // that has already left cannot invalidate a fully framed response.
        let _ = stream.close(&time);
        result
    }
}

enum Framing {
    Length(u64),
    Chunked,
}

fn parse_head(head: &[u8]) -> Result<(u16, Framing), Failure> {
    let invalid = Failure::HttpProtocol;
    let mut fields = [httparse::EMPTY_HEADER; 64];
    let mut response = httparse::Response::new(&mut fields);
    if response.parse(head).map_err(|_| invalid)? != httparse::Status::Complete(head.len())
        || response.version != Some(1)
    {
        return Err(invalid);
    }
    let code = response
        .code
        .filter(|n| (200..=599).contains(n))
        .ok_or(invalid)?;
    let mut framing = None;
    for field in response.headers.iter() {
        let candidate = if field.name.eq_ignore_ascii_case("content-length") {
            if field.value.is_empty() || !field.value.iter().all(u8::is_ascii_digit) {
                return Err(invalid);
            }
            let length = std::str::from_utf8(field.value)
                .map_err(|_| invalid)?
                .parse()
                .map_err(|_| invalid)?;
            Framing::Length(length)
        } else if field.name.eq_ignore_ascii_case("transfer-encoding") {
            if !field.value.eq_ignore_ascii_case(b"chunked") {
                return Err(invalid);
            }
            Framing::Chunked
        } else if field.name.eq_ignore_ascii_case("trailer")
            || (field.name.eq_ignore_ascii_case("content-encoding")
                && !field.value.eq_ignore_ascii_case(b"identity"))
        {
            return Err(invalid);
        } else {
            continue;
        };
        if framing.replace(candidate).is_some() {
            return Err(invalid);
        }
    }
    match code {
        204 if framing.is_some() => Err(invalid),
        204 | 304 => Ok((code, Framing::Length(0))),
        _ => Ok((code, framing.ok_or(invalid)?)),
    }
}

struct Response<F> {
    read: F,
    buffer: [u8; READ_CHUNK],
    pos: usize,
    end: usize,
    framing_left: usize,
}
impl<F: FnMut(&mut [u8]) -> Result<usize, Failure>> Response<F> {
    fn new(read: F) -> Self {
        Self {
            read,
            buffer: [0; READ_CHUNK],
            pos: 0,
            end: 0,
            framing_left: MAX_FRAMING,
        }
    }
    fn fill(&mut self) -> Result<(), Failure> {
        if self.pos == self.end {
            self.end = (self.read)(&mut self.buffer)?;
            self.pos = 0;
            if self.end == 0 {
                return Err(Failure::HttpTruncated);
            }
        }
        Ok(())
    }
    fn framing_byte(&mut self) -> Result<u8, Failure> {
        self.framing_left = self.framing_left.checked_sub(1).ok_or(Failure::ByteLimit)?;
        self.fill()?;
        let b = self.buffer[self.pos];
        self.pos += 1;
        Ok(b)
    }
    fn line(&mut self, dest: &mut Vec<u8>, max: usize) -> Result<(), Failure> {
        while dest.len() < max {
            let b = self.framing_byte()?;
            if b == b'\n' && dest.last() != Some(&b'\r')
                || b != b'\n' && dest.last() == Some(&b'\r')
            {
                return Err(Failure::HttpProtocol);
            }
            dest.push(b);
            if b == b'\n' {
                return Ok(());
            }
        }
        Err(Failure::ByteLimit)
    }
    fn data(&mut self, out: &mut Outcome, count: u64) -> Result<(), Failure> {
        if count > out.report.requested - out.bytes.len() as u64 {
            return Err(Failure::ByteLimit);
        }
        let mut left = count as usize;
        while left > 0 {
            self.fill()?;
            let n = left.min(self.end - self.pos);
            out.bytes
                .extend_from_slice(&self.buffer[self.pos..self.pos + n]);
            left -= n;
            self.pos += n;
        }
        Ok(())
    }
    fn receive(&mut self, out: &mut Outcome) -> Result<(), Failure> {
        let mut head = Vec::new();
        head.try_reserve_exact(MAX_HEAD)
            .map_err(|_| Failure::AllocationFailed)?;
        while !head.ends_with(b"\r\n\r\n") {
            self.line(&mut head, MAX_HEAD)?;
        }
        let (code, framing) = parse_head(&head)?;
        out.report.http_code = Some(code);
        match framing {
            Framing::Length(n) => self.data(out, n),
            Framing::Chunked => loop {
                head.clear();
                self.line(&mut head, 18)?;
                let size = &head[..head.len() - 2];
                if size.is_empty() || !size.iter().all(u8::is_ascii_hexdigit) {
                    return Err(Failure::HttpProtocol);
                }
                let n = u64::from_str_radix(
                    std::str::from_utf8(size).map_err(|_| Failure::HttpProtocol)?,
                    16,
                )
                .map_err(|_| Failure::HttpProtocol)?;
                self.data(out, n)?;
                if self.framing_byte()? != b'\r' || self.framing_byte()? != b'\n' {
                    return Err(Failure::HttpProtocol);
                }
                if n == 0 {
                    return Ok(());
                }
            },
        }
    }
}
