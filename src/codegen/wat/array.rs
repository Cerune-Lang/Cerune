//! 共通IRの配列所有命令を非公開Wasm memoryへ具体化します。
//! header: next/free/i64 refs/initialized/length/logical bytes/stride/block payload bytes/reserved slots (64 bytes)。
//! refs=0でも要素の逆順解放中は生存し、ArrayFreeで初めて再利用可能にします。
use super::ir::{Instruction, Origin};
use crate::runtime::FailureCode;
use std::fmt::Write;

pub(super) fn support(
    limit: u64,
    start: usize,
    owns_cursor: bool,
    fixed_field_views: bool,
) -> String {
    let cursor = if owns_cursor {
        format!("  (global $cerune_heap_end (mut i64) (i64.const {start}))\n")
    } else {
        String::new()
    };
    // Live heap arrays have a zero free flag at +4. Only a fixed field view
    // needs to adjust the data address away from the end of its header.
    let data = if fixed_field_views {
        "(i32.add (i32.add (local.get $p) (i32.const 64)) (i32.load offset=4 (local.get $p)))"
    } else {
        "(i32.add (local.get $p) (i32.const 64))"
    };
    cursor
        + &SOURCE
            .replace("@LIMIT@", &limit.to_string())
            .replace("@DATA@", data)
}

pub(super) fn checked(
    instruction: &Instruction,
    origin: Origin,
    name: &str,
    out: &mut super::trace::WatText,
) {
    match instruction {
        Instruction::ArrayReserve { width, stride }
        | Instruction::ArrayAllocate { width, stride } => {
            let reserve = matches!(instruction, Instruction::ArrayReserve { .. });
            let source_param = if reserve { "(param $old i32) " } else { "" };
            writeln!(out, "  (func \u{24}{name} {source_param}(param $length i64) (result i32)\n    (local $value i32) (local $error i32)").unwrap();
            super::failure::emit_if(
                "    local.get $length\n    i64.const 0\n    i64.lt_s\n",
                FailureCode::ArrayLengthOutOfRange,
                origin,
                out,
            );
            if reserve {
                out.push_str("    local.get $old\n");
            }
            let helper = if reserve { "reserve" } else { "allocate" };
            writeln!(out, "    local.get $length\n    i64.const {width}\n    i64.const {stride}\n    call $cerune_array_{helper}\n    local.set $error\n    local.set $value").unwrap();
            for (number, code) in [
                (1, FailureCode::AllocationSizeOverflow),
                (2, FailureCode::AllocationLimitExceeded),
                (3, FailureCode::AllocationFailed),
            ] {
                super::failure::emit_if(
                    &format!("    local.get $error\n    i32.const {number}\n    i32.eq\n"),
                    code,
                    origin,
                    out,
                );
            }
            out.push_str("    local.get $value\n  )\n");
        }
        Instruction::ArrayAddress => {
            writeln!(
                out,
                "  (func \u{24}{name} (param $owner i32) (param $index i64) (result i32)"
            )
            .unwrap();
            super::failure::emit_if(
                "    (i32.or (i64.lt_s (local.get $index) (i64.const 0))\n      (i64.ge_s (local.get $index) (call $cerune_array_length (local.get $owner))))\n",
                FailureCode::ArrayIndexOutOfBounds,
                origin,
                out,
            );
            out.push_str("    (if (i64.ge_u (local.get $index) (i64.load offset=16 (local.get $owner))) (then unreachable))\n    (call $cerune_array_element_address (local.get $owner) (local.get $index))\n  )\n");
        }
        Instruction::ArrayIndexCheck => {
            writeln!(
                out,
                "  (func ${name} (param $length i64) (param $index i64)"
            )
            .unwrap();
            super::failure::emit_if(
                "    (i32.or (i64.lt_s (local.get $index) (i64.const 0)) (i64.ge_s (local.get $index) (local.get $length)))\n",
                FailureCode::ArrayIndexOutOfBounds,
                origin,
                out,
            );
            out.push_str("  )\n");
        }
        Instruction::ArrayRangeCheck => {
            writeln!(
                out,
                "  (func \u{24}{name} (param $length i64) (param $start i64) (param $end i64)"
            )
            .unwrap();
            super::failure::emit_if(
                "    (i32.or (i64.lt_s (local.get $start) (i64.const 0))\n      (i32.or (i64.lt_s (local.get $end) (local.get $start)) (i64.gt_s (local.get $end) (local.get $length))))\n",
                FailureCode::ArrayRangeOutOfBounds,
                origin,
                out,
            );
            out.push_str("  )\n");
        }
        _ => unreachable!(),
    }
}

const SOURCE: &str = r#"
  (global $cerune_array_head (mut i32) (i32.const 0))
  (global $cerune_array_live (mut i64) (i64.const 0))
  (func $cerune_array_allocate (param $length i64) (param $width i64) (param $stride i64) (result i32 i32)
    (call $cerune_array_allocate_with_credit (local.get $length) (local.get $width) (local.get $stride) (i64.const 0)))
  (func $cerune_array_allocate_with_credit (param $length i64) (param $width i64) (param $stride i64) (param $credit i64) (result i32 i32)
    (local $bytes i64) (local $physical i64) (local $size i64)
    (local $end i64) (local $pages i64) (local $p i32)
    ;; i32へ狭める前に論理サイズとWasm32の物理サイズを検査します。
    (if (i64.lt_s (local.get $length) (i64.const 0))
      (then (return (i32.const 0) (i32.const 1))))
    (if (i64.eqz (local.get $length))
      (then (return (i32.const 0) (i32.const 0))))
    (if (i32.or
          (i64.gt_u (local.get $width) (i64.div_u (i64.const 9223372036854775807) (local.get $length)))
          (i64.gt_u (local.get $stride) (i64.div_u (i64.const 4294967224) (local.get $length))))
      (then (return (i32.const 0) (i32.const 1))))
    (local.set $bytes (i64.mul (local.get $length) (local.get $width)))
    (local.set $physical (i64.mul (local.get $length) (local.get $stride)))
    (if (i64.gt_u (local.get $bytes) (i64.add (i64.sub (i64.const @LIMIT@) (global.get $cerune_array_live)) (local.get $credit)))
      (then (return (i32.const 0) (i32.const 2))))
    (local.set $p (global.get $cerune_array_head))
    (block $found
      (loop $search
        (br_if $found (i32.eqz (local.get $p)))
        (br_if $found (i32.and (i32.load offset=4 (local.get $p))
            (i64.ge_u (i64.load offset=48 (local.get $p)) (local.get $physical))))
        (local.set $p (i32.load (local.get $p)))
        (br $search)))
    (if (i32.eqz (local.get $p))
      (then
        (local.set $size (i64.and (i64.add (local.get $physical) (i64.const 71)) (i64.const -8)))
        (local.set $end (i64.add (global.get $cerune_heap_end) (local.get $size)))
        (if (i64.gt_u (local.get $end) (i64.const 4294967296))
          (then (return (i32.const 0) (i32.const 3))))
        (local.set $pages (i64.div_u (i64.add (local.get $end) (i64.const 65535)) (i64.const 65536)))
        (if (i64.gt_u (local.get $pages) (i64.extend_i32_u (memory.size)))
          (then
            (if (i32.eq (memory.grow (i32.wrap_i64 (i64.sub (local.get $pages) (i64.extend_i32_u (memory.size))))) (i32.const -1))
              (then (return (i32.const 0) (i32.const 3))))))
        (local.set $p (i32.wrap_i64 (global.get $cerune_heap_end)))
        (global.set $cerune_heap_end (local.get $end))
        (i32.store (local.get $p) (global.get $cerune_array_head))
        (global.set $cerune_array_head (local.get $p))
        (i64.store offset=48 (local.get $p) (i64.sub (local.get $size) (i64.const 64)))))
    (i32.store offset=4 (local.get $p) (i32.const 0))
    (i64.store offset=8 (local.get $p) (i64.const 1))
    (i64.store offset=16 (local.get $p) (i64.const 0))
    (i64.store offset=24 (local.get $p) (local.get $length))
    (i64.store offset=56 (local.get $p) (local.get $length))
    (i64.store offset=32 (local.get $p) (local.get $bytes))
    (i64.store offset=40 (local.get $p) (local.get $stride))
    (global.set $cerune_array_live (i64.add (i64.sub (global.get $cerune_array_live) (local.get $credit)) (local.get $bytes)))
    (local.get $p) (i32.const 0))
  (func $cerune_array_reserve (param $old i32) (param $total i64) (param $width i64) (param $stride i64) (result i32 i32)
    (local $credit i64) (local $length i64) (local $new i32) (local $error i32)
    (if (i64.le_u (local.get $total) (call $cerune_array_capacity (local.get $old)))
      (then (return (local.get $old) (i32.const 0))))
    (if (local.get $old) (then (local.set $credit (i64.load offset=32 (local.get $old)))))
    (call $cerune_array_allocate_with_credit (local.get $total) (local.get $width) (local.get $stride) (local.get $credit))
    local.set $error local.set $new
    (if (local.get $error) (then (return (i32.const 0) (local.get $error))))
    (if (local.get $old) (then
      (local.set $length (call $cerune_array_length (local.get $old)))
      (memory.copy (call $cerune_array_element_address (local.get $new) (i64.const 0))
        (call $cerune_array_element_address (local.get $old) (i64.const 0))
        (i32.wrap_i64 (i64.mul (local.get $length) (local.get $stride))))
      (i64.store offset=8 (local.get $old) (i64.const 0))
      (i64.store offset=32 (local.get $old) (i64.const 0))
      (call $cerune_array_free (local.get $old))))
    (i64.store offset=16 (local.get $new) (local.get $length))
    (i64.store offset=24 (local.get $new) (local.get $length))
    (local.get $new) (i32.const 0))
  (func $cerune_array_length (param $p i32) (result i64)
    (if (result i64) (i32.eqz (local.get $p))
      (then (i64.const 0)) (else (i64.load offset=24 (local.get $p)))))
  (func $cerune_array_capacity (param $p i32) (result i64)
    (if (result i64) (i32.eqz (local.get $p))
      (then (i64.const 0)) (else (i64.load offset=56 (local.get $p)))))
  (func $cerune_array_element_address (param $p i32) (param $index i64) (result i32)
    (i32.add @DATA@
      (i32.wrap_i64 (i64.mul (local.get $index) (i64.load offset=40 (local.get $p))))))
  (func $cerune_array_open_slot (param $p i32)
    (if (i64.ge_u (call $cerune_array_length (local.get $p)) (call $cerune_array_capacity (local.get $p))) (then unreachable))
    (i64.store offset=24 (local.get $p) (i64.add (i64.load offset=24 (local.get $p)) (i64.const 1))))
  (func $cerune_array_init_address (param $p i32) (result i32)
    (if (i32.eqz (local.get $p)) (then unreachable))
    (if (i64.ge_u (i64.load offset=16 (local.get $p)) (i64.load offset=24 (local.get $p))) (then unreachable))
    (call $cerune_array_element_address (local.get $p) (i64.load offset=16 (local.get $p))))
  (func $cerune_array_initialized (param $p i32)
    (i64.store offset=16 (local.get $p) (i64.add (i64.load offset=16 (local.get $p)) (i64.const 1))))
  (func $cerune_array_retain (param $p i32)
    (local $refs i64)
    (if (i32.eqz (local.get $p)) (then return))
    (local.set $refs (i64.load offset=8 (local.get $p)))
    (if (i32.or (i64.eqz (local.get $refs)) (i64.eq (local.get $refs) (i64.const -1))) (then unreachable))
    (i64.store offset=8 (local.get $p) (i64.add (local.get $refs) (i64.const 1))))
  (func $cerune_array_release_owner (param $p i32) (result i32)
    (local $refs i64)
    (if (i32.eqz (local.get $p)) (then (return (i32.const 1))))
    (local.set $refs (i64.load offset=8 (local.get $p)))
    (if (i64.eqz (local.get $refs)) (then unreachable))
    (local.set $refs (i64.sub (local.get $refs) (i64.const 1)))
    (i64.store offset=8 (local.get $p) (local.get $refs))
    (i64.eqz (local.get $refs)))
  (func $cerune_array_free (param $p i32)
    (if (i32.eqz (local.get $p)) (then return))
    (if (i32.or (i64.ne (i64.load offset=8 (local.get $p)) (i64.const 0))
          (i32.load offset=4 (local.get $p))) (then unreachable))
    (global.set $cerune_array_live (i64.sub (global.get $cerune_array_live) (i64.load offset=32 (local.get $p))))
    (i32.store offset=4 (local.get $p) (i32.const 1)))
"#;
