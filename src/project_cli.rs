use crate::project;
use std::path::Path;

pub fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let args: Vec<_> = args.collect();
    let (args, json) = match args.last().map(String::as_str) {
        Some("--json") => (&args[..args.len() - 1], true),
        _ => (&args[..], false),
    };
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
