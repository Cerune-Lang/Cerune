use super::{EXPECTED, Inventory, METHODS, PROFILES};
use cerune_lang::{
    bytecode, ir_executor, mir,
    mir::ssa::{self, Pass},
    mir_executor,
    project::read_targets,
    run_bytecode, ssa_executor,
};
use std::{
    fmt::{Debug, Write},
    hint::black_box,
    time::Instant,
};

fn timed<T, E: Debug>(operation: impl FnOnce() -> Result<T, E>) -> (T, u128) {
    let start = Instant::now();
    let result = black_box(operation());
    let ns = start.elapsed().as_nanos();
    (result.unwrap(), ns)
}

// Rotate through every starting position, then reverse the next cycle.
fn rotate<T>(items: &mut [T], round: usize, offset: usize) {
    let n = items.len();
    items.rotate_left((round + offset) % n);
    if (round / n) % 2 == 1 {
        items.reverse();
    }
}

enum Route<'a> {
    Hir,
    Mir,
    Ssa(&'a ssa::Program),
    Vm,
}

pub(super) fn measure(input: &Inventory, warmup: usize, rounds: usize) -> String {
    const CELLS: usize = METHODS.len() * PROFILES.len();
    let mut rows = Vec::new();
    for round in 0..warmup + rounds {
        let mut cells: [usize; CELLS] = std::array::from_fn(|i| i);
        rotate(&mut cells, round + CELLS - warmup % CELLS, 0);
        for cell in cells {
            let (profile, _) = PROFILES[cell % PROFILES.len()];
            let method = METHODS[cell / PROFILES.len()];
            let mut save = |kind, stage, ns| {
                if round >= warmup {
                    rows.push((round - warmup + 1, profile, method, kind, stage, ns));
                }
            };
            macro_rules! build {
                ($stage:expr, $op:expr) => {{
                    let (result, ns) = timed(|| $op);
                    save("build", $stage, ns);
                    result
                }};
            }

            // Reading the manifest precedes the timer. Loading includes project checks.
            let folder = input.root.path().join(profile);
            let manifest = folder.join("Cerune.toml");
            let list = read_targets(&manifest).unwrap();
            let app = build!("load", list.load_application(&manifest, &folder, method));
            let mut hir = build!("hir", app.to_ir());
            hir.array_heap_limit = input.limits[method];
            let mir = build!("mir", mir::lower(&hir));
            let ssa = build!("ssa", ssa::construct(&mir));
            let vm = build!("vm", bytecode::lower(&hir));

            // Apply each pass to the original SSA. Rotate the pass order here
            // and the execution order below so every route runs first equally often.
            let mut passes = Pass::ALL;
            passes.rotate_left((round + cell) % Pass::ALL.len());
            let optimized = passes.map(|pass| build!(pass.name(), pass.apply(&ssa)));
            let mut routes = vec![
                ("hir", Route::Hir),
                ("mir", Route::Mir),
                ("ssa", Route::Ssa(&ssa)),
                ("vm", Route::Vm),
            ];
            for pass in Pass::ALL {
                let opt = optimized.iter().find(|opt| opt.pass() == pass).unwrap();
                routes.push((pass.name(), Route::Ssa(opt.program())));
            }
            rotate(&mut routes, round, cell);
            for (stage, route) in routes {
                let (output, ns) = match route {
                    Route::Hir => timed(|| ir_executor::run(&hir)),
                    Route::Mir => timed(|| mir_executor::run(&mir)),
                    Route::Ssa(p) => timed(|| ssa_executor::run(p)),
                    Route::Vm => timed(|| run_bytecode(&vm)),
                };
                assert_eq!(output.as_bytes(), EXPECTED, "{profile} {method} {stage}");
                save("run", stage, ns);
            }
        }
    }
    let mut csv = String::from("round,profile,method,kind,stage,ns\n");
    for (round, profile, method, kind, stage, ns) in rows {
        writeln!(csv, "{round},{profile},{method},{kind},{stage},{ns}").unwrap();
    }
    csv
}

// Each SSA program is immutable while we hold its checked reference. Timing
// the three calls independently lets us measure a repeat run directly.
pub(super) fn validation(input: &Inventory, warmup: usize, rounds: usize) -> String {
    let ssa = input.ssa("braces", "loop");
    let optimized = Pass::ALL.map(|pass| pass.apply(&ssa).unwrap());
    let mut programs = vec![("ssa", &ssa)];
    programs.extend(optimized.iter().map(|p| (p.pass().name(), p.program())));
    let prepared: Vec<_> = programs
        .iter()
        .map(|(_, p)| ssa_executor::prepare(p).unwrap())
        .collect();
    let mut rows = Vec::new();
    for round in 0..warmup + rounds {
        let mut order: Vec<_> = (0..programs.len() * 3).collect();
        rotate(&mut order, round, 0);
        for i in order {
            let index = i / 3;
            let (stage, program) = programs[index];
            let ready = &prepared[index];
            let (phase, ns) = match i % 3 {
                0 => {
                    let ((), ns) = timed(|| ssa::validate(black_box(program)));
                    ("validate", ns)
                }
                mode => {
                    let (label, (output, ns)) = if mode == 1 {
                        ("run", timed(|| ssa_executor::run(black_box(program))))
                    } else {
                        ("prepared", timed(|| black_box(ready).run()))
                    };
                    assert_eq!(output.as_bytes(), EXPECTED, "{stage} {label}");
                    (label, ns)
                }
            };
            if round >= warmup {
                rows.push((round - warmup + 1, stage, phase, ns));
            }
        }
    }
    let mut csv = String::from("round,stage,phase,ns\n");
    for (round, stage, phase, ns) in rows {
        writeln!(csv, "{round},{stage},{phase},{ns}").unwrap();
    }
    csv
}
