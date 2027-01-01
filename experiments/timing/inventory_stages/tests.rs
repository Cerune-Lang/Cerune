use super::{Inventory, METHODS, PROFILES, check, timing};
use cerune_lang::mir::ssa::Pass;
use std::{collections::BTreeSet, fmt::Write};

// Require each label exactly once. The clock may report any duration, including zero.
fn samples<'a>(csv: &'a str, header: &str) -> BTreeSet<&'a str> {
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some(header));
    let mut keys = BTreeSet::new();
    for line in lines {
        let (key, ns) = line.rsplit_once(',').unwrap();
        assert!(ns.parse::<u128>().is_ok(), "{line}");
        assert!(keys.insert(key), "duplicate {key}");
    }
    keys
}

#[test]
fn measure_covers_each_build_and_run_for_every_input() {
    let csv = timing::measure(&Inventory::prepare(), 0, 1);
    let mut keys = samples(&csv, "round,profile,method,kind,stage,ns");
    for (profile, _) in PROFILES {
        for method in METHODS {
            let prefix = format!("1,{profile},{method}");
            assert!(keys.remove(format!("{prefix},build,load").as_str()));
            for stage in ["hir", "mir", "ssa", "vm"]
                .into_iter()
                .chain(Pass::ALL.map(Pass::name))
            {
                for kind in ["build", "run"] {
                    let key = format!("{prefix},{kind},{stage}");
                    assert!(keys.remove(key.as_str()), "missing {key}");
                }
            }
        }
    }
    assert!(keys.is_empty(), "{keys:?}");
}

#[test]
fn validation_excludes_warmup_and_times_each_program_in_three_ways() {
    let csv = timing::validation(&Inventory::prepare(), 1, 2);
    let mut keys = samples(&csv, "round,stage,phase,ns");
    for round in 1..=2 {
        for stage in ["ssa"].into_iter().chain(Pass::ALL.map(Pass::name)) {
            for operation in ["validate", "run", "prepared"] {
                let key = format!("{round},{stage},{operation}");
                assert!(keys.remove(key.as_str()), "missing {key}");
            }
        }
    }
    assert!(keys.is_empty(), "{keys:?}");
}

#[test]
fn checked_profiles_agree_on_static_counts_and_output() {
    let inventory = Inventory::prepare();
    for method in METHODS {
        assert_eq!(
            inventory.limits[method],
            if method == "filter" { 96 } else { 0 }
        );
    }
    let csv = check::report(&inventory);
    let mut lines = csv.lines();
    let header = lines.next().unwrap();
    assert_eq!(
        header,
        "method,instructions,folded,copies,sccp_replaced,sccp_resolved,sccp_removed,sccp_blocks_removed,hoisted"
    );
    for method in METHODS {
        let mut fields = lines.next().unwrap().split(',');
        assert_eq!(fields.next(), Some(method));
        let counts: Vec<_> = fields
            .map(|field| field.parse::<usize>().unwrap())
            .collect();
        assert_eq!(counts.len() + 1, header.split(',').count());
        assert!(counts[0] > 0);
    }
    assert_eq!(lines.next(), None);
}

#[test]
fn route_totals_use_the_components_of_the_same_round() {
    // The slow loads and slow executions occur in different rounds.
    // Each median is small on its own, but half the totals include 100 extra ns.
    let mut raw = String::from("round,profile,method,kind,stage,ns\n");
    for round in 1..=super::MEASURE_ROUNDS {
        let load = if round.is_multiple_of(4) { 100 } else { 0 };
        let run = if round % 4 == 1 { 101 } else { 1 };
        for (profile, _) in PROFILES {
            for method in METHODS {
                let key = format!("{round},{profile},{method}");
                writeln!(raw, "{key},build,load,{load}").unwrap();
                for (stage, ns) in [("hir", 2), ("mir", 4), ("ssa", 8), ("vm", 16)]
                    .into_iter()
                    .chain(Pass::ALL.map(|pass| (pass.name(), 32)))
                {
                    writeln!(raw, "{key},build,{stage},{ns}\n{key},run,{stage},{run}").unwrap();
                }
            }
        }
    }
    let csv = super::summary::report(&raw).unwrap();
    assert_eq!(
        csv.lines().next(),
        Some("profile,method,kind,stage,samples,q1_ns,median_ns,q3_ns")
    );
    for (stage, base) in [("hir", 3), ("mir", 7), ("ssa", 15), ("vm", 19)]
        .into_iter()
        .chain(Pass::ALL.map(|pass| (pass.name(), 47)))
    {
        let expected = format!(
            "indent,fold,total,{stage},40,{base},{},{}",
            base + 50,
            base + 100
        );
        assert!(csv.lines().any(|line| line == expected), "{expected}");
    }
    let overflow = raw.replacen("build,load,0", &format!("build,load,{}", u128::MAX), 1);
    assert!(
        super::summary::report(&overflow)
            .unwrap_err()
            .contains("overflow")
    );
}

#[test]
fn validation_summary_preserves_half_nanoseconds_and_rejects_incomplete_input() {
    let mut raw = String::from("round,stage,operation,ns\n");
    for round in (1..=80).rev() {
        for stage in ["ssa"].into_iter().chain(Pass::ALL.map(Pass::name)) {
            writeln!(
                raw,
                "{round},{stage},validate,{round}\n{round},{stage},run,0"
            )
            .unwrap();
        }
    }
    let csv = super::summary::report(&raw).unwrap();
    assert_eq!(
        csv.lines().next(),
        Some("stage,operation,samples,q1_ns,median_ns,q3_ns")
    );
    assert!(
        csv.lines()
            .any(|line| line == "ssa,validate,80,20.5,40.5,60.5")
    );
    assert!(csv.lines().any(|line| line == "ssa,run,80,0,0,0"));
    let missing = raw.trim_end().rsplit_once('\n').unwrap().0;
    assert!(
        super::summary::report(missing)
            .unwrap_err()
            .contains("missing")
    );
    for (extra, reason) in [
        ("1,ssa,validate,0", "duplicate"),
        ("1,ssa,run,-1", "expected"),
        ("1,ssa,unknown,0", "unknown"),
        ("0,ssa,run,0", "round"),
    ] {
        let error = super::summary::report(&format!("{raw}{extra}")).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn current_recording_requires_every_prepared_run() {
    let mut raw = String::from("round,stage,phase,ns\n");
    for round in 1..=super::VALIDATION_ROUNDS {
        for stage in ["ssa"].into_iter().chain(Pass::ALL.map(Pass::name)) {
            writeln!(raw, "{round},{stage},validate,5\n{round},{stage},run,11").unwrap();
            if stage != "ssa" {
                writeln!(raw, "{round},{stage},prepared,3").unwrap();
            }
        }
    }
    assert_eq!(
        super::summary::report(&raw).unwrap_err(),
        "missing 'ssa,prepared' for round 1"
    );
    for round in 1..=super::VALIDATION_ROUNDS {
        writeln!(raw, "{round},ssa,prepared,4").unwrap();
    }
    let report = super::summary::report(&raw).unwrap();
    assert!(report.lines().any(|line| line == "ssa,prepared,90,4,4,4"));
    writeln!(raw, "2,ssa,prepared,9").unwrap();
    assert!(
        super::summary::report(&raw)
            .unwrap_err()
            .contains("duplicate")
    );
}
