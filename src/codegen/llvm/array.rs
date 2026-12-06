//! LLVMの領域管理プリミティブ。深いコピー・逆順の要素解放は共通IRが担当します。
pub(super) fn support(limit: u64) -> String {
    let mut source = SOURCE.replace("@LIMIT@", &limit.to_string());
    source.push_str(RANGE_CHECK);
    source.push_str(ARRAY_ACCESS);
    source
}
const SOURCE: &str = r#"
@cerune.array.live = internal global i64 0
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64)
define internal %cerune.array @cerune.array.allocate.elements(i64 %length, i64 %width, i64 %stride, ptr %failure) {
entry:
  %out = alloca %cerune.array
  %code = call i32 @cerune.array.try.allocate(i64 %length, i64 %width, i64 %stride, ptr %out)
  %ok = icmp eq i32 %code, 0
  br i1 %ok, label %done, label %fail
done:
  %value = load %cerune.array, ptr %out
  ret %cerune.array %value
fail:
  %wide = zext i32 %code to i64
  call void @cerune.runtime.fail(ptr %failure, i64 %wide)
  unreachable
}
define internal i32 @cerune.array.try.allocate(i64 %length, i64 %width, i64 %stride, ptr %out) {
entry:
  %code = call i32 @cerune.array.allocate.with.credit(i64 %length, i64 %width, i64 %stride, i64 0, ptr %out)
  ret i32 %code
}
define internal i32 @cerune.array.allocate.with.credit(i64 %length, i64 %width, i64 %stride, i64 %credit, ptr %out) {
entry:
  %negative = icmp slt i64 %length, 0
  br i1 %negative, label %length.fail, label %sizes
sizes:
  %logical = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %length, i64 %width)
  %bytes = extractvalue { i64, i1 } %logical, 0
  %logical.overflow = extractvalue { i64, i1 } %logical, 1
  %logical.large = icmp ugt i64 %bytes, 9223372036854775807
  %physical = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %length, i64 %stride)
  %physical.bytes = extractvalue { i64, i1 } %physical, 0
  %physical.overflow = extractvalue { i64, i1 } %physical, 1
  %physical.large = icmp ugt i64 %physical.bytes, 9223372036854775807
  %bad.logical = or i1 %logical.overflow, %logical.large
  %bad.physical = or i1 %physical.overflow, %physical.large
  %bad.sizes = or i1 %bad.logical, %bad.physical
  br i1 %bad.sizes, label %size.fail, label %budget
budget:
  %before = load i64, ptr @cerune.array.live
  %live = sub i64 %before, %credit
  %available = sub i64 @LIMIT@, %live
  %over = icmp ugt i64 %bytes, %available
  br i1 %over, label %limit.fail, label %empty.check
empty.check:
  %result = call %cerune.array @cerune.array.try.storage(i64 %length, i64 %bytes, i64 %physical.bytes, i64 %live)
  %owner = extractvalue %cerune.array %result, 0
  %null = icmp eq ptr %owner, null
  %nonempty = icmp ne i64 %length, 0
  %failed = and i1 %null, %nonempty
  br i1 %failed, label %allocation.fail, label %done
done:
  store %cerune.array %result, ptr %out
  ret i32 0
length.fail:
  ret i32 16
size.fail:
  ret i32 12
limit.fail:
  ret i32 13
allocation.fail:
  ret i32 14
}
define internal %cerune.array @cerune.array.try.storage(i64 %length, i64 %bytes, i64 %physical.bytes, i64 %live) {
entry:
  %empty = icmp eq i64 %length, 0
  br i1 %empty, label %zero, label %allocate.owner
zero:
  ret %cerune.array zeroinitializer
allocate.owner:
  %owner = call ptr @malloc(i64 ptrtoint (ptr getelementptr (%cerune.array.owner, ptr null, i64 1) to i64))
  %owner.failed = icmp eq ptr %owner, null
  br i1 %owner.failed, label %allocation.fail, label %allocate.data
allocate.data:
  %zero.size = icmp eq i64 %physical.bytes, 0
  %size = select i1 %zero.size, i64 1, i64 %physical.bytes
  %data = call ptr @malloc(i64 %size)
  %data.failed = icmp eq ptr %data, null
  br i1 %data.failed, label %data.fail, label %initialize
data.fail:
  call void @free(ptr %owner)
  br label %allocation.fail
initialize:
  store ptr %data, ptr %owner
  %refs.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 1
  store i64 1, ptr %refs.ptr
  %bytes.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 2
  store i64 %bytes, ptr %bytes.ptr
  %length.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 4
  store i64 %length, ptr %length.ptr
  %count.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 3
  store i64 0, ptr %count.ptr
  %total = add i64 %live, %bytes
  store i64 %total, ptr @cerune.array.live
  %result.owner = insertvalue %cerune.array poison, ptr %owner, 0
  %result = insertvalue %cerune.array %result.owner, i64 %length, 1
  ret %cerune.array %result
allocation.fail:
  ret %cerune.array zeroinitializer
}
declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)
define internal %cerune.array @cerune.array.reserve(%cerune.array %array, i64 %total, i64 %width, i64 %stride, ptr %failure) {
entry:
  %out = alloca %cerune.array
  %capacity = extractvalue %cerune.array %array, 1
  %negative = icmp slt i64 %total, 0
  br i1 %negative, label %length.fail, label %compare
length.fail:
  call void @cerune.runtime.fail(ptr %failure, i64 16)
  unreachable
compare:
  %fits = icmp ule i64 %total, %capacity
  br i1 %fits, label %unchanged, label %grow
unchanged:
  ret %cerune.array %array
grow:
  %old = extractvalue %cerune.array %array, 0
  %empty = icmp eq ptr %old, null
  br i1 %empty, label %allocate, label %read
read:
  %bytes.ptr = getelementptr %cerune.array.owner, ptr %old, i32 0, i32 2
  %bytes = load i64, ptr %bytes.ptr
  br label %allocate
allocate:
  %credit = phi i64 [0, %grow], [%bytes, %read]
  %code = call i32 @cerune.array.allocate.with.credit(i64 %total, i64 %width, i64 %stride, i64 %credit, ptr %out)
  %ok = icmp eq i32 %code, 0
  br i1 %ok, label %transfer, label %fail
fail:
  %wide = zext i32 %code to i64
  call void @cerune.runtime.fail(ptr %failure, i64 %wide)
  unreachable
transfer:
  %result = load %cerune.array, ptr %out
  %owner = extractvalue %cerune.array %result, 0
  br i1 %empty, label %finish, label %move
move:
  %n = call i64 @cerune.array.length(%cerune.array %array)
  %physical = mul i64 %n, %stride
  %dst = load ptr, ptr %owner
  %src = load ptr, ptr %old
  call void @llvm.memcpy.p0.p0.i64(ptr %dst, ptr %src, i64 %physical, i1 false)
  call void @free(ptr %src)
  call void @free(ptr %old)
  br label %finish
finish:
  %length = phi i64 [0, %transfer], [%n, %move]
  %count = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 3
  store i64 %length, ptr %count
  call void @cerune.array.set.length(%cerune.array %result, i64 %length)
  ret %cerune.array %result
}
define internal i64 @cerune.array.length(%cerune.array %value) {
entry:
  %owner = extractvalue %cerune.array %value, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %zero, label %load
zero:
  ret i64 0
load:
  %ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 4
  %length = load i64, ptr %ptr
  ret i64 %length
}
define internal void @cerune.array.set.length(%cerune.array %value, i64 %length) {
entry:
  %owner = extractvalue %cerune.array %value, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %done, label %write
write:
  %ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 4
  store i64 %length, ptr %ptr
  br label %done
done:
  ret void
}
define internal void @cerune.array.open.slot(%cerune.array %value) {
entry:
  %length = call i64 @cerune.array.length(%cerune.array %value)
  %capacity = extractvalue %cerune.array %value, 1
  %fits = icmp ult i64 %length, %capacity
  br i1 %fits, label %open, label %invalid
invalid:
  call void @llvm.trap()
  unreachable
open:
  %next = add i64 %length, 1
  call void @cerune.array.set.length(%cerune.array %value, i64 %next)
  ret void
}
define internal void @cerune.array.retain.owner(%cerune.array %value) {
entry:
  %owner = extractvalue %cerune.array %value, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %done, label %check
check:
  %refs.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 1
  %refs = load i64, ptr %refs.ptr
  %zero = icmp eq i64 %refs, 0
  %max = icmp eq i64 %refs, -1
  %bad = or i1 %zero, %max
  br i1 %bad, label %invalid, label %retain
retain:
  %more = add i64 %refs, 1
  store i64 %more, ptr %refs.ptr
  br label %done
done:
  ret void
invalid:
  call void @llvm.trap()
  unreachable
}
define internal i1 @cerune.array.release.owner.last(%cerune.array %value) {
entry:
  %owner = extractvalue %cerune.array %value, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %zero, label %check
zero:
  ret i1 true
check:
  %refs.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 1
  %refs = load i64, ptr %refs.ptr
  %no.owner = icmp eq i64 %refs, 0
  %count.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 3
  %count = load i64, ptr %count.ptr
  %length = call i64 @cerune.array.length(%cerune.array %value)
  %partial = icmp ne i64 %count, %length
  %bad = or i1 %no.owner, %partial
  br i1 %bad, label %invalid, label %release
release:
  %less = sub i64 %refs, 1
  store i64 %less, ptr %refs.ptr
  %last = icmp eq i64 %less, 0
  ret i1 %last
invalid:
  call void @llvm.trap()
  unreachable
}
define internal void @cerune.array.free.elements(%cerune.array %value) {
entry:
  %owner = extractvalue %cerune.array %value, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %done, label %check
check:
  %refs.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 1
  %refs = load i64, ptr %refs.ptr
  %owned = icmp ne i64 %refs, 0
  br i1 %owned, label %invalid, label %destroy
destroy:
  %data = load ptr, ptr %owner
  %bytes.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 2
  %bytes = load i64, ptr %bytes.ptr
  %live = load i64, ptr @cerune.array.live
  %remaining = sub i64 %live, %bytes
  store i64 %remaining, ptr @cerune.array.live
  call void @free(ptr %data)
  call void @free(ptr %owner)
  br label %done
done:
  ret void
invalid:
  call void @llvm.trap()
  unreachable
}
"#;

pub(super) const INDEX_CHECK: &str = r#"define internal void @cerune.array.check.index(i64 %length, i64 %index, ptr %failure) {
entry:
  %low = icmp slt i64 %index, 0
  %high = icmp sge i64 %index, %length
  %bad = or i1 %low, %high
  br i1 %bad, label %fail, label %done
fail:
  call void @cerune.runtime.fail(ptr %failure, i64 11)
  unreachable
done:
  ret void
}
"#;

pub(super) const RANGE_CHECK: &str = r#"define internal void @cerune.array.check.range(i64 %length, i64 %start, i64 %end, ptr %failure) {
entry:
  %low = icmp slt i64 %start, 0
  %reversed = icmp sgt i64 %start, %end
  %high = icmp sgt i64 %end, %length
  %bad.start = or i1 %low, %reversed
  %bad = or i1 %bad.start, %high
  br i1 %bad, label %fail, label %done
fail:
  call void @cerune.runtime.fail(ptr %failure, i64 15)
  unreachable
done:
  ret void
}
"#;

const ARRAY_ACCESS: &str = r#"define internal ptr @cerune.array.checked.data(%cerune.array %value, i64 %index, ptr %failure) {
entry:
  %length = call i64 @cerune.array.length(%cerune.array %value)
  %low = icmp slt i64 %index, 0
  %high = icmp sge i64 %index, %length
  %bad = or i1 %low, %high
  br i1 %bad, label %fail, label %check.owner
fail:
  call void @cerune.runtime.fail(ptr %failure, i64 11)
  unreachable
check.owner:
  %owner = extractvalue %cerune.array %value, 0
  %empty = icmp eq ptr %owner, null
  br i1 %empty, label %invalid, label %check.initialized
check.initialized:
  %count.ptr = getelementptr %cerune.array.owner, ptr %owner, i32 0, i32 3
  %count = load i64, ptr %count.ptr
  %uninitialized = icmp sge i64 %index, %count
  br i1 %uninitialized, label %invalid, label %done
done:
  %data = load ptr, ptr %owner
  ret ptr %data
invalid:
  call void @llvm.trap()
  unreachable
}
"#;
