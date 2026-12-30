//! Read one LSP or DAP message at a time. Header and body limits apply before allocation.
use serde_json::Value;
use std::io::{self, BufRead, Read, Write};

const HEADER: usize = 8192;
pub(super) const MESSAGE: usize = 16 * 1024 * 1024;

pub(super) fn read(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut header = input.take(HEADER as u64);
    let mut line = Vec::new();
    let mut length = None;
    loop {
        line.clear();
        if header.read_until(b'\n', &mut line)? == 0 && header.limit() == HEADER as u64 {
            return Ok(None);
        }
        let invalid =
            || io::Error::new(io::ErrorKind::InvalidData, "invalid editor message header");
        let field = line.strip_suffix(b"\r\n").ok_or_else(invalid)?;
        if field.is_empty() {
            break;
        }
        let (key, value) = std::str::from_utf8(field)
            .ok()
            .and_then(|s| s.split_once(':'))
            .ok_or_else(invalid)?;
        if key.eq_ignore_ascii_case("Content-Length") {
            let size = value.trim().parse::<usize>().map_err(|_| invalid())?;
            if size > MESSAGE || length.replace(size).is_some() {
                return Err(invalid());
            }
        }
    }
    let size = length
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length"))?;
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

pub(super) fn write(output: &mut impl Write, message: &Value) -> io::Result<()> {
    let data = serde_json::to_vec(message)?;
    write!(output, "Content-Length: {}\r\n\r\n", data.len())?;
    output.write_all(&data)?;
    output.flush()
}
