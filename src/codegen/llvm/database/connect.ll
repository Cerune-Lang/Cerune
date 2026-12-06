define internal void @cerune.db.connect(ptr %path) {
entry:
  %absent = icmp eq ptr %path, null
  br i1 %absent, label %done, label %open
open:
  %file = call ptr @@OPEN@(ptr %path, ptr @cerune.process.mode)
  %missing = icmp eq ptr %file, null
  br i1 %missing, label %fail, label %allocate
allocate:
  %bytes = call ptr @malloc(i64 65537)
  %null = icmp eq ptr %bytes, null
  br i1 %null, label %close, label %read
close:
  call i32 @fclose(ptr %file)
  br label %fail
read:
  %size = call i64 @fread(ptr %bytes, i64 1, i64 65537, ptr %file)
  %io = call i32 @ferror(ptr %file)
  %closed = call i32 @fclose(ptr %file)
  %err = or i32 %io, %closed
  %io.failed = icmp ne i32 %err, 0
  %large = icmp ugt i64 %size, 65536
  %bad = or i1 %io.failed, %large
  br i1 %bad, label %free, label %connect
connect:
  @OPEN_DB@
  call void @free(ptr %bytes)
  %ok = icmp eq i32 %status, 0
  br i1 %ok, label %done, label %fail
free:
  call void @free(ptr %bytes)
  br label %fail
fail:
  call void @cerune.process.startup_failed(ptr @cerune.process.configure, ptr @cerune.db.invalid.config)
  unreachable
done:
  ret void
}
