use super::{
    host_values::{definition, path, size},
    ir::{Instruction, Module, Origin},
    process::text,
    trace::WatText,
};
use crate::{
    ir::{Type, TypeId},
    runtime::net::{Operation, language::STATUS},
};
use std::fmt::Write;

pub(super) const IMPORT: &str = r#"
  (import "cerune" "tcp_begin_v1" (func $tcp_begin_v1 (param i32 i64 i32 i64 i64 i64 i64)))
  (import "cerune" "tcp_chunk_v1" (func $tcp_chunk_v1 (param i64 i32) (result i32)))
  (import "cerune" "tcp_prepare_v1" (func $tcp_prepare_v1 (result i64 i32)))
  (import "cerune" "tcp_execute_v1" (func $tcp_execute_v1 (param i64) (result i32 i64 i32)))
  (import "cerune" "tcp_copy_v1" (func $tcp_copy_v1 (param i64 i32) (result i64)))
  (import "cerune" "tcp_release_v1" (func $tcp_release_v1))
"#;
pub(super) const SUPPORT: &str = include_str!("tcp/support.wat.inc");

const SITE: [&str; 4] = ["node", "source", "start", "end"];
fn values(o: Origin) -> [usize; 4] {
    [
        o.node_id.0,
        o.span.source_id().index(),
        o.span.start(),
        o.span.end(),
    ]
}

pub(super) fn caller(site: Option<Origin>, inherit: bool, prefix: &str, out: &mut String) {
    if let Some(site) = site {
        for n in values(site) {
            writeln!(out, "{prefix}i64.const {n}").unwrap();
        }
    } else if inherit {
        for field in SITE {
            writeln!(out, "{prefix}local.get $tcp.{field}").unwrap();
        }
    } else {
        for n in [-1, 0, 0, 0] {
            writeln!(out, "{prefix}i64.const {n}").unwrap();
        }
    }
}

fn chunk_status(origin: Origin, out: &mut WatText) {
    super::failure::emit_if(
        "      (i32.eq (local.get $status) (i32.const 1))\n",
        crate::runtime::FailureCode::AllocationFailed,
        origin,
        out,
    );
    out.push_str("      (br_if $invalid (local.get $status))\n");
}
pub(super) fn located(
    m: &Module,
    op: Operation,
    id: usize,
    origin: Origin,
    name: &str,
    out: &mut WatText,
) {
    super::array::checked(
        &Instruction::ArrayAllocate {
            width: 8,
            stride: 8,
        },
        origin,
        &format!("{name}_allocate"),
        out,
    );
    let params = match op {
        Operation::Send => " (param $send i32)",
        Operation::Receive | Operation::ReceiveExact => " (param $count i64)",
        _ => "",
    };
    write!(
        out,
        "  (func ${name} (param $name i32){params} (param $out i32)"
    )
    .unwrap();
    for p in SITE {
        write!(out, " (param ${p} i64)").unwrap();
    }
    out.push_str("\n    (local $len i64) (local $cap i64) (local $copy i32) (local $array i32) (local $status i32) (local $transferred i64) (local $eof i32) (local $tag i64)\n");
    if !matches!(op, Operation::Receive | Operation::ReceiveExact) {
        out.push_str("    (local $count i64)\n");
    }
    if op == Operation::Send {
        out.push_str("    (local.set $count (call $cerune_array_length (local.get $send)))\n");
    }
    out.push_str("    (if (i64.eq (local.get $node) (i64.const -1)) (then\n");
    for (p, n) in SITE.into_iter().zip(values(origin)) {
        writeln!(out, "      (local.set ${p} (i64.const {n}))").unwrap();
    }
    writeln!(out,"    ))\n    (local.set $len (i64.load (local.get $name)))\n    ;; Names above the registration limit always select the unregistered result.\n    (if (i64.gt_u (local.get $len) (i64.const {})) (then (local.set $len (i64.const 0))))",crate::runtime::net::MAX_NAME_BYTES).unwrap();
    writeln!(out,"    (call $tcp_begin_v1 (i32.const {}) (local.get $count) (i32.wrap_i64 (local.get $len)) (local.get $node) (local.get $source) (local.get $start) (local.get $end))",op.code()).unwrap();
    out.push_str("    (block $invalid\n      (local.set $status (call $cerune_tcp_chunks (i32.add (local.get $name) (i32.const 8)) (local.get $len) (i32.const 1)))\n");
    chunk_status(origin, out);
    out.push_str("      call $tcp_prepare_v1\n      local.set $copy\n      local.set $cap\n");

    let reading = matches!(op, Operation::Receive | Operation::ReceiveExact);
    if reading {
        out.push_str("      (br_if $invalid (i64.gt_u (local.get $cap) (local.get $count)))\n");
        if op == Operation::Receive {
            writeln!(
                out,
                "      (br_if $invalid (i64.gt_u (local.get $cap) (i64.const {})))",
                crate::runtime::net::READ_CHUNK
            )
            .unwrap();
        }
    } else {
        out.push_str("      (br_if $invalid (i64.ne (local.get $cap) (i64.const 0)))\n");
    }
    if op == Operation::Send {
        out.push_str("      (br_if $invalid (i32.gt_u (local.get $copy) (i32.const 1)))\n      (if (i32.and (local.get $copy) (i64.ne (local.get $count) (i64.const 0))) (then (local.set $status (call $cerune_tcp_chunks (call $cerune_array_element_address (local.get $send) (i64.const 0)) (local.get $count) (i32.const 8)))\n");
        chunk_status(origin, out);
        out.push_str("      ))\n");
    } else {
        out.push_str("      (br_if $invalid (local.get $copy))\n");
    }
    writeln!(
        out,
        "      (local.set $array (call ${name}_allocate (local.get $cap)))"
    )
    .unwrap();
    out.push_str("      (call $tcp_execute_v1 (local.get $cap))\n      local.set $eof\n      local.set $transferred\n      local.set $status\n");
    writeln!(out,"      (br_if $invalid (i32.ge_u (local.get $status) (i32.const {})))\n      (br_if $invalid (i64.gt_u (local.get $transferred) (local.get $count)))",STATUS.len()).unwrap();
    if matches!(op, Operation::ReceiveExact | Operation::Send) {
        out.push_str("      (br_if $invalid (i32.and (i32.eqz (local.get $status)) (i32.and (i32.eqz (local.get $eof)) (i64.ne (local.get $transferred) (local.get $count)))))\n");
    }
    if reading {
        out.push_str("      (br_if $invalid (i32.gt_u (local.get $eof) (i32.const 1)))\n      (br_if $invalid (i64.gt_u (local.get $transferred) (local.get $cap)))\n      (br_if $invalid (call $cerune_tcp_copy (local.get $array) (local.get $transferred)))\n");
    } else {
        out.push_str("      (br_if $invalid (local.get $eof))\n");
    }
    out.push_str("      call $tcp_release_v1\n");
    let (_, Type::Named(tag)) = path(m, id, &["status"]) else {
        unreachable!()
    };
    let variants = definition(m, tag.0).variants.as_ref().unwrap();
    for (code, label) in STATUS.iter().enumerate() {
        let variant = variants.iter().position(|s| s == label).unwrap();
        writeln!(out,"      (if (i32.eq (local.get $status) (i32.const {code})) (then (local.set $tag (i64.const {variant}))))").unwrap();
    }
    writeln!(out,"      (memory.fill (local.get $out) (i32.const 0) (i32.const {}))\n      (i64.store offset={} (local.get $out) (local.get $tag))",size(m,&Type::Named(TypeId(id))),path(m,id,&["status","$tag"]).0).unwrap();
    for (field, var, width) in [
        ("requested", "count", "i64"),
        ("transferred", "transferred", "i64"),
        ("eof", "eof", "i32"),
        ("bytes", "array", "i32"),
    ] {
        writeln!(
            out,
            "      ({width}.store offset={} (local.get $out) (local.get ${var}))",
            path(m, id, &[field]).0
        )
        .unwrap();
    }
    out.push_str("      return)\n    (drop (call $flush_stdout_v1))\n");
    text("cerune-tcp-abi-v1 status=1 node=", out);
    out.push_str("    (call $cerune_error_number (local.get $node))\n    (if (i64.ne (local.get $source) (i64.const 0)) (then\n");
    text(" file=", out);
    out.push_str("    (call $cerune_error_number (local.get $source))))\n");
    text(" bytes=", out);
    out.push_str("    (call $cerune_error_number (local.get $start))\n");
    text("..", out);
    out.push_str("    (call $cerune_error_number (local.get $end))\n");
    text("\n", out);
    out.push_str("    unreachable)\n");
}
