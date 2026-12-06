define internal void @cerune.db.fail(ptr %reason, ptr %site) noreturn {
entry:
  call i32 @fflush(ptr null)
  %text = alloca [512 x i8]
  %origin.slot = getelementptr %cerune.db.site, ptr %site, i32 0, i32 2
  %origin = load ptr, ptr %origin.slot
  %n = call i32 (ptr, i64, ptr, ...) @snprintf(ptr %text,i64 512,ptr @cerune.db.format,ptr %reason,ptr %origin)
  %positive = icmp sgt i32 %n, 0
  %fits = icmp ult i32 %n, 512
  %bounded = select i1 %fits, i32 %n, i32 511
  %count = select i1 %positive, i32 %bounded, i32 0
  @WRITE@
  call void @_Exit(i32 1)
  unreachable
}
