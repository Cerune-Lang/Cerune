//! Instrument only the standalone measurement binaries. Run one sample at a time.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

struct Count;
#[global_allocator]
static ALLOCATOR: Count = Count;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static REQUESTED: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn count(p: *mut u8, old: usize, new: usize) -> *mut u8 {
    if !p.is_null() {
        CALLS.fetch_add(1, Relaxed);
        REQUESTED.fetch_add(new, Relaxed);
        LIVE.fetch_sub(old, Relaxed);
        PEAK.fetch_max(LIVE.fetch_add(new, Relaxed) + new, Relaxed);
    }
    p
}

// SAFETY: each operation delegates unchanged to System. Atomic counters do not
// allocate. For realloc, count the entire new request and replace the old live size.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(unsafe { System.alloc(layout) }, 0, layout.size())
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(unsafe { System.alloc_zeroed(layout) }, 0, layout.size())
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, n: usize) -> *mut u8 {
        count(unsafe { System.realloc(p, layout, n) }, layout.size(), n)
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(p, layout) }
    }
}

pub fn measure<T>(run: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    let baseline = LIVE.load(Relaxed);
    CALLS.store(0, Relaxed);
    REQUESTED.store(0, Relaxed);
    PEAK.store(baseline, Relaxed);
    let result = run();
    (
        result,
        CALLS.load(Relaxed),
        REQUESTED.load(Relaxed),
        PEAK.load(Relaxed) - baseline,
    )
}
