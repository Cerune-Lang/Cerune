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
            if let Kind::Task {
                action: Some(action),
                discarded,
                ..
            } = &fields.kind
                && (*discarded || action.start >= action.end)
            {
                return Err(invalid());
            }
            if let Kind::Tcp {
                operation,
                http_code,
                endpoint,
                lease,
                eof,
                status,
                requested,
                transferred,
                ..
            } = &fields.kind
            {
                use crate::runtime::net::Operation;
                let get = *operation == Operation::HttpsGet;
                let issued = operation.returns_ticket() && matches!(status, super::TcpStatus::Ok);
                if transferred > requested
                    || lease.is_some() != issued
                    || *lease == Some(0)
                    || (operation.uses_lease()
                        && (*requested != 0
                            || *eof
                            || endpoint.is_none()
                                != matches!(
                                    status,
                                    super::TcpStatus::Failure(
                                        crate::runtime::net::Failure::Unregistered
                                    )
                                )))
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

#[cfg(test)]
mod tests {
    use super::History;
    use serde_json::json;

    #[test]
    fn task_action_is_optional_and_only_describes_explicit_calls() {
        let read = |row: &serde_json::Value| {
            let end = r#"{"schema":"trace-v1","event":"end","status":"complete"}"#;
            History::read(format!("{row}\n{end}\n").as_bytes())
        };
        let mut row = json!({
            "schema":"trace-v1", "seq":1, "event":"task", "node":3, "file":0,
            "start":4, "end":8, "operation":"process.take", "ticket":2,
            "state":"Ready", "timeout_ms":100, "sent":0, "received":0, "stderr":0,
            "timed_out":false, "discarded":false
        });
        let old = read(&row).unwrap();
        let record = serde_json::to_value(old.at(1).unwrap()).unwrap();
        assert!(record.get("action").is_none());

        row["action"] = json!({"node":6, "file":1, "start":20, "end":27});
        let history = read(&row).unwrap();
        let record = serde_json::to_value(history.at(1).unwrap()).unwrap();
        assert_eq!(record["action"], row["action"]);
        assert_eq!(record["node"], 3);

        row["discarded"] = json!(true);
        assert!(read(&row).is_err());
        row["discarded"] = json!(false);
        for end in [20, 19] {
            row["action"]["end"] = json!(end);
            assert!(read(&row).is_err());
        }
        row.as_object_mut().unwrap().remove("action");
        row["discarded"] = json!(true);
        read(&row).unwrap();
    }
}
