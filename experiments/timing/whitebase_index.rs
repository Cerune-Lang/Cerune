//! Time four Cerune programs using the same iteration settings as Whitebase.
//! Check the full report first, then send its numeric columns to Whitebase.
mod vm_array_cost;

use cerune_lang::{bytecode, ir_executor, modules, run_bytecode};
use std::{fmt::Write, time::Instant};
use whitebase_core::BackendKind;
use whitebase_runner::{BackendRunStatus, Runner, RunnerConfig};

const MAP: &str = r#"
import "std:collections::map" as dict;
type Movement { warehouse: u64, change: i64 }
type Update = res::Result<dict::Map<u64, Movement>, col::InsertError>;
fn warehouse(row: Movement) -> u64 { return row.warehouse; }
"#;
const MAP_INSERT: &str = r#"
    mut selected: = dict::empty::<u64, Movement>();
    for (row: Movement in borrow rows) {
        Update::Ok { value: next } = dict::try_insert(borrow selected, warehouse(row), row, limit) else { return; };
        selected = next;
    }
"#;
const MAP_BATCH: &str = r#"
    Update::Ok { value: selected } = dict::try_index_by(borrow rows, fn warehouse, limit) else { return; };
"#;
const MAP_REPORT: &str = r#"
    for (entry: dict::Entry<u64, Movement> in borrow selected) {
        print(entry.key);
        print(entry.value.warehouse);
        print(entry.value.change);
    }
"#;
const SET: &str = r#"
import "std:collections::set" as set;
type Update = res::Result<set::Set<u64>, col::InsertError>;
"#;
const SET_INSERT: &str = r#"
    mut selected: = set::empty::<u64>();
    for (id: u64 in borrow rows) {
        Update::Ok { value: next } = set::try_insert(borrow selected, id, limit) else { return; };
        selected = next;
    }
"#;
const SET_BATCH: &str = r#"
    Update::Ok { value: selected } = set::try_collect(borrow rows, limit) else { return; };
"#;
const SET_REPORT: &str = "for (id: u64 in borrow selected) { print(id); }";

// Repeat the six movements in examples/inventory/stock.ceru with fresh IDs.
fn inputs(groups: usize, map: bool) -> (String, String) {
    let mut rows = Vec::new();
    let mut expected = String::new();
    for g in 0..groups {
        let offset = 20 * g;
        for (id, change) in [(10, 4), (4, 1), (12, 2), (10, -3), (12, -2), (10, 8)] {
            let key = offset + id;
            rows.push(if map {
                format!("Movement {{ warehouse: {key}, change: {change} }}")
            } else {
                key.to_string()
            });
        }
        // The first occurrence determines the slot, the last determines the change.
        for (id, latest) in [(10, 8), (4, 1), (12, -2)] {
            let key = offset + id;
            writeln!(expected, "{key}").unwrap();
            if map {
                writeln!(expected, "{key}\n{latest}").unwrap();
            }
        }
    }
    let ty = if map { "Movement" } else { "u64" };
    let input = format!("rows: [{ty}; {}] = [{}];", rows.len(), rows.join(", "));
    (input, expected)
}

fn check_column(runner: &Runner, cfg: &RunnerConfig, column: &[f64], expected: usize) {
    let report = runner.run_sum_f64(column, cfg).unwrap();
    assert_eq!(report.reference_result.bits, (expected as f64).to_bits());
    assert_eq!(report.results.len(), cfg.backends.len());
    for result in report.results {
        assert!(
            matches!(result.status, BackendRunStatus::Completed { comparison, .. }
            if comparison.matches_reference && comparison.mismatch_count == 0),
            "{result:?}"
        );
    }
}

fn compare(groups: usize, map: bool, runner: &Runner, cfg: &RunnerConfig) {
    let (headers, methods, report) = if map {
        (
            MAP,
            [("map-insert", MAP_INSERT), ("try_index_by", MAP_BATCH)],
            MAP_REPORT,
        )
    } else {
        (
            SET,
            [("set-insert", SET_INSERT), ("try_collect", SET_BATCH)],
            SET_REPORT,
        )
    };
    let (input, expected) = inputs(groups, map);
    let keys = groups * 3;
    // The first group sums to 26. Each next group shifts three keys by 20.
    let key_sum = 26 * groups + 30 * groups * (groups - 1);
    let latest_sum = 7 * groups;
    let programs = methods.map(|(_, operation)| {
        let source = format!(
            r#"import "std:collections" as col;
import "std:result" as res;
{headers}
fn main() -> void {{
    limit: i64 = {keys};
    {input}
    {operation}
    {report}
}}"#
        );
        let module = modules::from_source(&source).unwrap();
        let hir = module.to_ir().unwrap();
        assert_eq!(ir_executor::run(&hir).unwrap(), expected);
        let code = bytecode::lower(&hir).unwrap();
        let output = run_bytecode(&code).unwrap();
        assert_eq!(output, expected);
        let values: Vec<f64> = output.lines().map(|s| s.parse().unwrap()).collect();
        let column = |index| {
            values
                .iter()
                .copied()
                .skip(index)
                .step_by(if map { 3 } else { 1 })
                .collect::<Vec<_>>()
        };
        check_column(runner, cfg, &column(0), key_sum);
        if map {
            check_column(runner, cfg, &column(2), latest_sum);
        }
        (module.sources, code)
    });

    if map {
        println!("Whitebase map sums verified: keys={key_sum} latest={latest_sum}");
    } else {
        println!("Whitebase set sum verified: keys={key_sum}");
    }
    let mut samples = [Vec::new(), Vec::new()];
    for round in 0..cfg.warmup_iterations + cfg.measured_iterations {
        for i in [round % 2, 1 - round % 2] {
            let start = Instant::now();
            let output = run_bytecode(&programs[i].1).unwrap();
            let ns = start.elapsed().as_nanos();
            assert_eq!(output, expected);
            if round >= cfg.warmup_iterations {
                samples[i].push(ns);
            }
        }
    }
    for (i, (sources, mut code)) in programs.into_iter().enumerate() {
        samples[i].sort_unstable();
        let n = samples[i].len();
        let ns = (samples[i][(n - 1) / 2] + samples[i][n / 2]) / 2;
        let bytes = vm_array_cost::minimum(&mut code, &expected);
        let counts = vm_array_cost::counts(&sources, code, &expected);
        let writes: usize = counts
            .iter()
            .filter(|(name, _)| name.starts_with("initialize "))
            .map(|(_, count)| count)
            .sum();
        println!(
            "rows={} keys={keys} {} median_ns={ns} min_array_bytes={bytes} initialized_slots={writes}",
            6 * groups,
            methods[i].0
        );
    }
}

fn main() {
    let cfg = RunnerConfig {
        backends: vec![BackendKind::RustScalar, BackendKind::RustSimd],
        warmup_iterations: 3,
        measured_iterations: 10,
        absolute_tolerance_f64: 0.0,
        ..RunnerConfig::default()
    };
    let runner = Runner::new();
    println!(
        "Whitebase {:?} warmup={} measured={}",
        cfg.backends, cfg.warmup_iterations, cfg.measured_iterations
    );
    for groups in [1, 4, 16] {
        compare(groups, true, &runner, &cfg);
        compare(groups, false, &runner, &cfg);
    }
}
