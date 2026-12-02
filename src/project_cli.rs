use crate::project;
use std::path::Path;

pub fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let args: Vec<_> = args.collect();
    let (args, json) = match args.last().map(String::as_str) {
        Some("--json") => (&args[..args.len() - 1], true),
        _ => (&args[..], false),
    };
    if args.first().is_some_and(|s| s == "test") {
        return test(&args[1..], json);
    }
    if let [command, option, file, allow, directory] = args
        && command == "check"
        && option == "--manifest"
        && allow == "--allow-read"
    {
        let list = project::check_targets(Path::new(file), Path::new(directory))?;
        if json {
            println!(
                "{}",
                serde_json::json!({"schema":"cerune-project-check-v1","project":list.project.name,"checked":list.targets})
            );
        } else {
            for (name, target) in list.targets {
                println!("OK\t{name}\t{}", target.entry);
            }
        }
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "check") {
        return Err("usage: cerune project check --manifest <path> --allow-read <project-directory> [--json]".into());
    }
    let [command, option, file] = args else {
        return Err("usage: cerune project list --manifest <path> [--json]".into());
    };
    if command != "list" || option != "--manifest" {
        return Err("usage: cerune project list --manifest <path> [--json]".into());
    }
    let list = project::read_targets(Path::new(file))?;
    if json {
        println!(
            "{}",
            serde_json::to_string(&list).map_err(|e| e.to_string())?
        );
    } else {
        println!("project\t{}", list.project.name);
        for (name, target) in list.targets {
            let default = if list.project.default_target.as_ref() == Some(&name) {
                "\t(default)"
            } else {
                ""
            };
            println!("{name}\t{}\t{}{default}", target.kind, target.entry);
        }
    }
    Ok(())
}

fn test(args: &[String], json: bool) -> Result<(), String> {
    const USAGE: &str = "usage: cerune project test --manifest <path> --tests <path> --allow-read <project-directory> [--json] or cerune project test <list|plan> --manifest <path> --tests <path> [--json]";
    if let [manifest, file, tests, cases, allow, directory] = args
        && manifest == "--manifest"
        && tests == "--tests"
        && allow == "--allow-read"
    {
        #[cfg(any(unix, windows))]
        return project::runner::suite(
            Path::new(file),
            Path::new(cases),
            Path::new(directory),
            json,
        );
        #[cfg(not(any(unix, windows)))]
        return Err("project tests require a supported host filesystem".into());
    }
    #[cfg(any(unix, windows))]
    if let [
        action,
        manifest,
        file,
        tests,
        cases,
        allow,
        directory,
        name,
        route,
        digest,
    ] = args
        && action == "--case-worker"
        && manifest == "--manifest"
        && tests == "--tests"
        && allow == "--allow-read"
    {
        return project::runner::worker(
            Path::new(file),
            Path::new(cases),
            Path::new(directory),
            name,
            route,
            digest,
        );
    }
    let [action, manifest_flag, project_file, tests_flag, tests_file] = args else {
        return Err(USAGE.into());
    };
    if !matches!(action.as_str(), "list" | "plan")
        || manifest_flag != "--manifest"
        || tests_flag != "--tests"
    {
        return Err(USAGE.into());
    }
    let plan = project::testing::plan(Path::new(project_file), Path::new(tests_file))?;
    if json {
        if action == "plan" {
            println!(
                "{}",
                serde_json::to_string(&plan).map_err(|e| e.to_string())?
            );
        } else {
            let tests: std::collections::BTreeMap<_, _> = plan
                .tests
                .iter()
                .map(|(name, t)| {
                    (
                        name,
                        serde_json::json!({"target":t.case.target,"entry":t.entry}),
                    )
                })
                .collect();
            println!(
                "{}",
                serde_json::json!({"schema":"cerune-project-test-list-v1","project":plan.project,"tests":tests})
            );
        }
    } else {
        println!("project\t{}", plan.project);
        for (name, t) in plan.tests {
            println!("{name}\t{}\t{}", t.case.target, t.entry);
            if action == "plan" {
                println!(
                    "  {}",
                    serde_json::to_string(&t.case).map_err(|e| e.to_string())?
                );
            }
        }
    }
    Ok(())
}
