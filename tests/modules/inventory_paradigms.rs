use super::{
    Workspace, check_output,
    route_checks::{check_saved, check_stop},
};
use cerune_lang::{ir_executor, modules, project, runtime::trace::Event};
use std::{
    num::NonZeroU32,
    path::{Path, PathBuf},
};

const METHODS: [&str; 5] = ["loop", "receiver", "fold", "columns", "filter"];
const EXPECTED: &str = include_str!("../../examples/inventory/expected/inventory.stdout");

fn entry(method: &str) -> PathBuf {
    Path::new("examples/inventory").join(format!("{method}.ceru"))
}

#[test]
fn the_four_queries_match_the_dictionary_including_missing_and_zero() {
    let source = include_str!("../../examples/inventory_map.ceru").replace(
        "queries: [u64; 3] = [10, 11, 12];",
        "queries: [u64; 4] = [10, 4, 11, 12];",
    );
    let dictionary = modules::from_source(&source).unwrap();
    check_output(
        &dictionary.to_ir().unwrap(),
        &format!("[10, 4, 12]\n{EXPECTED}"),
    );
    let root = Path::new("examples/inventory");
    let manifest = root.join("Cerune.toml");
    let targets = project::read_targets(&manifest).unwrap();
    for method in METHODS {
        let module = targets.load_application(&manifest, root, method).unwrap();
        let depth = match method {
            "fold" => 4,
            "filter" => 3,
            _ => 2,
        };
        check_saved(&module, EXPECTED, depth);
        let mut program = module.to_ir().unwrap();
        let limit = NonZeroU32::new(depth - 1).unwrap();
        let stop = ir_executor::run_with_call_limit(&program, limit).unwrap_err();
        assert!(stop.call_failure().is_some());
        let site = match method {
            "filter" => "invoke(matches, items[index])",
            "receiver" => "total.stock::record(row.change)",
            "columns" => "stock::record(total, changes[i])",
            _ => "stock::record(total, row.change)",
        };
        assert_eq!(
            module.sources.slice(stop.origin().unwrap().span),
            Some(site)
        );
        assert_eq!(stop.output(), "");
        program.array_heap_limit = if method == "filter" { 96 } else { 0 };
        check_output(&program, EXPECTED);
        if method == "filter" {
            for (limit, site) in [(95, "results"), (0, "array_reserve(results, used + extra)")] {
                program.array_heap_limit = limit;
                check_stop(&module, &program, "allocation-limit-exceeded", site, "");
            }
        }
    }
}

#[test]
fn trace_identifies_the_selected_operation_and_when_the_first_sum_is_ready() {
    for method in METHODS {
        let module = modules::load(&entry(method)).unwrap();
        let program = module.to_ir().unwrap();
        let (result, trace) = ir_executor::run_with_trace(&program, 256);
        assert_eq!(result.unwrap(), EXPECTED, "{method}");
        assert_eq!(trace.incomplete(), None);
        let record = module
            .function_declarations()
            .iter()
            .find(|f| f.name() == "record")
            .unwrap();
        let mut decisions = Vec::new();
        let mut updates = Vec::new();
        let mut callbacks = 0;
        for event in trace.events() {
            match event {
                Event::Branch { taken, site }
                    if matches!(
                        module.sources.slice(site.span),
                        Some(
                            "row.warehouse == id"
                                | "warehouse == id"
                                | "invoke(matches, items[index])"
                        )
                    ) =>
                {
                    decisions.push(*taken)
                }
                Event::Call { function, site } if site.node.is_some() => {
                    let call = module.sources.slice(site.span).unwrap();
                    if call.starts_with("invoke(") {
                        callbacks += 1;
                    }
                    if call.contains("stock::record(") {
                        let target = program
                            .function_definitions
                            .iter()
                            .find(|f| f.id == *function)
                            .unwrap();
                        assert_eq!(target.name, record.resolved_name());
                        updates.push(decisions.len());
                    }
                }
                _ => {}
            }
        }
        let expected: Vec<_> = [10, 4, 11, 12]
            .into_iter()
            .flat_map(|id| [10, 4, 12, 10, 12, 10].map(|warehouse| warehouse == id))
            .collect();
        assert_eq!(decisions, expected, "{method}");
        // Count comparisons completed before each call to record.
        if method == "filter" {
            assert_eq!(updates, [6, 6, 6, 12, 24, 24]);
        } else {
            assert_eq!(updates, [1, 4, 6, 8, 21, 23], "{method}");
        }
        let calls = if matches!(method, "fold" | "filter") {
            24
        } else {
            0
        };
        assert_eq!(callbacks, calls, "{method}");
    }
}

#[test]
fn overflow_in_the_last_warehouse_keeps_the_first_three_reports() {
    let work = Workspace::new();
    let data = include_str!("../../examples/inventory/stock.ceru").replace(
        "[4, 1, 2, -3, -2, 8]",
        "[4, 1, 9223372036854775807, -3, 1, 8]",
    );
    work.put("stock.ceru", &data);
    let prior = EXPECTED.split_once("(12,").unwrap().0;
    for method in METHODS {
        let source = std::fs::read_to_string(entry(method)).unwrap();
        let module = modules::load(&work.put("main.ceru", &source)).unwrap();
        check_stop(
            &module,
            &module.to_ir().unwrap(),
            "integer-overflow",
            "total.net + change",
            prior,
        );
    }
}
