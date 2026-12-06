
define internal @FAILURE@ @cerune.db.failure.@ID@(%cerune.db.failure %v) {
entry:
  %flag = extractvalue %cerune.db.failure %v, 0
  %present = icmp ne i32 %flag, 0
  %phase = extractvalue %cerune.db.failure %v, 1
  %reason = extractvalue %cerune.db.failure %v, 2
  %denied = extractvalue %cerune.db.failure %v, 3
  %index = extractvalue %cerune.db.failure %v, 4
  %code = extractvalue %cerune.db.failure %v, 5
  %a = insertvalue @FAILURE@ zeroinitializer, i1 %present, @PRESENT@
  %b = insertvalue @FAILURE@ %a, %cerune.string %phase, @PHASE@
  %c = insertvalue @FAILURE@ %b, %cerune.string %reason, @REASON@
  %d = insertvalue @FAILURE@ %c, i64 %index, @INDEX@
  %e = insertvalue @FAILURE@ %d, i64 %code, @CODE@
  %f = insertvalue @FAILURE@ %e, %cerune.string %denied, @DENIED@
  ret @FAILURE@ %f
}
define internal @RET@ @cerune.db.run.@ID@(@REQ@ %request, ptr %caller, ptr %fallback) {
entry:
  %has.caller = icmp ne ptr %caller, null
  %site = select i1 %has.caller, ptr %caller, ptr %fallback
  %failure.slot = getelementptr %cerune.db.site, ptr %site, i32 0, i32 1
  %failure = load ptr, ptr %failure.slot
  %db = load ptr, ptr @cerune.db.context
  %missing = icmp eq ptr %db, null
  br i1 %missing, label %unconfigured, label %prepare
unconfigured:
  call void @cerune.db.fail(ptr @cerune.db.missing, ptr %site)
  unreachable
prepare:
  %batch = extractvalue @REQ@ %request, @STATEMENTS@
  %count = call i64 @cerune.array.length(%cerune.array %batch)
  %finish = extractvalue @REQ@ %request, @FINISH@, 0
  %mode = trunc i64 %finish to i32
  %input = call ptr @cerune.db.statements.@ID@(%cerune.array %batch, ptr %failure)
  %temporary = call ptr @cerune.db.storage(i64 %count, i64 ptrtoint (ptr getelementptr (@RESULT@,ptr null,i64 1) to i64), ptr %failure)
  %state = alloca %cerune.db.results
  %a = insertvalue %cerune.db.results zeroinitializer, i64 %count, 0
  %b = insertvalue %cerune.db.results %a, ptr %temporary, 2
  store %cerune.db.results %b, ptr %state
  %out = alloca %cerune.db.outcome
  ; The public ABI receives the four numeric source coordinates by value.
  %origin.copy = alloca %cerune.db.origin, align 8
  %origin = load %cerune.db.origin, ptr %site
  store %cerune.db.origin %origin, ptr %origin.copy
  %status = call i32 @cerune_db_v1_run(ptr %db, ptr %input, i64 %count, i32 %mode, @ORIGIN_ARG@ %origin.copy, ptr %state, ptr @cerune.db.rows.@ID@, ptr %out)
  call void @cerune.db.release(ptr %input, i64 %count)
  switch i32 %status, label %invalid [i32 0, label %guest i32 2, label %allocation]
invalid:
  call void @cerune.db.fail(ptr @cerune.db.contract, ptr %site)
  unreachable
allocation:
  call void @cerune.runtime.fail(ptr %failure, i64 14)
  unreachable
guest:
@TRACE@  %state.value = load %cerune.db.results, ptr %state
  %code = extractvalue %cerune.db.results %state.value, 4
  %fault = icmp ne i32 %code, 0
  br i1 %fault, label %stop, label %reported
reported:
  %completed = extractvalue %cerune.db.results %state.value, 1
  %partial = icmp ult i64 %completed, %count
  br i1 %partial, label %prefix, label %result
prefix:
  %prefix.code = call i32 @cerune.db.finish.@ID@(ptr %state)
  %ok = icmp eq i32 %prefix.code, 0
  br i1 %ok, label %result, label %stop
stop:
  %stop.code = phi i32 [%code,%guest], [%prefix.code,%prefix]
  %wide = zext i32 %stop.code to i64
  call void @cerune.runtime.fail(ptr %failure, i64 %wide)
  unreachable
result:
  call void @free(ptr %temporary)
  %host = load %cerune.db.outcome, ptr %out
  %tx = extractvalue %cerune.db.outcome %host, 0
  %transaction = zext i32 %tx to i64
  %err = extractvalue %cerune.db.outcome %host, 1
  %rollback = extractvalue %cerune.db.outcome %host, 2
  %sql.error = call @FAILURE@ @cerune.db.failure.@ID@(%cerune.db.failure %err)
  %rollback.error = call @FAILURE@ @cerune.db.failure.@ID@(%cerune.db.failure %rollback)
  %results.slot = getelementptr %cerune.db.results, ptr %state, i32 0, i32 3
  %results = load %cerune.array, ptr %results.slot
  %r1 = insertvalue @RET@ zeroinitializer, i64 %transaction, @TX@, 0
  %r2 = insertvalue @RET@ %r1, %cerune.array %results, @RESULTS@
  %r3 = insertvalue @RET@ %r2, @FAILURE@ %sql.error, @ERR@
  %r4 = insertvalue @RET@ %r3, @FAILURE@ %rollback.error, @ROLLBACK@
  ret @RET@ %r4
}
