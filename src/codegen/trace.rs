//! 生成したプログラムが使うtrace-v1のJSON行と保存処理。
use crate::{ir::NodeId, source::Span};

pub(super) const RUNTIME: &str = include_str!("trace/runtime.c.inc");
pub(super) const ENTRY: &str = include_str!("trace/entry.c.inc");

// Bits 2 and 3 indicate support for recording database and TCP operations.
pub(super) fn file_options(files: bool, database: bool) -> u8 {
    u8::from(files) | (u8::from(database) << 1) | 4 | 8
}

#[derive(Default, Clone, Debug)]
pub(super) struct RowTable(std::collections::BTreeMap<String, usize>);
impl RowTable {
    pub(super) fn intern(&mut self, row: String) -> usize {
        let next = self.0.len();
        *self.0.entry(row).or_insert(next)
    }
    pub(super) fn entries(&self) -> impl Iterator<Item = (&String, &usize)> {
        self.0.iter()
    }
}

fn row(event: &str, node: Option<NodeId>, span: Span) -> String {
    let node = node.map_or_else(|| "null".to_owned(), |n| n.0.to_string());
    format!(
        ",{event},\"node\":{node},\"file\":{},\"start\":{},\"end\":{}}}\n",
        span.source_id().index(),
        span.start(),
        span.end()
    )
}

pub(super) fn function_row(event: &str, name: &str, node: Option<NodeId>, span: Span) -> String {
    let name = serde_json::to_string(name).expect("function name is a string");
    row(
        &format!(r#""event":"{event}","function":{name}"#),
        node,
        span,
    )
}
pub(super) fn branch_row(taken: bool, node: NodeId, span: Span) -> String {
    row(
        &format!(r#""event":"branch","taken":{taken}"#),
        Some(node),
        span,
    )
}
pub(super) fn host_stop_row(operation: &str, code: &str, node: NodeId, span: Span) -> String {
    row(
        &format!(r#""event":"stop","operation":"{operation}","code":"{code}""#),
        Some(node),
        span,
    )
}
pub(super) fn flush_row(node: NodeId, span: Span) -> String {
    host_stop_row("flush", "flush-failed", node, span)
}
pub(super) fn stop_row(code: crate::runtime::FailureCode, node: NodeId, span: Span) -> String {
    row(
        &format!(r#""event":"stop","code":"{}""#, code.name()),
        Some(node),
        span,
    )
}

/// LLVM IR・QBE IL・Nativeのトレース付き生成物にリンクするC11ソース。
pub fn runtime_c() -> String {
    runtime(false)
}
pub(super) fn runtime(clock: bool) -> String {
    let mut out = String::new();
    if clock {
        out.push_str(super::clock::PREAMBLE);
    }
    out.push_str("#include <stdint.h>\n#include <stdio.h>\n");
    out.push_str(RUNTIME);
    if clock {
        out.push_str("#define CERUNE_CLOCK_TRACE 1\n");
        out.push_str(super::clock::RUNTIME);
    }
    out.push_str(
        r#"
void cerune_trace_v1_record(const char *row) { cerune_trace_record(row); }
void cerune_trace_v1_exit(int code) { cerune_trace_save(); _Exit(code); }
void cerune_trace_v1_save(void) { cerune_trace_save(); }
void cerune_trace_v1_branch(int taken, const char *yes, const char *no) {
    cerune_trace_branch(taken, yes, no);
}
void cerune_trace_v1_database(const struct cerune_db_context_v1 *ctx, cerune_trace_db_visit visit) {
    cerune_trace_database(ctx, visit);
}
void cerune_trace_v1_tcp(const struct cerune_tcp_context_v1 *ctx, cerune_trace_tcp_visit visit) {
    cerune_trace_tcp(ctx, visit);
}
void cerune_trace_v1_stop(const char *code, const char *origin) {
    cerune_trace_stop(code, origin);
}
void cerune_trace_v1_input(const char *code, const char *origin) {
    cerune_trace_record_stop(code, origin, "read-line");
}
void cerune_trace_v1_file(const char *operation, const char *code, const char *origin) {
    cerune_trace_record_stop(code, origin, operation);
}
void cerune_trace_v1_write(const char *origin) {
    cerune_trace_record_stop("write-failed", origin, "write");
}
void cerune_trace_v1_depth(const char *site) {
    /* Only a source call can exceed the positive limit. Skip its function ID. */
    const char *origin = strstr(site, " node=");
    if (origin) cerune_trace_record_stop("depth-limit", origin, "call");
}
extern const uint8_t cerune_trace_v1_files, cerune_trace_v1_processes;
#define CERUNE_HAS_FILE_ROOT (cerune_trace_v1_files & 1u)
#define CERUNE_HAS_DATABASE_CONFIG (cerune_trace_v1_files & 2u)
#define CERUNE_HAS_DATABASE_TRACE (cerune_trace_v1_files & 4u)
#define CERUNE_HAS_TCP_TRACE (cerune_trace_v1_files & 8u)
#define CERUNE_HAS_PROCESS_CONFIG (cerune_trace_v1_processes & 1)
#define CERUNE_HAS_TCP_CONFIG (cerune_trace_v1_processes & 2)
extern int cerune_trace_v1_program(int argc, cerune_trace_char **argv);
"#,
    );
    out.push_str(&ENTRY.replace(
        "CERUNE_PROGRAM_ENTRY",
        "cerune_trace_v1_program(argc, argv)",
    ));
    out
}
