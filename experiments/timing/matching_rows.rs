//! Compare complete executions with fixed fictional rows and one nonempty UTF-8 query.
use cerune_lang::{
    bytecode, compile_to_ir,
    ir::DEFAULT_ARRAY_HEAP_LIMIT,
    ir_executor, mir, mir_executor, run_bytecode,
    runtime::{FailureCode, RuntimeFailure},
    ssa_executor,
};
use std::time::Instant;

const BYTES: &str = r#"
import "std:bytes" as scan;
import "std:option" as opt;
import "std:string" as text;

fn search(borrow lines: [string], query: string) -> [i64] {
    pattern: [u8] = text::to_bytes(query);
    mut indices: [i64] = array_repeat::<i64>(0, 0);
    array_reserve(indices, array_len(lines));
    for (index: i64, line: string in borrow lines) {
        if byte_len(line) < array_len(pattern) { continue; }
        bytes: [u8] = text::to_bytes(line);
        found: bool = match scan::find(borrow bytes, borrow pattern) {
            opt::Option::<i64>::Some { value: _ } => true,
            opt::Option::<i64>::None {} => false,
        };
        if found && !array_try_push(indices, index) {
            return array_repeat::<i64>(0, 0);
        }
    }
    return indices;
}
"#;

const SELECT: &str = r#"
import "std:collections::select" as select;
import "std:string::edit" as edit;

fn search(borrow lines: [string], query: string) -> [i64] {
    return select::positions_if(borrow lines, fn [query: string](line: string) -> bool {
        return edit::contains(line, query);
    });
}
"#;

fn input(count: usize, hits: &[usize]) -> String {
    if count == 0 {
        return r#"lines: [string] = array_repeat::<string>("", 0);"#.into();
    }
    let lines = (0..count)
        .map(|i| {
            let stop = if hits.contains(&i) { "港" } else { "山" };
            format!(r#""route {i:02} {stop} 07:00""#)
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("lines: [string; {count}] = [{lines}];")
}

type Run = Result<String, RuntimeFailure>;

// The only limit varied is live array storage. Verify the transition byte explicitly.
fn minimum(expected: &str, mut run: impl FnMut(u64) -> Run) -> u64 {
    let mut succeeds = |limit| match run(limit) {
        Ok(output) => {
            assert_eq!(output, expected);
            true
        }
        Err(failure) => {
            assert_eq!(
                failure.code,
                FailureCode::AllocationLimitExceeded,
                "{failure:?}"
            );
            false
        }
    };
    let (mut lo, mut hi) = (0, DEFAULT_ARRAY_HEAP_LIMIT);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if succeeds(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    assert!(succeeds(lo));
    assert!(lo == 0 || !succeeds(lo - 1));
    lo
}

fn compare(case: &str, route: &str, expected: &str, mut run: impl FnMut(usize, u64) -> Run) {
    let mut samples = [[0; 10]; 2];
    for round in 0..13 {
        for method in [round % 2, 1 - round % 2] {
            let start = Instant::now();
            let output = run(method, DEFAULT_ARRAY_HEAP_LIMIT);
            let ns = start.elapsed().as_nanos();
            assert_eq!(output.unwrap(), expected, "{case} {route} method {method}");
            if round >= 3 {
                samples[method][round - 3] = ns;
            }
        }
    }
    for (method, name) in ["bytes", "select"].into_iter().enumerate() {
        let bytes = minimum(expected, |limit| run(method, limit));
        let mut sorted = samples[method];
        sorted.sort_unstable();
        let median = (sorted[4] + sorted[5]) / 2;
        println!(
            "{case} {route} {name} median_ns={median} min_array_bytes={bytes} samples_ns={:?}",
            samples[method]
        );
    }
}

fn main() {
    for (case, count, hits) in [
        ("empty", 0, vec![]),
        ("none", 64, vec![]),
        ("sparse", 64, vec![3, 19, 35, 51]),
        ("dense", 64, (0..64).collect()),
    ] {
        let lines = input(count, &hits);
        let expected = format!("{hits:?}\n");
        let mut hir = [BYTES, SELECT].map(|source| {
            let text = format!("{source}\n{lines}\nprint(search(borrow lines, \"港\"));");
            compile_to_ir(&text).unwrap()
        });
        let mut mir = hir.each_ref().map(|p| mir::lower(p).unwrap());
        let mut ssa = mir.each_ref().map(|p| mir::ssa::construct(p).unwrap());
        let mut vm = hir.each_ref().map(|p| bytecode::lower(p).unwrap());

        compare(case, "hir", &expected, |i, limit| {
            hir[i].array_heap_limit = limit;
            ir_executor::run(&hir[i]).map_err(|e| e.runtime_failure().unwrap())
        });
        compare(case, "mir", &expected, |i, limit| {
            mir[i].array_heap_limit = limit;
            mir_executor::run(&mir[i]).map_err(|e| e.runtime_failure().unwrap())
        });
        compare(case, "ssa", &expected, |i, limit| {
            ssa[i].original.array_heap_limit = limit;
            ssa_executor::run(&ssa[i]).map_err(|e| e.runtime_failure().unwrap())
        });
        compare(case, "vm", &expected, |i, limit| {
            vm[i].array_heap_limit = limit;
            run_bytecode(&vm[i]).map_err(|e| e.runtime_failure().unwrap())
        });
    }
}
