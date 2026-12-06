
define internal i32 @cerune.db.finish.@ID@(ptr %state) {
entry:
  %count.slot = getelementptr %cerune.db.results, ptr %state, i32 0, i32 1
  %count = load i64, ptr %count.slot
  %out = getelementptr %cerune.db.results, ptr %state, i32 0, i32 3
  %stride = ptrtoint ptr getelementptr (@RESULT@, ptr null, i64 1) to i64
  %code = call i32 @cerune.array.try.allocate(i64 %count, i64 @RESULT_WIDTH@, i64 %stride, ptr %out)
  %success = icmp eq i32 %code, 0
  %nonempty = icmp ne i64 %count, 0
  %copy = and i1 %success, %nonempty
  br i1 %copy, label %transfer, label %done
transfer:
  %src.slot = getelementptr %cerune.db.results, ptr %state, i32 0, i32 2
  %src = load ptr, ptr %src.slot
  %array = load %cerune.array, ptr %out
  %dest = call ptr @cerune.db.data(%cerune.array %array)
  %size = mul i64 %count, %stride
  call ptr @memcpy(ptr %dest, ptr %src, i64 %size)
  call void @cerune.db.initialized(%cerune.array %array, i64 %count)
  br label %done
done:
  ret i32 %code
}
define internal i32 @cerune.db.decode.cell.@ID@(%cerune.db.cell %cell, ptr %out) {
entry:
  %tag = extractvalue %cerune.db.cell %cell, 0
  %wide = zext i32 %tag to i64
  %int = extractvalue %cerune.db.cell %cell, 1
  %real = extractvalue %cerune.db.cell %cell, 2
  %source = extractvalue %cerune.db.cell %cell, 3, 0
  %length = extractvalue %cerune.db.cell %cell, 3, 1
  %a = insertvalue @VAL@ zeroinitializer, i64 %wide, @TAG@
  %b = insertvalue @VAL@ %a, i64 %int, @INT@
  %c = insertvalue @VAL@ %b, double %real, @REAL@
  store @VAL@ %c, ptr %out
  %text = icmp eq i32 %tag, 3
  %n = select i1 %text, i64 %length, i64 0
  %field = getelementptr @VAL@, ptr %out, i32 0, i32 @TEXT@
  %code = call i32 @cerune.string.try.bytes(ptr %source, i64 %n, ptr %field)
  %ok = icmp eq i32 %code, 0
  %blob = icmp eq i32 %tag, 4
  %copy = and i1 %ok, %blob
  br i1 %copy, label %allocate, label %text.done
text.done:
  ret i32 %code
allocate:
  %blob.slot = getelementptr @VAL@, ptr %out, i32 0, i32 @BLOB@
  %array.code = call i32 @cerune.array.try.allocate(i64 %length, i64 8, i64 8, ptr %blob.slot)
  %success = icmp eq i32 %array.code, 0
  br i1 %success, label %prepare, label %fail
fail:
  ret i32 %array.code
prepare:
  %array = load %cerune.array, ptr %blob.slot
  %data = call ptr @cerune.db.data(%cerune.array %array)
  br label %loop
loop:
  %i = phi i64 [0,%prepare], [%next,%byte]
  %end = icmp eq i64 %i, %length
  br i1 %end, label %done, label %byte
byte:
  %p = getelementptr i8, ptr %source, i64 %i
  %x = load i8, ptr %p
  %y = zext i8 %x to i64
  %q = getelementptr i64, ptr %data, i64 %i
  store i64 %y, ptr %q
  %next = add i64 %i, 1
  br label %loop
done:
  call void @cerune.db.initialized(%cerune.array %array, i64 %length)
  ret i32 0
}
define internal i32 @cerune.db.decode.row.@ID@(%cerune.db.row %row, ptr %out) {
entry:
  %n = extractvalue %cerune.db.row %row, 1
  %src = extractvalue %cerune.db.row %row, 0
  %array.slot = getelementptr @ROW@, ptr %out, i32 0, i32 @CELLS@
  %code = call i32 @cerune.array.try.allocate(i64 %n, i64 @VAL_WIDTH@, i64 ptrtoint (ptr getelementptr (@VAL@,ptr null,i64 1) to i64), ptr %array.slot)
  %ok = icmp eq i32 %code, 0
  br i1 %ok, label %prepare, label %failed
failed:
  ret i32 %code
prepare:
  %array = load %cerune.array, ptr %array.slot
  %data = call ptr @cerune.db.data(%cerune.array %array)
  br label %loop
loop:
  %i = phi i64 [0,%prepare], [%next,%advance]
  %end = icmp eq i64 %i,%n
  br i1 %end, label %done, label %cell
cell:
  %p = getelementptr %cerune.db.cell, ptr %src, i64 %i
  %v = load %cerune.db.cell, ptr %p
  %q = getelementptr @VAL@, ptr %data, i64 %i
  %cell.code = call i32 @cerune.db.decode.cell.@ID@(%cerune.db.cell %v, ptr %q)
  %success = icmp eq i32 %cell.code, 0
  br i1 %success, label %advance, label %cell.failed
cell.failed:
  ret i32 %cell.code
advance:
  %next = add i64 %i, 1
  br label %loop
done:
  call void @cerune.db.initialized(%cerune.array %array, i64 %n)
  ret i32 0
}
; SQLite calls this function before committing the current transaction.
define internal i32 @cerune.db.rows.@ID@(ptr %state, i64 %index, ptr %rows, i64 %count) {
entry:
  %prepared.slot = getelementptr %cerune.db.results, ptr %state, i32 0, i32 2
  %prepared = load ptr, ptr %prepared.slot
  %rows.slot = getelementptr @RESULT@, ptr %prepared, i64 %index, i32 @ROWS@
  %code = call i32 @cerune.array.try.allocate(i64 %count, i64 @ROW_WIDTH@, i64 ptrtoint (ptr getelementptr (@ROW@,ptr null,i64 1) to i64), ptr %rows.slot)
  %ok = icmp eq i32 %code, 0
  br i1 %ok, label %prepare, label %failed
prepare:
  %array = load %cerune.array, ptr %rows.slot
  %data = call ptr @cerune.db.data(%cerune.array %array)
  br label %loop
loop:
  %i = phi i64 [0,%prepare], [%next,%advance]
  %end = icmp eq i64 %i, %count
  br i1 %end, label %complete, label %row
row:
  %p = getelementptr %cerune.db.row, ptr %rows, i64 %i
  %v = load %cerune.db.row, ptr %p
  %q = getelementptr @ROW@, ptr %data, i64 %i
  %row.code = call i32 @cerune.db.decode.row.@ID@(%cerune.db.row %v, ptr %q)
  %success = icmp eq i32 %row.code, 0
  br i1 %success, label %advance, label %failed
advance:
  %next = add i64 %i, 1
  br label %loop
complete:
  call void @cerune.db.initialized(%cerune.array %array, i64 %count)
  %completed.slot = getelementptr %cerune.db.results, ptr %state, i32 0, i32 1
  %completed = add i64 %index, 1
  store i64 %completed, ptr %completed.slot
  %requested = load i64, ptr %state
  %last = icmp eq i64 %requested, %completed
  br i1 %last, label %finish, label %done
finish:
  %final.code = call i32 @cerune.db.finish.@ID@(ptr %state)
  %ready = icmp eq i32 %final.code, 0
  br i1 %ready, label %done, label %failed
failed:
  %stop = phi i32 [%code,%entry], [%row.code,%row], [%final.code,%finish]
  %stop.slot = getelementptr %cerune.db.results, ptr %state, i32 0, i32 4
  store i32 %stop, ptr %stop.slot
  %allocation = icmp eq i32 %stop, 14
  %status = select i1 %allocation, i32 2, i32 1
  ret i32 %status
done:
  ret i32 0
}
