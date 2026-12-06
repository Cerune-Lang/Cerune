; Reserve the Cerune array before consuming input from the socket.
%cerune.tcp.origin = type { i64, i64, i64, i64 }
%cerune.tcp.site = type { %cerune.tcp.origin, ptr }
%cerune.tcp.result = type { i64, i64, i64, i64 }
@cerune.tcp.context = internal global ptr null
declare void @cerune_tcp_v1_destroy(ptr)

define internal void @cerune.tcp.check(i32 %status, ptr %origin) {
entry:
  %ok = icmp eq i32 %status, 0
  br i1 %ok, label %done, label %fail
fail:
  call void @cerune.tcp.fail(i32 %status, ptr %origin)
  unreachable
done:
  ret void
}

define internal %cerune.array @cerune.tcp.perform(i64 %op, %cerune.string %name, i64 %count, %cerune.array %send, ptr %site, ptr %origin, ptr %failure, ptr %result) {
entry:
  %ctx = load ptr, ptr @cerune.tcp.context
  %size = alloca i64
  %queried = call i32 @cerune.tcp.capacity(ptr %ctx, i64 %op, %cerune.string %name, i64 %count, ptr %size)
  call void @cerune.tcp.check(i32 %queried, ptr %origin)
  %capacity = load i64, ptr %size
  %array = call %cerune.array @cerune.array.allocate.elements(i64 %capacity, i64 8, i64 8, ptr %failure)
  %received = call ptr @cerune.array.data(%cerune.array %array)
  %sent = call ptr @cerune.array.pack.bytes(%cerune.array %send, ptr %failure)
  %send.len = call i64 @cerune.array.length(%cerune.array %send)
  %bytes.ptr = insertvalue %cerune.string poison, ptr %sent, 0
  %bytes = insertvalue %cerune.string %bytes.ptr, i64 %send.len, 1
  %status = call i32 @cerune.tcp.execute(ptr %ctx, i64 %op, %cerune.string %name, i64 %count, %cerune.string %bytes, ptr %site, ptr %received, i64 %capacity, ptr %result)
  call void @free(ptr %sent)
  call void @cerune.tcp.check(i32 %status, ptr %origin)
@TRACE@  %transferred.ptr = getelementptr %cerune.tcp.result, ptr %result, i32 0, i32 2
  %transferred = load i64, ptr %transferred.ptr
  %some = icmp eq i64 %op, 3
  %exact = icmp eq i64 %op, 4
  %reading = or i1 %some, %exact
  %length = select i1 %reading, i64 %transferred, i64 0
  %fits = icmp ule i64 %length, %capacity
  br i1 %fits, label %loop, label %invalid
invalid:
  call void @cerune.tcp.fail(i32 1, ptr %origin)
  unreachable
loop:
  %remaining = phi i64 [%length, %entry], [%i, %expand]
  %done = icmp eq i64 %remaining, 0
  br i1 %done, label %finish, label %expand
expand:
  ; Widen backwards so the unread packed bytes survive each store.
  %i = sub i64 %remaining, 1
  %from = getelementptr i8, ptr %received, i64 %i
  %byte = load i8, ptr %from
  %wide = zext i8 %byte to i64
  %to = getelementptr i64, ptr %received, i64 %i
  store i64 %wide, ptr %to
  br label %loop
finish:
  %owner = extractvalue %cerune.array %array, 0
  %owned = icmp ne ptr %owner, null
  br i1 %owned, label %initialize, label %return
initialize:
  %initialized = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 3
  store i64 %length, ptr %initialized
  br label %return
return:
  call void @cerune.array.set.length(%cerune.array %array, i64 %length)
  ret %cerune.array %array
}
