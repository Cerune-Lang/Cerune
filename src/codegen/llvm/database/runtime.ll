; cerune_db_v1.h. All buffers are borrowed until the host call or row callback returns.
%cerune.db.origin = type { i64, i64, i64, i64 }
%cerune.db.site = type { %cerune.db.origin, ptr, ptr }
%cerune.db.cell = type { i32, i64, double, %cerune.string }
%cerune.db.row = type { ptr, i64 }
%cerune.db.statement = type { %cerune.string, %cerune.db.row }
%cerune.db.failure = type { i32, %cerune.string, %cerune.string, %cerune.string, i64, i64 }
%cerune.db.outcome = type { i32, %cerune.db.failure, %cerune.db.failure }
; requested, completed, temporary statement results, final guest array, guest stop code
%cerune.db.results = type { i64, i64, ptr, %cerune.array, i32 }
@cerune.db.context = internal global ptr null
declare void @cerune_db_v1_close(ptr)
define internal ptr @cerune.db.data(%cerune.array %array) {
entry:
  %owner = extractvalue %cerune.array %array, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %zero, label %read
zero:
  ret ptr null
read:
  %data = load ptr, ptr %owner
  ret ptr %data
}
define internal void @cerune.db.initialized(%cerune.array %array, i64 %n) {
entry:
  %owner = extractvalue %cerune.array %array, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %done, label %set
set:
  %slot = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 3
  store i64 %n, ptr %slot
  br label %done
done:
  ret void
}
define internal ptr @cerune.db.storage(i64 %n, i64 %stride, ptr %failure) {
entry:
  %zero = icmp eq i64 %n, 0
  br i1 %zero, label %empty, label %allocate
empty:
  ret ptr null
allocate:
  %p = call ptr @calloc(i64 %n, i64 %stride)
  %bad = icmp eq ptr %p, null
  br i1 %bad, label %failed, label %done
failed:
  call void @cerune.runtime.fail(ptr %failure, i64 14)
  unreachable
done:
  ret ptr %p
}

define internal void @cerune.db.release(ptr %statements, i64 %n) {
entry:
  br label %outer
outer:
  %i = phi i64 [0,%entry], [%more,%next.statement]
  %end = icmp eq i64 %i, %n
  br i1 %end, label %done, label %statement
statement:
  %stmt = getelementptr %cerune.db.statement, ptr %statements, i64 %i, i32 1
  %row = load %cerune.db.row, ptr %stmt
  %cells = extractvalue %cerune.db.row %row, 0
  %count = extractvalue %cerune.db.row %row, 1
  br label %inner
inner:
  %j = phi i64 [0,%statement], [%next,%advance]
  %all = icmp eq i64 %j, %count
  br i1 %all, label %next.statement, label %cell
cell:
  %slot = getelementptr %cerune.db.cell, ptr %cells, i64 %j
  %v = load %cerune.db.cell, ptr %slot
  %tag = extractvalue %cerune.db.cell %v, 0
  %blob = icmp eq i32 %tag, 4
  br i1 %blob, label %bytes, label %advance
bytes:
  %data = extractvalue %cerune.db.cell %v, 3, 0
  call void @free(ptr %data)
  br label %advance
advance:
  %next = add i64 %j, 1
  br label %inner
next.statement:
  call void @free(ptr %cells)
  %more = add i64 %i, 1
  br label %outer
done:
  call void @free(ptr %statements)
  ret void
}
