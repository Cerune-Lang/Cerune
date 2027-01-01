//! Compare the five inventory programs from the repository root.
mod vm_array_cost;

use cerune_lang::{
    bytecode::{self, BytecodeProgram},
    modules, run_bytecode,
    source::SourceMap,
};
use std::{path::Path, time::Instant};

const METHODS: [&str; 5] = ["loop", "receiver", "fold", "columns", "filter"];
const EXPECTED: &str = include_str!("../../examples/inventory/expected/inventory.stdout");
const WARMUP: usize = METHODS.len();
const SAMPLES: usize = 2 * METHODS.len();

fn compile(entry: &Path) -> (SourceMap, BytecodeProgram) {
    let module = modules::load(entry).unwrap();
    let code = bytecode::lower(&module.to_ir().unwrap()).unwrap();
    (module.sources, code)
}

fn median(mut samples: [u128; SAMPLES]) -> u128 {
    samples.sort_unstable();
    (samples[SAMPLES / 2 - 1] + samples[SAMPLES / 2]) / 2
}

fn main() {
    let paths = METHODS.map(|name| Path::new("examples/inventory").join(format!("{name}.ceru")));
    let mut builds = [[0; SAMPLES]; METHODS.len()];
    let mut runs = builds;
    // Each method occupies each slot twice, once in each direction.
    for round in 0..WARMUP + SAMPLES {
        for slot in 0..METHODS.len() {
            let step = if round % 2 == 0 {
                slot
            } else {
                METHODS.len() - 1 - slot
            };
            let i = (round + step) % METHODS.len();
            let start = Instant::now();
            let (_, code) = compile(&paths[i]);
            let build = start.elapsed().as_nanos();
            let start = Instant::now();
            let output = run_bytecode(&code).unwrap();
            let run = start.elapsed().as_nanos();
            assert_eq!(output, EXPECTED, "{}", METHODS[i]);
            if round >= WARMUP {
                builds[i][round - WARMUP] = build;
                runs[i][round - WARMUP] = run;
            }
        }
    }
    for (i, method) in METHODS.into_iter().enumerate() {
        let (sources, mut code) = compile(&paths[i]);
        let bytes = vm_array_cost::minimum(&mut code, EXPECTED);
        println!(
            "{method} compile_ns={} vm_ns={} min_array_bytes={bytes}",
            median(builds[i]),
            median(runs[i])
        );
        for (operation, times) in vm_array_cost::counts(&sources, code, EXPECTED) {
            println!("{method} {times} x {operation}");
        }
    }
}
