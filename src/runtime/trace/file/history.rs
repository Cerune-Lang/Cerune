//! Inspect a saved trace without a runtime, host connections or access to source files.
use super::{Fields, Kind};
use serde::{Deserialize, Serialize};
use std::io::Read;

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_EVENTS: usize = 65536;

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Complete,
    ByteLimit,
    EventLimit,
    AllocationFailed,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::ByteLimit => "byte-limit",
            Self::EventLimit => "event-limit",
            Self::AllocationFailed => "allocation-failed",
        }
    }
}

/// A row of trace-v1. The sequence number starts at one.
#[derive(Serialize)]
pub struct Record {
    seq: usize,
    #[serde(flatten)]
    fields: Fields<String>,
    // Index of the innermost call, excluding this record if it is itself a call.
    #[serde(skip)]
    parent: Option<usize>,
}

impl Record {
    pub fn sequence(&self) -> usize {
        self.seq
    }
    pub fn called_function(&self) -> Option<&str> {
        match &self.fields.kind {
            Kind::Call { function } => Some(function),
            _ => None,
        }
    }
    /// Host action recorded alongside the stop code, if available.
    pub fn stop_operation(&self) -> Option<&str> {
        match &self.fields.kind {
            Kind::Stop { operation, .. } => operation.as_deref(),
            _ => None,
        }
    }
    pub fn stop_code(&self) -> Option<&str> {
        match &self.fields.kind {
            Kind::Stop { code, .. } => Some(code),
            _ => None,
        }
    }
}

/// An immutable trace. The end marker describes recording, even after a program stop.
pub struct History {
    records: Vec<Record>,
    status: Status,
}

#[derive(Deserialize)]
struct Header {
    schema: String,
    seq: Option<usize>,
    event: String,
}

#[derive(Deserialize)]
struct End {
    status: Status,
}

impl History {
    /// Read at most 16 MiB of JSON Lines and 65,536 events, with one final end marker.
    pub fn read(input: impl Read) -> Result<Self, String> {
        let mut text = String::new();
        input
            .take(MAX_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|e| format!("cannot read trace: {e}"))?;
        if text.len() as u64 > MAX_BYTES {
            return Err("trace exceeds 16 MiB".into());
        }
        let mut records: Vec<Record> = Vec::new();
        let mut top: Option<usize> = None;
        let mut stopped = false;
        let mut lines = text.lines().peekable();
        while let Some(line) = lines.next() {
            let seq = records.len() + 1;
            let invalid = || format!("invalid trace-v1 at line {seq}");
            let header: Header = serde_json::from_str(line).map_err(|_| invalid())?;
            if header.schema != "trace-v1" {
                return Err(invalid());
            }
            if header.event == "end" {
                let End { status } = serde_json::from_str(line).map_err(|_| invalid())?;
                if lines.peek().is_some()
                    || header.seq.is_some()
                    || (status == Status::Complete && top.is_some() && !stopped)
                {
                    return Err(invalid());
                }
                return Ok(Self { records, status });
            }
            if seq > MAX_EVENTS {
                return Err("trace exceeds 65536 events".into());
            }
            if header.seq != Some(seq) {
                return Err(invalid());
            }
            let fields: Fields<String> = serde_json::from_str(line).map_err(|_| invalid())?;
            if fields.start > fields.end {
                return Err(invalid());
            }
            if let Kind::Tcp {
                operation,
                http_code,
                status,
                requested,
                transferred,
                ..
            } = &fields.kind
            {
                let get = *operation == crate::runtime::net::Operation::HttpsGet;
                if transferred > requested
                    || match http_code {
                        Some(code) => !get || !(200..=599).contains(code),
                        None => get && matches!(status, super::TcpStatus::Ok),
                    }
                {
                    return Err(invalid());
                }
            }
            let parent = top;
            match &fields.kind {
                Kind::Call { .. } if !stopped => top = Some(seq - 1),
                Kind::Return { function } if !stopped => {
                    let call = &records[top.ok_or_else(invalid)?];
                    if call.called_function() != Some(function.as_str()) {
                        return Err(invalid());
                    }
                    top = call.parent;
                }
                Kind::Stop { .. } if !stopped => stopped = true,
                // The host can still report cleanup after a runtime failure.
                _ if stopped && fields.is_control_flow() => return Err(invalid()),
                _ => {}
            }
            records.push(Record {
                seq,
                fields,
                parent,
            });
        }
        Err("missing trace-v1 end marker".into())
    }

    pub fn records(&self) -> &[Record] {
        &self.records
    }
    pub fn status(&self) -> Status {
        self.status
    }

    /// Select an event using the one-based sequence number printed in the trace.
    pub fn at(&self, sequence: usize) -> Option<&Record> {
        self.records.get(sequence.checked_sub(1)?)
    }
    /// Enumerate source calls from the innermost frame outwards in O(depth).
    pub fn calls_at(&self, sequence: usize) -> impl Iterator<Item = &Record> {
        let top = self.at(sequence).and_then(|r| {
            if r.called_function().is_some() {
                Some(r)
            } else {
                r.parent.map(|i| &self.records[i])
            }
        });
        std::iter::successors(top, |r| r.parent.map(|i| &self.records[i]))
    }
}
