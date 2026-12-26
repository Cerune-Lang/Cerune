//! Compile once, then time complete executions of an identical literal-reading loop.
use cerune_lang::{bytecode, compile_to_ir, ir_executor, mir, mir_executor, ssa_executor, vm};
use std::env;
#[cfg(not(count_allocs))]
use std::time::Instant;

// Build with --cfg count_allocs only for the allocation study. This is a separate
// executable so that counting never changes the allocator of the Cerune CLI.
#[cfg(count_allocs)]
mod allocations;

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
        {
            let (result, calls, bytes, _) = allocations::measure(run);
            assert_eq!(result, expected);
            println!("{mode} {n} {calls} {bytes}");
        }
        #[cfg(not(count_allocs))]
        {
            let t = Instant::now();
            let result = run();
            let ns = t.elapsed().as_nanos();
            assert_eq!(result, expected);
            println!("{mode} {n} {ns}");
        }
    }
}
