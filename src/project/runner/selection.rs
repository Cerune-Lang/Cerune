//! Resolve each case once, using the order in the manifest's route list.
use super::{PlannedCase, Route, TestPlan, settings};
use serde::Serialize;
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

#[derive(Serialize)]
pub struct Selection<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) target: Option<&'a str>,
    pub(crate) case: Option<&'a str>,
    pub(crate) route: Option<&'a str>,
}

pub(super) struct Schedule<'a> {
    pub(super) tests: Vec<(&'a str, &'a PlannedCase, &'a [Route])>,
    pub(super) selected_runs: usize,
    pub(super) registered_runs: usize,
}

impl Selection<'_> {
    pub(super) fn filtered(&self) -> bool {
        self.target.is_some() || self.case.is_some() || self.route.is_some()
    }

    pub(super) fn resolve<'a>(&self, plan: &'a TestPlan) -> Result<Schedule<'a>, String> {
        if plan.tests.is_empty() {
            return Err("no registered test cases".into());
        }
        let mut tests = Vec::new();
        let mut registered_runs = 0;
        let mut selected_runs = 0;
        for (name, planned) in &plan.tests {
            let routes = planned.case.planned_routes();
            registered_runs += routes.len();
            if self.case.is_some_and(|wanted| wanted != name)
                || self
                    .target
                    .is_some_and(|wanted| wanted != planned.case.target)
            {
                continue;
            }
            let routes = match self.route {
                None => routes,
                Some(wanted) => {
                    let Some(route) = routes.iter().find(|r| r.name() == wanted) else {
                        continue;
                    };
                    std::slice::from_ref(route)
                }
            };
            selected_runs += routes.len();
            tests.push((name.as_str(), planned, routes));
        }
        if selected_runs == 0 {
            return Err("no registered case and route match the selection".into());
        }
        Ok(Schedule {
            tests,
            selected_runs,
            registered_runs,
        })
    }
}

pub fn preview(
    manifest: &Path,
    tests: &Path,
    selection: Selection,
    as_json: bool,
) -> Result<(), String> {
    let (_, plan, digest) = settings(manifest, tests)?;
    let Schedule {
        tests,
        selected_runs,
        registered_runs,
    } = selection.resolve(&plan)?;
    if as_json {
        // Include only the identifiers needed to choose runs. A full PlannedCase
        // also contains inputs, fixture data and expected output.
        let cases: BTreeMap<_, _> = tests
            .into_iter()
            .map(|(name, planned, routes)| {
                (
                    name,
                    json!({"target":planned.case.target,"entry":planned.entry,"routes":routes}),
                )
            })
            .collect();
        println!(
            "{}",
            json!({
                "schema":"cerune-project-test-preview-v1", "project":plan.project,
                "plan_sha256":digest, "selection":selection, "tests":cases,
                "selected_runs":selected_runs, "registered_runs":registered_runs
            })
        );
    } else {
        println!("project\t{}", plan.project);
        for (name, planned, routes) in tests {
            let routes = routes
                .iter()
                .map(|r| r.name())
                .collect::<Vec<_>>()
                .join(",");
            println!(
                "{name}\t{}\t{}\t{routes}",
                planned.case.target, planned.entry
            );
        }
        println!("{selected_runs} of {registered_runs} registered runs selected");
        println!("plan-sha256\t{digest}");
    }
    Ok(())
}
