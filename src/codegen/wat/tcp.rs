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
        Operation::Receive
        | Operation::ReceiveExact
        | Operation::HttpsGet
        | Operation::Transfer
        | Operation::Close => " (param $count i64)",
        _ => "",
    };
    write!(
        out,
        "  (func ${name} (param $name i32){params} (param $out i32)"
    )
    .unwrap();
    super::caller::params(out);
    out.push_str("\n    (local $len i64) (local $cap i64) (local $copy i32) (local $array i32) (local $status i32) (local $transferred i64) (local $eof i32) (local $tag i64)\n");
    if !matches!(
        op,
        Operation::Receive
            | Operation::ReceiveExact
            | Operation::HttpsGet
            | Operation::Transfer
            | Operation::Close
    ) {
        out.push_str("    (local $count i64)\n");
    }
    if op == Operation::Send {
        out.push_str("    (local.set $count (call $cerune_array_length (local.get $send)))\n");
    }
    super::caller::fallback(origin, out);
    writeln!(out,"    (local.set $len (i64.load (local.get $name)))\n    ;; Names above the registration limit always select the unregistered result.\n    (if (i64.gt_u (local.get $len) (i64.const {})) (then (local.set $len (i64.const 0))))",crate::runtime::net::MAX_NAME_BYTES).unwrap();
    writeln!(out,"    (call $tcp_begin_v1 (i32.const {}) (local.get $count) (i32.wrap_i64 (local.get $len)) (local.get $node) (local.get $source) (local.get $start) (local.get $end))",op.code()).unwrap();
    out.push_str("    (block $invalid\n      (local.set $status (call $cerune_tcp_chunks (i32.add (local.get $name) (i32.const 8)) (local.get $len) (i32.const 1)))\n");
    chunk_status(origin, out);
    out.push_str("      call $tcp_prepare_v1\n      local.set $copy\n      local.set $cap\n");

    let reading = matches!(
        op,
        Operation::Receive | Operation::ReceiveExact | Operation::HttpsGet
    );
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
    if op.returns_ticket() {
        // For these operations the host returns a ticket in the second scalar.
        out.push_str("      (br_if $invalid (i32.ne (i32.eqz (local.get $status)) (i64.ne (local.get $transferred) (i64.const 0))))\n      (local.set $count (local.get $transferred))\n      (local.set $transferred (i64.const 0))\n");
    } else if op == Operation::Close {
        out.push_str("      (local.set $count (i64.const 0))\n");
    }
    writeln!(out,"      (br_if $invalid (i32.ge_u (local.get $status) (i32.const {})))\n      (br_if $invalid (i64.gt_u (local.get $transferred) (local.get $count)))",STATUS.len()).unwrap();
    if matches!(op, Operation::ReceiveExact | Operation::Send) {
        out.push_str("      (br_if $invalid (i32.and (i32.eqz (local.get $status)) (i32.and (i32.eqz (local.get $eof)) (i64.ne (local.get $transferred) (local.get $count)))))\n");
    }
    if reading {
        out.push_str("      (br_if $invalid (i32.gt_u (local.get $eof) (i32.const 1)))\n      (br_if $invalid (i64.gt_u (local.get $transferred) (local.get $cap)))\n      (br_if $invalid (call $cerune_tcp_copy (local.get $array) (local.get $transferred)))\n");
    } else {
        out.push_str("      (br_if $invalid (local.get $eof))\n");
    }
    let https = op == Operation::HttpsGet;
    if https {
        out.push_str("      (local.set $count (i64.extend_i32_u (call $https_code_v1)))\n      (br_if $invalid (i32.ne (local.get $eof) (i32.eqz (local.get $status))))\n      (br_if $invalid (i32.or (i64.gt_u (local.get $count) (i64.const 599)) (i32.and (i32.or (local.get $eof) (i64.ne (local.get $count) (i64.const 0))) (i64.lt_u (local.get $count) (i64.const 200)))))\n");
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
    let fields: &[(&str, &str, &str)] = if op.returns_ticket() {
        &[("id", "count", "i64")]
    } else {
        &[
            (if https { "code" } else { "requested" }, "count", "i64"),
            ("transferred", "transferred", "i64"),
            (if https { "complete" } else { "eof" }, "eof", "i32"),
            ("bytes", "array", "i32"),
        ]
    };
    for &(field, var, width) in fields {
        writeln!(
            out,
            "      ({width}.store offset={} (local.get $out) (local.get ${var}))",
            path(m, id, &[field]).0
        )
        .unwrap();
    }
    out.push_str("      return)\n    (drop (call $flush_stdout_v1))\n");
    text("cerune-tcp-abi-v1 status=1 node=", out);
    super::caller::diagnostic(out);
    out.push_str("    unreachable)\n");
}
