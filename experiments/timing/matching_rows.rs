//! Compare complete executions with fixed fictional rows and one nonempty UTF-8 query.
use cerune_lang::{
    bytecode, compile_to_ir,
    ir::{DEFAULT_ARRAY_HEAP_LIMIT, Program},
    ir_executor, mir, mir_executor, modules, run_bytecode,
    runtime::{FailureCode, RuntimeFailure},
    ssa_executor,
};
use std::{env, fs, io, path::Path, time::Instant};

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

// Use the same loop and growth rule as positions_if, calling contains directly.
const DIRECT: &str = r#"
import "std:string::edit" as edit;

fn search(borrow lines: [string], query: string) -> [i64] {
    size: i64 = array_len(lines);
    mut positions: [i64] = array_repeat::<i64>(0, 0);
    for (mut index: i64 = 0; index < size; index = index + 1) {
        if edit::contains(lines[index], query) {
            while !array_try_push(positions, index) {
                used: i64 = array_len(positions);
                remaining: i64 = size - index;
                extra: i64 = if used < remaining { used + 1 } else { remaining };
                array_reserve(positions, used + extra);
            }
        }
    }
    return positions;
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

const METHODS: [(&str, &str); 3] = [("bytes", BYTES), ("direct", DIRECT), ("select", SELECT)];
const SPARSE: [usize; 4] = [3, 19, 35, 51];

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

fn programs(count: usize, hits: &[usize]) -> [String; METHODS.len()] {
    let lines = input(count, hits);
    METHODS.map(|(_, source)| {
        format!(
            "{}\n{lines}\nprint(search(borrow lines, \"港\"));\n",
            source.trim_start()
        )
    })
}

fn export(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)?;
    for ((name, _), source) in METHODS.into_iter().zip(programs(64, &SPARSE)) {
        fs::write(dir.join(format!("{name}.ceru")), source)?;
    }
    Ok(())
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

const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
    [1, 0, 2],
    [0, 2, 1],
];
// Rotate the order during warm-up and give each method the same number of first runs.
fn compare<const N: usize>(
    case: &str,
    route: &str,
    expected: &str,
    names: [&str; N],
    orders: &[[usize; N]],
    mut run: impl FnMut(usize, u64) -> Run,
) {
    const WARMUP: usize = 3;
    const SAMPLES: usize = 12;
    let mut samples = [[0; SAMPLES]; N];
    for round in 0..WARMUP + SAMPLES {
        for method in orders[round % orders.len()] {
            let start = Instant::now();
            let output = run(method, DEFAULT_ARRAY_HEAP_LIMIT);
            let ns = start.elapsed().as_nanos();
            assert_eq!(output.unwrap(), expected, "{case} {route} method {method}");
            if round >= WARMUP {
                samples[method][round - WARMUP] = ns;
            }
        }
    }
    for (method, name) in names.into_iter().enumerate() {
        let bytes = minimum(expected, |limit| run(method, limit));
        let mut sorted = samples[method];
        sorted.sort_unstable();
        let median = (sorted[SAMPLES / 2 - 1] + sorted[SAMPLES / 2]) / 2;
        println!(
            "{case} {route} {name} median_ns={median} min_array_bytes={bytes} samples_ns={:?}",
            samples[method]
        );
    }
}

fn measure<const N: usize>(
    case: &str,
    expected: &str,
    mut hir: [Program; N],
    names: [&str; N],
    orders: &[[usize; N]],
) {
    let mut mir = hir.each_ref().map(|p| mir::lower(p).unwrap());
    let mut ssa = mir.each_ref().map(|p| mir::ssa::construct(p).unwrap());
    let mut vm = hir.each_ref().map(|p| bytecode::lower(p).unwrap());

    compare(case, "hir", expected, names, orders, |i, limit| {
        hir[i].array_heap_limit = limit;
        ir_executor::run(&hir[i]).map_err(|e| e.runtime_failure().unwrap())
    });
    compare(case, "mir", expected, names, orders, |i, limit| {
        mir[i].array_heap_limit = limit;
        mir_executor::run(&mir[i]).map_err(|e| e.runtime_failure().unwrap())
    });
    compare(case, "ssa", expected, names, orders, |i, limit| {
        ssa[i].original.array_heap_limit = limit;
        ssa_executor::run(&ssa[i]).map_err(|e| e.runtime_failure().unwrap())
    });
    compare(case, "vm", expected, names, orders, |i, limit| {
        vm[i].array_heap_limit = limit;
        run_bytecode(&vm[i]).map_err(|e| e.runtime_failure().unwrap())
    });
}

fn main() -> io::Result<()> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => {}
        [flag, dir] if flag == "--export" => return export(Path::new(dir)),
        [flag, before, after] if flag == "--compare" => {
            // Each entry imports its own copy of the real application modules.
            // Run the application's independent expected-output test before comparing.
            let programs = [before, after]
                .map(|file| modules::load(Path::new(file)).unwrap().to_ir().unwrap());
            let expected = ir_executor::run(&programs[0]).unwrap();
            measure(
                "review",
                &expected,
                programs,
                ["before", "after"],
                &[[0, 1], [1, 0]],
            );
            return Ok(());
        }
        _ => {
            return Err(io::Error::other(
                "usage: matching-rows [--export <new-dir> | --compare <before.ceru> <after.ceru>]",
            ));
        }
    }
    for (case, count, hits) in [
        ("empty", 0, vec![]),
        ("none", 64, vec![]),
        ("sparse", 64, SPARSE.to_vec()),
        ("dense", 64, (0..64).collect()),
    ] {
        let expected = format!("{hits:?}\n");
        let hir = programs(count, &hits).map(|text| compile_to_ir(&text).unwrap());
        measure(case, &expected, hir, METHODS.map(|(name, _)| name), &ORDERS);
    }
    Ok(())
}
