use crate::project;
use std::path::Path;

pub fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let args: Vec<_> = args.collect();
    let (args, json) = match args.last().map(String::as_str) {
        Some("--json") => (&args[..args.len() - 1], true),
        _ => (&args[..], false),
    };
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
