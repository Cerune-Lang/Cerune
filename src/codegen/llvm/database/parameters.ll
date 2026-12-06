
define internal ptr @cerune.db.encode.blob.@ID@(%cerune.array %array, ptr %failure) {
entry:
  %length = call i64 @cerune.array.length(%cerune.array %array)
  %src = call ptr @cerune.db.data(%cerune.array %array)
  %bytes = call ptr @cerune.db.storage(i64 %length, i64 1, ptr %failure)
  br label %loop
loop:
  %i = phi i64 [0,%entry], [%next,%copy]
  %end = icmp eq i64 %i, %length
  br i1 %end, label %done, label %copy
copy:
  %elem = getelementptr i64, ptr %src, i64 %i
  %wide = load i64, ptr %elem
  %v = trunc i64 %wide to i8
  %byte = getelementptr i8, ptr %bytes, i64 %i
  store i8 %v, ptr %byte
  %next = add i64 %i, 1
  br label %loop
done:
  ret ptr %bytes
}
define internal %cerune.db.row @cerune.db.parameters.@ID@(%cerune.array %array, ptr %failure) {
entry:
  %n = call i64 @cerune.array.length(%cerune.array %array)
  %src = call ptr @cerune.db.data(%cerune.array %array)
  %cells = call ptr @cerune.db.storage(i64 %n, i64 ptrtoint (ptr getelementptr (%cerune.db.cell, ptr null, i64 1) to i64), ptr %failure)
  br label %loop
loop:
  %i = phi i64 [0,%entry], [%next,%store]
  %end = icmp eq i64 %i, %n
  br i1 %end, label %done, label %encode
encode:
  %value.slot = getelementptr @VAL@, ptr %src, i64 %i
  %value = load @VAL@, ptr %value.slot
  %tag = extractvalue @VAL@ %value, @TAG@
  %tag32 = trunc i64 %tag to i32
  %integer = extractvalue @VAL@ %value, @INT@
  %real = extractvalue @VAL@ %value, @REAL@
  %text = extractvalue @VAL@ %value, @TEXT@
  %blob = icmp eq i64 %tag, 4
  br i1 %blob, label %bytes, label %store
bytes:
  %array.value = extractvalue @VAL@ %value, @BLOB@
  %length = call i64 @cerune.array.length(%cerune.array %array.value)
  %data = call ptr @cerune.db.encode.blob.@ID@(%cerune.array %array.value, ptr %failure)
  %head = insertvalue %cerune.string poison, ptr %data, 0
  %span = insertvalue %cerune.string %head, i64 %length, 1
  br label %store
store:
  %payload = phi %cerune.string [%span,%bytes], [%text,%encode]
  %a = insertvalue %cerune.db.cell poison, i32 %tag32, 0
  %b = insertvalue %cerune.db.cell %a, i64 %integer, 1
  %c = insertvalue %cerune.db.cell %b, double %real, 2
  %d = insertvalue %cerune.db.cell %c, %cerune.string %payload, 3
  %slot = getelementptr %cerune.db.cell, ptr %cells, i64 %i
  store %cerune.db.cell %d, ptr %slot
  %next = add i64 %i, 1
  br label %loop
done:
  %p = insertvalue %cerune.db.row poison, ptr %cells, 0
  %result = insertvalue %cerune.db.row %p, i64 %n, 1
  ret %cerune.db.row %result
}
define internal ptr @cerune.db.statements.@ID@(%cerune.array %array, ptr %failure) {
entry:
  %n = call i64 @cerune.array.length(%cerune.array %array)
  %src = call ptr @cerune.db.data(%cerune.array %array)
  %statements = call ptr @cerune.db.storage(i64 %n, i64 ptrtoint (ptr getelementptr (%cerune.db.statement, ptr null, i64 1) to i64), ptr %failure)
  br label %loop
loop:
  %i = phi i64 [0,%entry], [%next,%copy]
  %end = icmp eq i64 %i, %n
  br i1 %end, label %done, label %copy
copy:
  %stmt.slot = getelementptr @STMT@, ptr %src, i64 %i
  %stmt = load @STMT@, ptr %stmt.slot
  %sql = extractvalue @STMT@ %stmt, @SQL@
  %arguments = extractvalue @STMT@ %stmt, @PARAMS@
  %params = call %cerune.db.row @cerune.db.parameters.@ID@(%cerune.array %arguments, ptr %failure)
  %head = insertvalue %cerune.db.statement poison, %cerune.string %sql, 0
  %result = insertvalue %cerune.db.statement %head, %cerune.db.row %params, 1
  %slot = getelementptr %cerune.db.statement, ptr %statements, i64 %i
  store %cerune.db.statement %result, ptr %slot
  %next = add i64 %i, 1
  br label %loop
done:
  ret ptr %statements
}
