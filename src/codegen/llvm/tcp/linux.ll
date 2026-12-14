; SysV passes the name in two registers. The remaining aggregates use stack slots.
declare i32 @cerune_tcp_v1_create(i64, ptr, i64, ptr)
declare i32 @cerune_tcp_v1_capacity(ptr, i64, ptr, i64, i64, ptr)
declare i32 @cerune_tcp_v1_execute(ptr, i64, ptr, i64, i64, ptr byval(%cerune.string) align 8, ptr byval(%cerune.host.origin) align 8, ptr, i64, ptr)

define internal i32 @cerune.tcp.create(i64 %target, ptr %data, i64 %length, ptr %out) {
entry:
  %status = call i32 @cerune_tcp_v1_create(i64 %target, ptr %data, i64 %length, ptr %out)
  ret i32 %status
}

define internal i32 @cerune.tcp.capacity(ptr %ctx, i64 %op, %cerune.string %name, i64 %count, ptr %out) {
entry:
  %data = extractvalue %cerune.string %name, 0
  %length = extractvalue %cerune.string %name, 1
  %status = call i32 @cerune_tcp_v1_capacity(ptr %ctx, i64 %op, ptr %data, i64 %length, i64 %count, ptr %out)
  ret i32 %status
}

define internal i32 @cerune.tcp.execute(ptr %ctx, i64 %op, %cerune.string %name, i64 %count, %cerune.string %send, ptr %site, ptr %received, i64 %capacity, ptr %out) {
entry:
  %data = extractvalue %cerune.string %name, 0
  %length = extractvalue %cerune.string %name, 1
  %send.copy = alloca %cerune.string, align 8
  store %cerune.string %send, ptr %send.copy
  %status = call i32 @cerune_tcp_v1_execute(ptr %ctx, i64 %op, ptr %data, i64 %length, i64 %count, ptr byval(%cerune.string) align 8 %send.copy, ptr byval(%cerune.host.origin) align 8 %site, ptr %received, i64 %capacity, ptr %out)
  ret i32 %status
}
