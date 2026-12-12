define internal void @cerune.tcp.connect(ptr %path) {
entry:
  %absent = icmp eq ptr %path, null
  br i1 %absent, label %create, label %open
open:
  %file = call ptr @@OPEN@(ptr %path, ptr @cerune.process.mode)
  %missing = icmp eq ptr %file, null
  br i1 %missing, label %open.failed, label %allocate
allocate:
  %data = call ptr @malloc(i64 65537)
  %null = icmp eq ptr %data, null
  br i1 %null, label %alloc.failed, label %read
read:
  %n = call i64 @fread(ptr %data, i64 1, i64 65537, ptr %file)
  %error = call i32 @ferror(ptr %file)
  %closed = call i32 @fclose(ptr %file)
  %errors = or i32 %error, %closed
  %bad = icmp ne i32 %errors, 0
  br i1 %bad, label %read.failed, label %size
size:
  %excess = icmp ugt i64 %n, 65536
  br i1 %excess, label %large, label %check.empty
check.empty:
  %empty = icmp eq i64 %n, 0
  br i1 %empty, label %invalid, label %create
create:
  %bytes = phi ptr [null, %entry], [%data, %check.empty]
  %len = phi i64 [0, %entry], [%n, %check.empty]
  %status = call i32 @cerune.tcp.create(i64 @TARGET@, ptr %bytes, i64 %len, ptr @cerune.tcp.context)
  call void @free(ptr %bytes)
  %bad.config = icmp eq i32 %status, 2
  br i1 %bad.config, label %invalid.config, label %done
done:
  call void @cerune.tcp.check(i32 %status, ptr @cerune.tcp.host)
  ret void
alloc.failed:
  call i32 @fclose(ptr %file)
  br label %failed
open.failed:
  br label %failed
read.failed:
  call void @free(ptr %data)
  br label %failed
large:
  call void @free(ptr %data)
  br label %failed
invalid:
  call void @free(ptr %data)
  br label %invalid.config
invalid.config:
  br label %failed
failed:
  %code = phi ptr [@cerune.tcp.allocation-failed, %alloc.failed], [@cerune.tcp.open-config, %open.failed], [@cerune.tcp.read-config, %read.failed], [@cerune.tcp.config-too-large, %large], [@cerune.tcp.invalid-config, %invalid.config]
  call void @cerune.tcp.startup_failed(ptr @cerune.process.configure, ptr %code)
  unreachable
}
