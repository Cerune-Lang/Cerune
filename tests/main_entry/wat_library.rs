use cerune_lang::{bytecode, codegen::wat, ir, modules};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cerune"))
        .current_dir(root)
        .arg("emit-wat-library")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn library_matches_the_api_and_only_records_source_text_on_request() {
    let dir = tempfile::Builder::new()
        .prefix("private-workspace-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let input = root.join("public.ceru");
    fs::write(
        root.join("helper.ceru"),
        "// import-note\npub fn twice(x:i32)->i32{return x+x;}",
    )
    .unwrap();
    fs::write(
        &input,
        "// source-note\nimport \"helper.ceru\" as h;
        pub fn scale(n:i32)->i32{return h::twice(n);}
        pub fn echo(x:f64)->f64{return x;}
        pub fn single(x:f32)->f32{return x;}",
    )
    .unwrap();
    let source = modules::load(&input).unwrap();
    let library = wat::emit_library(&source, &["echo", "scale", "single"]).unwrap();
    let program = library.program();
    let common = [
        ("library.wat", library.wat().to_owned()),
        ("library.mjs", library.javascript()),
        ("library.d.mts", library.typescript()),
        ("exports.json", library.export_manifest()),
    ];
    let extra = [
        ("sources.json", source.source_manifest()),
        ("source.ceir", ir::text::emit(program)),
        (
            "source.cebc",
            bytecode::format_program(&bytecode::lower(program).unwrap()),
        ),
        ("plain.wat", wat::emit_wat(program).unwrap()),
    ];
    for (name, include) in [("web", false), ("review", true)] {
        let mut args = vec![
            input.to_str().unwrap(),
            "--export",
            "echo",
            "--export",
            "scale",
            "--export",
            "single",
        ];
        if include {
            args.push("--include-sources");
        }
        args.extend(["-o", name]);
        let result = cli(root, &args);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(result.stdout.is_empty());
        let output = root.join(name);
        let observed = if include { &extra[..] } else { &[] };
        assert_eq!(
            fs::read_dir(&output).unwrap().count(),
            common.len() + observed.len()
        );
        for (file, expected) in common.iter().chain(observed) {
            assert_eq!(
                fs::read_to_string(output.join(file)).unwrap(),
                *expected,
                "{file}"
            );
        }
        for (_, text) in &common {
            assert!(!text.contains("private-workspace-"));
            assert!(!text.contains("source-note") && !text.contains("import-note"));
        }
    }
}

#[test]
fn failure_keeps_prior_files_and_never_leaves_a_partial_library() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("lib.ceru"),
        "pub fn f()->i32{return 1;} fn g()->i32{return 2;}",
    )
    .unwrap();
    for args in [
        vec![],
        vec!["--export", "f", "--export", "f"],
        vec!["--export", "g"],
        vec!["--export", "unknown"],
        vec!["--export", "f", "--include-sources", "--include-sources"],
        vec!["--export", "f", "-o", "other"],
        vec!["--export", "f", "--with-trace"],
        vec!["--export"],
    ] {
        let mut full = vec!["lib.ceru"];
        full.extend(args);
        full.extend(["-o", "output"]);
        let result = cli(root, &full);
        assert!(
            !result.status.success() && !result.stderr.is_empty(),
            "{full:?}"
        );
        assert!(!root.join("output").exists() && !root.join("other").exists());
    }
    fs::create_dir(root.join("output")).unwrap();
    let keep = root.join("output/library.wat");
    fs::write(&keep, b"keep this").unwrap();
    let result = cli(root, &["lib.ceru", "--export", "f", "-o", "output"]);
    assert!(!result.status.success());
    assert_eq!(fs::read(&keep).unwrap(), b"keep this");
    assert_eq!(fs::read_dir(root.join("output")).unwrap().count(), 1);
}
