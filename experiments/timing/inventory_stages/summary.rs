//! Summarize one complete measurement. The middle columns are fixed labels
//! produced by timing.rs, so they can be checked together as one key.
use super::{MEASURE_ROUNDS, METHODS, PROFILES, VALIDATION_ROUNDS};
use cerune_lang::mir::ssa::Pass;
use std::{collections::BTreeMap, fmt::Write};

fn median(sorted: &[u128]) -> String {
    let a = sorted[(sorted.len() - 1) / 2];
    let b = sorted[sorted.len() / 2];
    let half = if a % 2 == b % 2 { "" } else { ".5" };
    format!("{}{half}", a.midpoint(b))
}

fn write_row(csv: &mut String, key: &str, mut ns: Vec<u128>) {
    ns.sort_unstable();
    let n = ns.len();
    let q1 = median(&ns[..n / 2]);
    let q3 = median(&ns[n.div_ceil(2)..]);
    writeln!(csv, "{key},{n},{q1},{},{q3}", median(&ns)).unwrap();
}

pub(super) fn from_stdin() -> Result<String, String> {
    let raw =
        std::io::read_to_string(std::io::stdin()).map_err(|e| format!("cannot read input: {e}"))?;
    report(&raw)
}

pub(super) fn report(input: &str) -> Result<String, String> {
    let mut lines = input.trim_start_matches('\u{feff}').lines();
    let (labels, rounds) = match lines.next() {
        Some("round,profile,method,kind,stage,ns") => ("profile,method,kind,stage", MEASURE_ROUNDS),
        // Older recordings include just the two operations, for 80 rounds.
        Some("round,stage,operation,ns") => ("stage,operation", 80),
        Some("round,stage,phase,ns") => ("stage,phase", VALIDATION_ROUNDS),
        _ => return Err("expected a CSV header from measure or validation".into()),
    };
    let mut groups = BTreeMap::<String, BTreeMap<usize, u128>>::new();
    let mut totals = Vec::new();
    if labels.starts_with("stage,") {
        let phases: &[&str] = if labels == "stage,operation" {
            &["validate", "run"]
        } else {
            &["validate", "run", "prepared"]
        };
        for stage in ["ssa"].into_iter().chain(Pass::ALL.map(Pass::name)) {
            for operation in phases {
                groups.insert(format!("{stage},{operation}"), BTreeMap::new());
            }
        }
    } else {
        for (profile, _) in PROFILES {
            for method in METHODS {
                let build = |stage: &str| format!("{profile},{method},build,{stage}");
                groups.insert(build("load"), BTreeMap::new());
                for stage in ["hir", "mir", "ssa", "vm"]
                    .into_iter()
                    .chain(Pass::ALL.map(Pass::name))
                {
                    let stages: &[&str] = match stage {
                        "hir" => &["load", "hir"],
                        "mir" => &["load", "hir", "mir"],
                        "ssa" => &["load", "hir", "mir", "ssa"],
                        "vm" => &["load", "hir", "vm"],
                        pass => &["load", "hir", "mir", "ssa", pass],
                    };
                    let run = format!("{profile},{method},run,{stage}");
                    groups.insert(build(stage), BTreeMap::new());
                    groups.insert(run.clone(), BTreeMap::new());
                    let mut parts: Vec<_> = stages.iter().copied().map(build).collect();
                    parts.push(run);
                    totals.push((format!("{profile},{method},total,{stage}"), parts));
                }
            }
        }
    }

    for (index, line) in lines.enumerate() {
        let number = index + 2;
        let malformed = || format!("line {number}: expected round, labels and nanoseconds");
        let (round, rest) = line.split_once(',').ok_or_else(malformed)?;
        let (key, ns) = rest.rsplit_once(',').ok_or_else(malformed)?;
        if !round.bytes().all(|b| b.is_ascii_digit()) || !ns.bytes().all(|b| b.is_ascii_digit()) {
            return Err(malformed());
        }
        let round = round
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=rounds).contains(n))
            .ok_or_else(|| format!("line {number}: expected a round from 1 to {rounds}"))?;
        let ns = ns
            .parse::<u128>()
            .map_err(|_| format!("line {number}: expected integer nanoseconds"))?;
        let series = groups
            .get_mut(key)
            .ok_or_else(|| format!("line {number}: unknown measurement '{key}'"))?;
        if series.insert(round, ns).is_some() {
            return Err(format!(
                "line {number}: duplicate '{key}' for round {round}"
            ));
        }
    }

    let mut csv = format!("{labels},samples,q1_ns,median_ns,q3_ns\n");
    for (key, series) in &groups {
        if let Some(round) = (1..=rounds).find(|n| !series.contains_key(n)) {
            return Err(format!("missing '{key}' for round {round}"));
        }
        write_row(&mut csv, key, series.values().copied().collect());
    }
    // Join the component times by round before calculating quantiles.
    for (key, parts) in totals {
        let mut sums = vec![0u128; rounds];
        for part in parts {
            for (&round, &ns) in &groups[&part] {
                let sum = &mut sums[round - 1];
                *sum = sum
                    .checked_add(ns)
                    .ok_or_else(|| format!("nanosecond overflow in '{key}' for round {round}"))?;
            }
        }
        write_row(&mut csv, &key, sums);
    }
    Ok(csv)
}
