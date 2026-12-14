; Windows x64 passes both aggregates through pointers to caller copies.
declare i32 @cerune_tcp_v1_create(i64, ptr, ptr)
declare i32 @cerune_tcp_v1_capacity(ptr, i64, ptr, i64, ptr)
declare i32 @cerune_tcp_v1_execute(ptr, i64, ptr, i64, ptr, ptr, ptr, i64, ptr)

define internal i32 @cerune.tcp.create(i64 %target, ptr %data, i64 %length, ptr %out) {
entry:
  %config = alloca %cerune.string, align 8
  %a = insertvalue %cerune.string poison, ptr %data, 0
  %b = insertvalue %cerune.string %a, i64 %length, 1
  store %cerune.string %b, ptr %config
  %status = call i32 @cerune_tcp_v1_create(i64 %target, ptr %config, ptr %out)
  ret i32 %status
}

define internal i32 @cerune.tcp.capacity(ptr %ctx, i64 %op, %cerune.string %name, i64 %count, ptr %out) {
entry:
  %name.copy = alloca %cerune.string, align 8
  store %cerune.string %name, ptr %name.copy
  %status = call i32 @cerune_tcp_v1_capacity(ptr %ctx, i64 %op, ptr %name.copy, i64 %count, ptr %out)
  ret i32 %status
}

define internal i32 @cerune.tcp.execute(ptr %ctx, i64 %op, %cerune.string %name, i64 %count, %cerune.string %send, ptr %site, ptr %received, i64 %capacity, ptr %out) {
entry:
  %name.copy = alloca %cerune.string, align 8
  store %cerune.string %name, ptr %name.copy
  %send.copy = alloca %cerune.string, align 8
  store %cerune.string %send, ptr %send.copy
  %origin.copy = alloca %cerune.host.origin, align 8
  %origin = load %cerune.host.origin, ptr %site
  store %cerune.host.origin %origin, ptr %origin.copy
  %status = call i32 @cerune_tcp_v1_execute(ptr %ctx, i64 %op, ptr %name.copy, i64 %count, ptr %send.copy, ptr %origin.copy, ptr %received, i64 %capacity, ptr %out)
  ret i32 %status
}
