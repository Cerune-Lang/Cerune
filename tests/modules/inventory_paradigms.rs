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

const STOCK: &str = include_str!("../../examples/inventory/stock.ceru");

fn overflowing_stock() -> String {
    STOCK.replace(
        "[4, 1, 2, -3, -2, 8]",
        "[4, 1, 9223372036854775807, -3, 1, 8]",
    )
}

#[test]
fn overflow_in_the_last_warehouse_keeps_the_first_three_reports() {
    let work = Workspace::new();
    work.put("stock.ceru", &overflowing_stock());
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

fn check_profile([prefix, infer, blocks, conditions, bodies]: [&str; 5]) -> Vec<String> {
    use cerune_lang::format::format_with_style;

    let work = Workspace::new();
    let base = include_str!("../../examples/inventory/Cerune.toml");
    let rules = format!(
        "[syntax]\nlet = '{prefix}'\ninfer = '{infer}'\nblocks = '{blocks}'\nconditions = '{conditions}'\nfunction_bodies = '{bodies}'\n"
    );
    let manifest = work.put("Cerune.toml", &format!("{base}\n{rules}"));
    let targets = project::read_targets(&manifest).unwrap();
    let style = targets.syntax.unwrap().format_style();
    let save = |name: &str, original: &str| {
        let text = format_with_style(original, style).unwrap();
        assert_eq!(
            format_with_style(&text, style).unwrap(),
            text,
            "{name}\n{rules}"
        );
        work.put(&format!("{name}.ceru"), &text);
        text
    };

    // Count the six formatted sources together, before changing the input for overflow.
    let mut sources = Vec::new();
    for method in METHODS {
        let original = std::fs::read_to_string(entry(method)).unwrap();
        sources.push(save(method, &original));
    }
    sources.push(save("stock", STOCK));
    let prior = EXPECTED.split_once("(12,").unwrap().0;
    for overflow in [false, true] {
        if overflow {
            save("stock", &overflowing_stock());
        }
        for method in METHODS {
            let module = targets
                .load_application(&manifest, &work.0, method)
                .unwrap_or_else(|error| panic!("{method}\n{rules}{error}"));
            let mut program = module.to_ir().unwrap();
            program.array_heap_limit = if method == "filter" { 96 } else { 0 };
            if overflow {
                check_stop(
                    &module,
                    &program,
                    "integer-overflow",
                    "total.net + change",
                    prior,
                );
            } else {
                check_output(&program, EXPECTED);
            }
        }
    }
    sources
}

#[test]
fn contrasting_inventory_profiles() {
    let braces = check_profile(["required", "required", "braces", "parenthesized", "block"]);
    let indent = check_profile(["forbidden", "forbidden", "indent", "bare", "expression"]);
    assert_ne!(braces, indent);
}

#[test]
#[ignore = "runs all 243 profiles with normal and overflowing stock on every route"]
fn all_inventory_profiles() {
    use std::collections::BTreeMap;

    let mut groups = BTreeMap::new();
    let words = ["optional", "required", "forbidden"];
    for prefix in words {
        for infer in words {
            for blocks in ["either", "braces", "indent"] {
                for conditions in ["either", "parenthesized", "bare"] {
                    for bodies in ["either", "block", "expression"] {
                        let sources = check_profile([prefix, infer, blocks, conditions, bodies]);
                        *groups.entry(sources).or_insert(0usize) += 1;
                    }
                }
            }
        }
    }

    let profiles = groups.values().sum::<usize>();
    let runs = profiles * METHODS.len() * super::project_routes().len();
    let mut distribution = BTreeMap::new();
    for &count in groups.values() {
        *distribution.entry(count).or_insert(0) += 1;
    }
    println!(
        "{profiles} profiles produced {} distinct sets of six source files",
        groups.len()
    );
    println!("Profiles per set -> number of sets = {distribution:?}");
    println!("{runs} normal runs and {runs} overflow stops");
    assert_eq!(profiles, 243);
    assert_eq!(groups.len(), 32);
}
