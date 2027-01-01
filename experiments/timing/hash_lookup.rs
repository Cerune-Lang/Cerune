//! Time construction and four passes over the same inventory queries.
mod vm_array_cost;

use cerune_lang::{
    bytecode::{self, InstructionKind as Op},
    ir_executor, modules, run_bytecode,
    types::IntegerType,
};
use std::fmt::Write;

const METHODS: [&str; 3] = ["linear", "spread", "collision"];
const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
    [0, 2, 1],
    [1, 0, 2],
];
const WARMUP: usize = 3;
const SAMPLES: usize = 2 * ORDERS.len();
const PASSES: usize = 4;

// Keep the six rows and the order of first appearance from whitebase_index.rs.
fn input(groups: usize) -> (String, String) {
    let mut rows = Vec::new();
    let mut queries = Vec::new();
    let mut expected = String::new();
    let mut answers = String::new();
    for group in 0..groups {
        let base = 20 * group;
        for (id, change) in [(10, 4), (4, 1), (12, 2), (10, -3), (12, -2), (10, 8)] {
            rows.push(format!(
                "Movement {{ warehouse: {}, change: {change} }}",
                base + id
            ));
        }
        for (id, change) in [(10, 8), (4, 1), (12, -2)] {
            let key = base + id;
            writeln!(expected, "({key}, {key}, {change})").unwrap();
        }
        for (id, change) in [(4, 1), (10, 8), (11, 0), (12, -2)] {
            let key = base + id;
            queries.push(key.to_string());
            if id == 11 {
                answers.push_str("(false, 0, 0)\n");
            } else {
                writeln!(answers, "(true, {key}, {change})").unwrap();
            }
        }
    }
    expected.push_str(&answers.repeat(PASSES));
    let count = queries.len() * PASSES;
    let input = format!(
        "rows: [Movement; {}] = [{}];\n    queries: [u64; {}] = [{}];\n    mut answers: [(bool, u64, i64); {count}] = [{}];",
        rows.len(),
        rows.join(", "),
        queries.len(),
        queries.join(", "),
        // Flag unwritten answers with an ID absent from the input and a true hit flag.
        vec!["(true, 0, 0)"; count].join(", ")
    );
    (input, expected)
}

fn source(method: &str, input: &str, limit: usize, trace: bool) -> String {
    let (module, table, build, report) = if method == "linear" {
        (
            "map",
            "Map",
            "map::try_index_by(borrow rows, fn warehouse, limit)",
            r#"
    for (entry: map::Entry<u64, Movement> in borrow index) {
        print((entry.key, entry.value.warehouse, entry.value.change));
    }"#,
        )
    } else {
        (
            "hash",
            "HashMap",
            "hash::try_index_by(borrow rows, fn warehouse, hash::keys(fn hash_num, fn same), limit)",
            r#"
    if array_len(index.keys.items) != array_len(index.values) || array_len(index.keys.slots) != 2 * limit { return; }
    for (i: i64, row: Movement in borrow index.values) {
        print((index.keys.items[i], row.warehouse, row.change));
    }"#,
        )
    };
    let mask = if method == "collision" { 0 } else { u64::MAX };
    let (count, mark) = if trace {
        (r#"if a != b { print("unequal"); }"#, r#"print("queries");"#)
    } else {
        ("", "")
    };
    format!(
        r#"import "std:collections" as col;
import "std:collections::{module}" as {module};
import "std:option" as opt;
import "std:result" as res;
import "std:time" as time;

type Movement {{ warehouse: u64, change: i64 }}
type Update = res::Result<{module}::{table}<u64, Movement>, col::InsertError>;
fn warehouse(row: Movement) -> u64 {{ return row.warehouse; }}
fn hash_num(id: u64) -> u64 {{ return (id / 20u64 * 6u64 + id % 5u64) & {mask}u64; }}
fn same(a: u64, b: u64) -> bool {{ {count} return a == b; }}

fn main() -> void {{
    {input}
    limit: i64 = {limit};
    start: = time::monotonic_ns();
    Update::Ok {{ value: index }} = {build} else {{ return; }};
    ready: = time::monotonic_ns();
    {mark}
    for (mut pass: i64 = 0; pass < {PASSES}; pass = pass + 1) {{
        for (i: i64, id: u64 in borrow queries) {{
            answers[pass * array_len(queries) + i] = match {module}::get(borrow index, id) {{
                opt::Option::<Movement>::Some {{ value: row }} => (true, row.warehouse, row.change),
                opt::Option::<Movement>::None {{}} => (false, 0u64, 0),
            }};
        }}
    }}
    end: = time::monotonic_ns();
    print(ready - start);
    print(end - ready);{report}
    for (answer: infer in borrow answers) {{ print(answer); }}
}}"#
    )
}

fn check(output: &str, expected: &str) -> [u64; 2] {
    let (build, rest) = output.split_once('\n').unwrap();
    let (lookup, report) = rest.split_once('\n').unwrap();
    assert_eq!(report, expected);
    [build.parse().unwrap(), lookup.parse().unwrap()]
}

fn median(mut values: [u64; SAMPLES]) -> u64 {
    values.sort_unstable();
    let mid = SAMPLES / 2;
    (values[mid - 1] + values[mid]) / 2
}

fn compare(groups: usize) {
    let keys = groups * 3;
    let (input, expected) = input(groups);
    let programs = METHODS.map(|method| {
        let module = modules::from_source(&source(method, &input, keys, false)).unwrap();
        let hir = module.to_ir().unwrap();
        check(&ir_executor::run(&hir).unwrap(), &expected);
        (module.sources, bytecode::lower(&hir).unwrap())
    });
    let mut samples = [[[0; SAMPLES]; 2]; METHODS.len()];
    for round in 0..WARMUP + SAMPLES {
        for i in ORDERS[round % ORDERS.len()] {
            let output = run_bytecode(&programs[i].1).unwrap();
            let [build, lookup] = check(&output, &expected);
            if round >= WARMUP {
                samples[i][0][round - WARMUP] = build;
                samples[i][1][round - WARMUP] = lookup;
            }
        }
    }
    for (i, (sources, mut code)) in programs.into_iter().enumerate() {
        let method = METHODS[i];
        // Keep the report deterministic while finding the minimum array budget.
        for op in code.functions.iter_mut().flat_map(|f| &mut f.instructions) {
            if matches!(op.kind, Op::MonotonicNs) {
                op.kind = Op::PushInteger(0, IntegerType::U64);
            }
        }
        let report = format!("0\n0\n{expected}");
        let bytes = vm_array_cost::minimum(&mut code, &report);
        let initialized: usize = vm_array_cost::counts(&sources, code, &report)
            .iter()
            .filter(|(op, _)| op.starts_with("initialize "))
            .map(|(_, n)| n)
            .sum();
        let [build, lookup] = samples[i].map(median);
        print!(
            "keys={keys} queries={} {method} build_ns={build} lookup_ns={lookup} min_array_bytes={bytes} initialized_slots={initialized}",
            groups * 4 * PASSES
        );
        if method != "linear" {
            // Count unequal pairs in a fresh run, outside both timers.
            let module = modules::from_source(&source(method, &input, keys, true)).unwrap();
            let output = run_bytecode(&bytecode::lower(&module.to_ir().unwrap()).unwrap()).unwrap();
            let (before, after) = output.split_once("queries\n").unwrap();
            let insert = before.matches("unequal\n").count();
            let lookup = after.matches("unequal\n").count();
            check(after.trim_start_matches("unequal\n"), &expected);
            // In group g, six rows pass 3*g earlier keys each, then [0,1,2,0,2,0] more.
            // Each pass requests every key once and one missing key per group.
            let predicted = if method == "spread" {
                (0, 0)
            } else {
                (
                    (0..groups).map(|g| 6 * (3 * g) + 5).sum::<usize>(),
                    PASSES * (keys * (keys - 1) / 2 + groups * keys),
                )
            };
            assert_eq!((insert, lookup), predicted);
            print!(" build_collisions={insert} lookup_collisions={lookup}");
        }
        println!();
    }
}

fn main() {
    for groups in [1, 4, 16] {
        compare(groups);
    }
}
