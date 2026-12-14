//! Caller coordinates passed to host operations through source and generated functions.
use super::{ir::Origin, process::text};
use std::fmt::Write;

const SITE: [&str; 4] = ["node", "source", "start", "end"];
fn values(o: Origin) -> [usize; 4] {
    [
        o.node_id.0,
        o.span.source_id().index(),
        o.span.start(),
        o.span.end(),
    ]
}

pub(super) fn push(site: Option<Origin>, inherit: bool, prefix: &str, out: &mut String) {
    if let Some(site) = site {
        for n in values(site) {
            writeln!(out, "{prefix}i64.const {n}").unwrap();
        }
    } else if inherit {
        for field in SITE {
            writeln!(out, "{prefix}local.get $caller.{field}").unwrap();
        }
    } else {
        for n in [-1, 0, 0, 0] {
            writeln!(out, "{prefix}i64.const {n}").unwrap();
        }
    }
}

pub(super) fn params(out: &mut String) {
    for p in SITE {
        write!(out, " (param ${p} i64)").unwrap();
    }
}
pub(super) fn fallback(origin: Origin, out: &mut String) {
    out.push_str("    (if (i64.eq (local.get $node) (i64.const -1)) (then\n");
    for (p, n) in SITE.into_iter().zip(values(origin)) {
        writeln!(out, "      (local.set ${p} (i64.const {n}))").unwrap();
    }
    out.push_str("    ))\n");
}
pub(super) fn diagnostic(out: &mut String) {
    out.push_str("    (call $cerune_error_number (local.get $node))\n    (if (i64.ne (local.get $source) (i64.const 0)) (then\n");
    text(" file=", out);
    out.push_str("    (call $cerune_error_number (local.get $source))))\n");
    text(" bytes=", out);
    out.push_str("    (call $cerune_error_number (local.get $start))\n");
    text("..", out);
    out.push_str("    (call $cerune_error_number (local.get $end))\n");
    text("\n", out);
}
