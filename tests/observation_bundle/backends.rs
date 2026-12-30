use super::{Scratch, TARGETS, success};
use serde_json::{Value, json};
use std::{path::Path, process::Command};

fn backends(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cerune"))
        .current_dir(dir)
        .env("PATH", dir)
        .arg("backends")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn backends_reports_emitters_and_unchecked_external_steps_in_both_formats() {
    let scratch = Scratch::new();
    #[cfg(unix)]
    for name in ["cc", "gcc", "clang", "qbe", "wat2wasm", "node", "wasmtime"] {
        use std::{fs, os::unix::fs::PermissionsExt};
        let tool = scratch.0.join(name);
        fs::write(&tool, "#!/bin/sh\n: > tool-started\n").unwrap();
        fs::set_permissions(tool, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let plain = backends(&scratch.0, &[]);
    let encoded = backends(&scratch.0, &["--json"]);
    success(&plain);
    success(&encoded);
    assert!(!scratch.0.join("tool-started").exists());
    let text = String::from_utf8(plain.stdout).unwrap();
    let inventory: Value = serde_json::from_slice(&encoded.stdout).unwrap();
    assert_eq!(inventory["schema"], "cerune-backends-v1");
    let rows = inventory["backends"].as_array().unwrap();
    let expected = [
        ("c", ".c", "optional"),
        ("llvm", ".ll", "required"),
        ("qbe", ".ssa", "required"),
        ("wat", ".wat", "none"),
    ];
    assert_eq!(rows.len(), expected.len());
    let mut lines = text.lines();
    for (row, (name, extension, target)) in rows.iter().zip(expected) {
        let enabled = name != "qbe" || cfg!(feature = "backend-qbe");
        let command = format!("emit-{name}");
        let link = if name == "wat" {
            "not-applicable"
        } else {
            "unchecked"
        };
        assert_eq!(row["name"], name);
        assert_eq!(row["command"], command);
        assert_eq!(row["extension"], extension);
        assert!(
            row["format"].as_str().is_some_and(|s| !s.is_empty()),
            "{row}"
        );
        assert_eq!(row["target_option"], target);
        assert_eq!(row["implemented"], enabled);
        assert_eq!(row["can_emit"], enabled);
        assert_eq!(row["link"], link);
        assert_eq!(row["run"], "unchecked");
        assert_eq!(
            row["targets"],
            if name == "wat" {
                json!(["wasm32"])
            } else {
                json!(TARGETS)
            }
        );
        let feature = (name == "qbe").then_some("backend-qbe");
        assert_eq!(row.get("cargo_feature"), Some(&json!(feature)));
        let expected_tools: &[(&str, &str)] = match name {
            "c" => &[("cc", "compile/link")],
            "llvm" => &[("clang", "compile/link")],
            "qbe" => &[("qbe", "lower"), ("clang", "assemble/link")],
            "wat" => &[("wat2wasm", "assemble"), ("node", "run")],
            _ => unreachable!(),
        };
        let tools = row["tools"].as_array().unwrap();
        assert_eq!(tools.len(), expected_tools.len(), "{name}");
        let mut descriptions = Vec::new();
        for (tool, &(executable, role)) in tools.iter().zip(expected_tools) {
            assert_eq!(tool["name"], executable, "{name}");
            assert_eq!(tool["role"], role, "{name}");
            descriptions.push(match tool.get("ci_version") {
                Some(Value::Null) => format!("{executable} ({role})"),
                Some(Value::String(version)) => format!("{executable} {version} ({role})"),
                _ => panic!("invalid ci_version in {tool}"),
            });
        }

        let line = lines
            .find(|line| line.split_whitespace().next() == Some(name))
            .unwrap();
        assert!(line.contains(&command), "{line}");
        assert!(
            line.contains(if enabled {
                "implementation=enabled"
            } else {
                "implementation=disabled"
            }),
            "{line}"
        );
        assert!(
            line.contains(if enabled { "emit=yes" } else { "emit=no" }),
            "{line}"
        );
        assert!(line.contains(&format!("link={link}")), "{line}");
        assert!(line.contains("run=unchecked"), "{line}");
        let tools_line = lines
            .find_map(|line| line.strip_prefix("  tools="))
            .unwrap();
        assert_eq!(tools_line, descriptions.join(", "), "{name}");
    }
}

#[test]
fn backends_rejects_unknown_or_duplicate_options() {
    let scratch = Scratch::new();
    for args in [&["--probe"][..], &["--json", "--json"], &["c"]] {
        let out = backends(&scratch.0, args);
        assert!(!out.status.success(), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("usage: cerune backends [--json]"));
    }
}

#[cfg(not(feature = "backend-qbe"))]
#[test]
fn disabled_qbe_rejects_single_and_mixed_emissions_before_writing() {
    use std::fs;

    let scratch = Scratch::new();
    let input = scratch.0.join("main.ceru");
    fs::write(&input, "print(1);").unwrap();
    let direct = scratch.0.join("program.ssa");
    let bundle = scratch.0.join("bundle");
    let reject = || {
        for (command, destination, flags) in [
            ("emit-qbe", &direct, &[][..]),
            ("observe", &bundle, &["--emit", "c", "--emit", "qbe"]),
        ] {
            let mut args = vec!["--target", TARGETS[0], "-o", destination.to_str().unwrap()];
            args.extend_from_slice(flags);
            let result = super::cli(command, &input, &args);
            assert!(!result.status.success(), "{command}");
            assert!(result.stdout.is_empty());
            let reason = String::from_utf8(result.stderr).unwrap();
            assert!(reason.contains("QBE backend is disabled"), "{reason}");
            assert!(reason.contains("--features backend-qbe"), "{reason}");
            if command == "observe" {
                assert!(reason.contains("--emit qbe"), "{reason}");
            }
        }
    };

    reject();
    assert!(!direct.exists());
    assert!(!bundle.exists());
    fs::write(&direct, b"keep QBE").unwrap();
    fs::create_dir(&bundle).unwrap();
    fs::write(bundle.join("program.c"), b"keep C").unwrap();
    fs::write(bundle.join("manifest.json"), b"keep index").unwrap();
    reject();
    assert_eq!(fs::read(direct).unwrap(), b"keep QBE");
    assert_eq!(fs::read(bundle.join("program.c")).unwrap(), b"keep C");
    assert_eq!(
        fs::read(bundle.join("manifest.json")).unwrap(),
        b"keep index"
    );
    assert_eq!(fs::read_dir(bundle).unwrap().count(), 2);
}
