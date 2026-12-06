define internal void @cerune.process.startup_failed(ptr %phase, ptr %code) noreturn {
entry:
  %text = alloca [512 x i8]
  %length = call i32 (ptr, i64, ptr, ...) @snprintf(ptr %text, i64 512, ptr @cerune.process.startup.format, ptr %phase, ptr %code)
  %positive = icmp sgt i32 %length, 0
  %fits = icmp ult i32 %length, 512
  %bounded = select i1 %fits, i32 %length, i32 511
  %count = select i1 %positive, i32 %bounded, i32 0
@WRITE@
  call void @_Exit(i32 1)
  unreachable
}
