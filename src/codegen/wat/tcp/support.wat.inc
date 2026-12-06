  (global $cerune_tcp_started (mut i32) (i32.const 0))
  (func $cerune_tcp_start
    (if (global.get $cerune_tcp_started) (then unreachable))
    (global.set $cerune_tcp_started (i32.const 1)))
  ;; Transfer packed scalar chunks. Only the generated module addresses linear memory.
  (func $cerune_tcp_chunks (param $data i32) (param $len i64) (param $stride i32) (result i32)
    (local $status i32) (local $bits i64) (local $n i32)
    (block $done (loop $bytes
      (br_if $done (i64.eqz (local.get $len)))
      (local.set $bits (i64.or (local.get $bits)
        (i64.shl (i64.load8_u (local.get $data)) (i64.extend_i32_u (i32.mul (local.get $n) (i32.const 8))))))
      (local.set $data (i32.add (local.get $data) (local.get $stride)))
      (local.set $len (i64.sub (local.get $len) (i64.const 1)))
      (local.set $n (i32.add (local.get $n) (i32.const 1)))
      (if (i32.or (i64.eqz (local.get $len)) (i32.eq (local.get $n) (i32.const 8))) (then
        (local.set $status (call $tcp_chunk_v1 (local.get $bits) (local.get $n)))
        (if (local.get $status) (then (return (local.get $status))))
        (local.set $bits (i64.const 0)) (local.set $n (i32.const 0))))
      (br $bytes)))
    (i32.const 0))

  (func $cerune_tcp_copy (param $array i32) (param $len i64) (result i32)
    (local $offset i64) (local $bits i64) (local $n i32)
    (block $done (loop $chunks
      (br_if $done (i64.eq (local.get $offset) (local.get $len)))
      (local.set $n (i32.wrap_i64 (i64.sub (local.get $len) (local.get $offset))))
      (if (i32.gt_u (local.get $n) (i32.const 8)) (then (local.set $n (i32.const 8))))
      (local.set $bits (call $tcp_copy_v1 (local.get $offset) (local.get $n)))
      (loop $bytes
        (i64.store (call $cerune_array_element_address (local.get $array) (local.get $offset)) (i64.and (local.get $bits) (i64.const 255)))
        (local.set $bits (i64.shr_u (local.get $bits) (i64.const 8)))
        (local.set $offset (i64.add (local.get $offset) (i64.const 1)))
        (local.set $n (i32.sub (local.get $n) (i32.const 1)))
        (br_if $bytes (local.get $n)))
      (if (i64.ne (local.get $bits) (i64.const 0)) (then (return (i32.const 1))))
      (br $chunks)))
    (if (local.get $array) (then
      (i64.store offset=16 (local.get $array) (local.get $len))
      (i64.store offset=24 (local.get $array) (local.get $len))))
    (i32.const 0))
