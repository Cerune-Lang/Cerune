//! Compile once, then time complete executions of an identical literal-reading loop.
use cerune_lang::{bytecode, compile_to_ir, ir_executor, mir, mir_executor, ssa_executor, vm};
use std::{env, time::Instant};

// Build with --cfg count_allocs only for the allocation study. This is a separate
// executable so that counting never changes the allocator of the Cerune CLI.
#[cfg(count_allocs)]
mod allocations {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };
    struct Counting;
    #[global_allocator]
    static ALLOCATOR: Counting = Counting;
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static BYTES: AtomicUsize = AtomicUsize::new(0);

    fn record(size: usize) {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size, Relaxed);
    }

    pub fn snapshot() -> (usize, usize) {
        (CALLS.load(Relaxed), BYTES.load(Relaxed))
    }

    // SAFETY: all four calls pass their arguments straight to System. The counters
    // perform no allocation and never read or retain pointers returned by System.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            record(l.size());
            unsafe { System.alloc(l) }
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            record(l.size());
            unsafe { System.alloc_zeroed(l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            record(n);
            unsafe { System.realloc(p, l, n) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) }
        }
    }
}

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let [_, mode, length] = args.as_slice() else {
        panic!("expected <hir|mir|ssa|vm> <literal bytes>")
    };
    let n: usize = length.parse().unwrap();
    assert!(n <= 65536);
    let text = include_str!("literals.ceru").replace("label", "&".repeat(n).as_str());
    let p = compile_to_ir(&text).unwrap();
    let m = mir::lower(&p).unwrap();
    let s = mir::ssa::construct(&m).unwrap();
    let b = bytecode::lower(&p).unwrap();
    let expected = format!("{}\n", 20000 * (n + 1));
    let run = || match mode.as_str() {
        "hir" => ir_executor::run(&p).unwrap(),
        "mir" => mir_executor::run(&m).unwrap(),
        "ssa" => ssa_executor::run(&s).unwrap(),
        "vm" => vm::run(&b).unwrap(),
        _ => panic!("unknown route"),
    };
    for _ in 0..3 {
        assert_eq!(run(), expected);
    }
    for _ in 0..10 {
        #[cfg(count_allocs)]
        let start = allocations::snapshot();
        let t = Instant::now();
        let result = run();
        let ns = t.elapsed().as_nanos();
        #[cfg(count_allocs)]
        let counts = allocations::snapshot();
        assert_eq!(result, expected);
        #[cfg(count_allocs)]
        println!("{mode} {n} {} {}", counts.0 - start.0, counts.1 - start.1);
        #[cfg(not(count_allocs))]
        println!("{mode} {n} {ns}");
        #[cfg(count_allocs)]
        let _ = ns;
    }
}
