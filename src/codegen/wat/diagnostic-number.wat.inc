  (func $cerune_error_number (param $n i64)
    (if (i64.ge_u (local.get $n) (i64.const 10))
      (then (call $cerune_error_number (i64.div_u (local.get $n) (i64.const 10)))))
    (call $write_error_byte (i32.add (i32.wrap_i64 (i64.rem_u (local.get $n) (i64.const 10))) (i32.const 48))))
