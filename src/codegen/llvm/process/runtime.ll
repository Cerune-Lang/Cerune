%cerune.process.bytes = type { ptr, i64 }
%cerune.process.request = type { i64, i64, %cerune.process.bytes, ptr, i64, %cerune.process.bytes, i64, i64, i64, i64, i64, i64, i64 }
@cerune.process.context = internal global ptr null
declare i32 @cerune_process_v1_prepare(ptr, ptr)
declare i32 @cerune_process_v1_execute(ptr, i64)
declare i32 @cerune_process_v1_report(ptr, ptr, i64)
declare i32 @cerune_process_v1_copy(ptr, i64, i64, ptr, i64, ptr)
declare i32 @cerune_process_v1_release(ptr)
declare i32 @cerune_process_v1_destroy(ptr)

define internal void @cerune.process.check(i32 %status, i32 %expected, ptr %origin) {
entry:
  %ok = icmp eq i32 %status, %expected
  br i1 %ok, label %done, label %fail
fail:
  call void @cerune.process.fail(i32 %status, ptr %origin)
  unreachable
done:
  ret void
}
