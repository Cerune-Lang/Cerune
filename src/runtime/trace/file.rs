//! JSON Lines shared by the executors and the WAT host.
mod history;
use super::{Event, Incomplete, Site, Trace};
use crate::ir::Program;
pub use history::{History, Record, Status};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::PathBuf,
};
const DEFAULT_EVENTS: usize = 4096;
const DEFAULT_BYTES: usize = 1024 * 1024;
const END_PREFIX: &str = r#"{"schema":"trace-v1","event":"end","status":""#;
const END_SUFFIX: &str = "\"}\n";
const MIN_BYTES: usize = END_PREFIX.len() + "allocation-failed".len() + END_SUFFIX.len();
pub struct Config {
    path: PathBuf,
    pub events: usize,
    pub database: bool,
    pub tcp: bool,
    bytes: usize,
}

#[derive(Default)]
pub struct Options {
    path: Option<PathBuf>,
    events: Option<usize>,
    bytes: Option<usize>,
    database: bool,
    tcp: bool,
}
impl Options {
    pub fn include_tcp(&mut self) -> Result<(), String> {
        if self.tcp {
            return Err("duplicate --trace-tcp".into());
        }
        self.tcp = true;
        Ok(())
    }
    pub fn include_database(&mut self) -> Result<(), String> {
        if self.database {
            return Err("duplicate --trace-db".into());
        }
        self.database = true;
        Ok(())
    }
    pub fn set(&mut self, arg: &str, value: &std::ffi::OsStr) -> Result<(), String> {
        if value.is_empty() || value.to_string_lossy().starts_with("--") {
            return Err(format!("missing value for {arg}"));
        }
        if arg == "--trace" {
            if self.path.replace(value.into()).is_some() {
                return Err(format!("duplicate {arg}"));
            }
        } else {
            let limit = match arg {
                "--trace-event-limit" => &mut self.events,
                "--trace-byte-limit" => &mut self.bytes,
                _ => return Err(format!("unknown trace option {arg}")),
            };
            if limit.is_some() {
                return Err(format!("duplicate {arg}"));
            }
            let value = value
                .to_str()
                .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(|| format!("{arg} expects an unsigned decimal integer"))?;
            *limit = Some(value.parse().map_err(|_| format!("{arg} exceeds usize"))?);
        }
        Ok(())
    }
    pub fn finish(self) -> Result<Option<Config>, String> {
        if self.bytes.is_some_and(|n| n < MIN_BYTES) {
            return Err(format!("--trace-byte-limit must be at least {MIN_BYTES}"));
        }
        if self.path.is_none() && (self.events.is_some() || self.bytes.is_some()) {
            return Err("trace limits require --trace <new-file>".into());
        }
        if self.database && self.path.is_none() {
            return Err("--trace-db requires --trace <new-file>".into());
        }
        if self.tcp && self.path.is_none() {
            return Err("--trace-tcp requires --trace <new-file>".into());
        }
        Ok(self.path.map(|path| Config {
            path,
            events: self.events.unwrap_or(DEFAULT_EVENTS),
            database: self.database,
            tcp: self.tcp,
            bytes: self.bytes.unwrap_or(DEFAULT_BYTES),
        }))
    }
}

#[derive(Serialize)]
struct Row<T> {
    schema: &'static str,
    seq: usize,
    #[serde(flatten)]
    fields: T,
}
#[derive(Serialize, Deserialize)]
pub struct Fields<S> {
    #[serde(flatten)]
    kind: Kind<S>,
    node: Option<usize>,
    file: usize,
    start: usize,
    end: usize,
}
impl<S> Fields<S> {
    /// Only control-flow records can be declared before the program runs.
    pub fn is_control_flow(&self) -> bool {
        matches!(
            self.kind,
            Kind::Call { .. } | Kind::Return { .. } | Kind::Branch { .. } | Kind::Stop { .. }
        )
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskAction {
    node: usize,
    file: usize,
    start: usize,
    end: usize,
}

// Preserve the trace-v1 string spelling and accept only outcomes the host can report.
#[derive(Serialize, Deserialize)]
enum TcpStatus {
    Ok,
    #[serde(untagged)]
    Failure(crate::runtime::net::Failure),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
enum Kind<S> {
    Call {
        function: S,
    },
    Return {
        function: S,
    },
    Branch {
        taken: bool,
    },
    Stop {
        #[serde(skip_serializing_if = "Option::is_none")]
        operation: Option<S>,
        code: S,
    },
    #[serde(rename = "ffi-bytes")]
    FfiBytes {
        binding: Option<usize>,
        owner: Option<crate::runtime::ffi::Owner>,
        input: u64,
        capacity: u64,
        processed: u64,
        written: u64,
        copied: u64,
        code: Option<i32>,
        release_code: Option<i32>,
        status: S,
    },
    Ffi {
        binding: Option<usize>,
        argument_count: usize,
        status: S,
    },
    Clock {
        ns: u64,
    },
    Task {
        operation: S,
        ticket: u64,
        state: S,
        timeout_ms: u64,
        sent: u64,
        received: u64,
        stderr: u64,
        timed_out: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        progress_known: Option<bool>,
        discarded: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<TaskAction>,
    },
    Tcp {
        operation: crate::runtime::net::Operation,
        #[serde(skip_serializing_if = "Option::is_none")]
        http_code: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lease: Option<u64>,
        endpoint: Option<usize>,
        requested: u64,
        transferred: u64,
        eof: bool,
        status: TcpStatus,
    },
    #[serde(rename = "db-statement")]
    DatabaseStatement {
        index: usize,
        sql_sha256: Option<S>,
        #[serde(flatten)]
        progress: super::StatementProgress,
    },
    #[serde(rename = "db-transaction")]
    DatabaseTransaction {
        requested_statements: usize,
        transaction: crate::runtime::db::Transaction,
        failure: Option<crate::runtime::db::Failure>,
        rollback_failure: Option<crate::runtime::db::Failure>,
    },
}
impl Fields<&'static str> {
    pub fn clock(site: Site, sample: Result<u64, crate::runtime::clock::Error>) -> Self {
        let kind = match sample {
            Ok(ns) => Kind::Clock { ns },
            Err(error) => Kind::Stop {
                operation: None,
                code: error.name(),
            },
        };
        positioned(kind, site)
    }
}
impl crate::runtime::net::Report {
    pub fn fields(&self) -> Fields<&'static str> {
        positioned(
            Kind::Tcp {
                operation: self.operation,
                http_code: self.http_code,
                lease: self.lease,
                endpoint: self.endpoint,
                requested: self.requested,
                transferred: self.transferred,
                eof: self.eof,
                status: self.failure.map_or(TcpStatus::Ok, TcpStatus::Failure),
            },
            Site {
                node: Some(self.origin.node_id),
                span: self.origin.span,
            },
        )
    }
}
impl super::DatabaseEvent {
    pub fn fields(&self) -> Fields<&str> {
        let (kind, site) = match *self {
            Self::Statement {
                site,
                index,
                ref sql_sha256,
                progress,
            } => (
                Kind::DatabaseStatement {
                    index,
                    sql_sha256: sql_sha256
                        .as_ref()
                        .and_then(|hash| std::str::from_utf8(hash).ok()),
                    progress,
                },
                site,
            ),
            Self::Transaction {
                site,
                requested_statements,
                transaction,
                failure,
                rollback_failure,
            } => (
                Kind::DatabaseTransaction {
                    requested_statements,
                    transaction,
                    failure,
                    rollback_failure,
                },
                site,
            ),
        };
        positioned(kind, site)
    }
}
fn row<'a>(name: impl Fn(usize) -> &'a str, event: &'a Event) -> Fields<&'a str> {
    let (kind, site) = match *event {
        Event::FfiBytes(r) => (
            Kind::FfiBytes {
                binding: r.binding,
                owner: r.owner,
                input: r.input,
                capacity: r.capacity,
                processed: r.processed,
                written: r.written,
                copied: r.copied,
                code: r.code,
                release_code: r.release_code,
                status: r
                    .outcome
                    .err()
                    .map_or("ok", crate::runtime::ffi::Error::name),
            },
            Site {
                node: Some(r.origin.node_id),
                span: r.origin.span,
            },
        ),
        Event::Ffi(report) => (
            Kind::Ffi {
                binding: report.binding,
                argument_count: report.argument_count,
                status: report
                    .outcome
                    .err()
                    .map_or("ok", crate::runtime::ffi::Error::name),
            },
            Site {
                node: Some(report.origin.node_id),
                span: report.origin.span,
            },
        ),
        Event::Clock { ns, site } => (Kind::Clock { ns }, site),
        Event::Task(r) => (
            Kind::Task {
                operation: r.operation.name(),
                ticket: r.ticket,
                state: r.state.name(),
                timeout_ms: r.timeout_ms,
                sent: r.sent,
                received: r.received,
                stderr: r.stderr,
                timed_out: r.timed_out,
                progress_known: r.progress_known,
                discarded: r.discarded,
                action: r.action.map(|o| TaskAction {
                    node: o.node_id.0,
                    file: o.span.source_id().index(),
                    start: o.span.start(),
                    end: o.span.end(),
                }),
            },
            Site {
                node: Some(r.origin.node_id),
                span: r.origin.span,
            },
        ),
        Event::Tcp(report) => return report.fields(),
        Event::Database(ref event) => return event.fields(),
        Event::Call { function, site } => (
            Kind::Call {
                function: name(function.0),
            },
            site,
        ),
        Event::Return { function, site } => (
            Kind::Return {
                function: name(function.0),
            },
            site,
        ),
        Event::Branch { taken, site } => (Kind::Branch { taken }, site),
        Event::HostStop {
            operation,
            code,
            site,
        } => (
            Kind::Stop {
                operation: Some(operation),
                code,
            },
            site,
        ),
        Event::Stop(stop) => (
            Kind::Stop {
                operation: None,
                code: stop.code.name(),
            },
            Site {
                node: Some(stop.node_id),
                span: stop.span,
            },
        ),
    };
    positioned(kind, site)
}
fn positioned<S>(kind: Kind<S>, site: Site) -> Fields<S> {
    Fields {
        kind,
        node: site.node.map(|n| n.0),
        file: site.span.source_id().index(),
        start: site.span.start(),
        end: site.span.end(),
    }
}
fn footer(status: &str) -> String {
    format!("{END_PREFIX}{status}{END_SUFFIX}")
}

// 先にシリアライズ長を数え、収まる行だけを出力する。行全体をメモリに複製しない。
#[derive(Default)]
struct ByteCount(usize);
impl Write for ByteCount {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn write_trace<T: Serialize>(
    out: &mut impl Write,
    count: usize,
    incomplete: Option<Incomplete>,
    mut remaining: usize,
    fields: impl Fn(usize) -> T,
) -> io::Result<()> {
    let end = footer(match incomplete {
        Some(Incomplete::AllocationFailed) => Status::AllocationFailed.name(),
        Some(Incomplete::EventLimit) => Status::EventLimit.name(),
        None => Status::Complete.name(),
    });
    let byte_limit = footer(Status::ByteLimit.name());

    for index in 0..count {
        let record = Row {
            schema: "trace-v1",
            seq: index + 1,
            fields: fields(index),
        };
        // 最後の行は実際の終端まで含めて判定し、上限ちょうどでも保存する。
        let last = index + 1 == count;
        let footer_size = if last { end.len() } else { byte_limit.len() };
        let available = remaining.saturating_sub(footer_size);
        let mut length = ByteCount::default();
        serde_json::to_writer(&mut length, &record)?;
        if length.0 >= available {
            out.write_all(byte_limit.as_bytes())?;
            return out.flush();
        }
        serde_json::to_writer(&mut *out, &record)?;
        out.write_all(b"\n")?;
        remaining -= length.0 + 1;
    }
    out.write_all(end.as_bytes())?;
    out.flush()
}

impl Config {
    pub fn save(&self, program: &Program, trace: &Trace) -> Result<(), String> {
        self.save_rows(trace.events().len(), trace.incomplete(), |i| {
            row(
                |id| program.function_definitions[id].name.as_str(),
                &trace.events()[i],
            )
        })
    }
    /// Save a VM trace using the names in the loaded bytecode.
    pub fn save_bytecode(
        &self,
        program: &crate::bytecode::BytecodeProgram,
        trace: &Trace,
    ) -> Result<(), String> {
        self.save_rows(trace.events().len(), trace.incomplete(), |i| {
            row(|id| program.functions[id].name.as_str(), &trace.events()[i])
        })
    }
    pub fn save_rows<T: Serialize>(
        &self,
        count: usize,
        incomplete: Option<Incomplete>,
        fields: impl Fn(usize) -> T,
    ) -> Result<(), String> {
        let save = || {
            let file = File::create_new(&self.path)?;
            write_trace(
                &mut BufWriter::new(file),
                count,
                incomplete,
                self.bytes,
                fields,
            )
        };
        save().map_err(|e| format!("trace-v1: could not save {}: {e}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct FailingWriter {
        remaining: usize,
    }
    impl Write for FailingWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::other("write failed"));
            }
            let n = bytes.len().min(self.remaining);
            self.remaining -= n;
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("flush failed"))
        }
    }
    #[test]
    fn database_results_are_dynamic_trace_rows() {
        let stmt = r#"{"event":"db-statement","index":0,"sql_sha256":null,"completed":false,"parameters":0,"changed_rows":0,"rows":0,"cells":0,"result_bytes":0,"node":7,"file":1,"start":4,"end":10}"#;
        let txn = r#"{"event":"db-transaction","requested_statements":1,"transaction":"not-started","failure":null,"rollback_failure":null,"node":7,"file":1,"start":4,"end":10}"#;
        for row in [stmt, txn] {
            let fields: Fields<String> = serde_json::from_str(row).unwrap();
            assert!(!fields.is_control_flow());
        }
    }
    #[test]
    fn trace_writer_reports_partial_writes_and_flush_failures() {
        let program = crate::compile_to_ir("fn main()->void {}").unwrap();
        let (_, trace) = crate::ir_executor::run_with_trace(&program, 2);
        for (remaining, expected) in [(7, "write failed"), (usize::MAX, "flush failed")] {
            let err = write_trace(
                &mut FailingWriter { remaining },
                trace.events().len(),
                trace.incomplete(),
                1024,
                |i| {
                    row(
                        |id| program.function_definitions[id].name.as_str(),
                        &trace.events()[i],
                    )
                },
            )
            .unwrap_err();
            assert_eq!(err.to_string(), expected);
        }
    }
}
