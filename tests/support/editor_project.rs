use super::{definition, location, references, run_pipe, session_for};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn project(root: &Path, name: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
    cmd.args(["project", "lsp", name, "--manifest"])
        .arg(root.join("Cerune.toml"))
        .arg("--allow-read")
        .arg(root);
    cmd
}

fn uri(root: &Path, path: &str) -> String {
    url::Url::from_file_path(root.join(path)).unwrap().into()
}

fn open(uri: &str, text: &str) -> Value {
    json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}})
}

fn edit(uri: &str, version: i32, text: &str) -> Value {
    json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":text}]}})
}

fn formatting(uri: &str, id: i32) -> Value {
    json!({"id":id,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri}}})
}

fn close(uri: &str) -> Value {
    json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}})
}

const APP: &str = "import \"math.ceru\" as m;\r\nfn main() -> void { print(m::one()); }";
const GOOD: &str = "pub fn one() -> i64 { return 1; }";
const MANIFEST: &str = r#"schema=1
[project]
name="desk"
[sources]
roots=["src"]
[targets.app]
kind="application"
entry="src/app.ceru"
[targets.math]
kind="library"
entry="src/math.ceru"
"#;

fn write_project(root: &Path) {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("Cerune.toml"), MANIFEST).unwrap();
    fs::write(root.join("src/app.ceru"), APP).unwrap();
    fs::write(root.join("src/math.ceru"), GOOD).unwrap();
}

fn session(cmd: &mut Command, changes: Vec<Value>) -> Vec<Value> {
    let mut input = vec![json!({"method":"initialize","id":1})];
    input.extend(changes);
    input.extend([
        json!({"method":"shutdown","id":55}),
        json!({"method":"exit"}),
    ]);
    let replies = session_for(cmd, input);
    assert!(replies[0]["result"]["capabilities"].is_object());
    assert_eq!(replies.last().unwrap()["id"], 55);
    replies[1..replies.len() - 1].to_vec()
}

#[test]
fn project_let_rule_guides_diagnostics_and_requested_edits_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    let math = uri(root, "src/math.ceru");
    let outside = uri(root, "other.ceru");
    let text = "pub fn one() -> i64 {\n    x: i64 = 1;\n    return x;\n}\n";
    let shown = text.replace("x: i64", "let x: i64");
    for (setting, current, expected, hint) in [
        ("required", text, shown.as_str(), "--let show"),
        ("forbidden", shown.as_str(), text, "--let hide"),
    ] {
        fs::write(
            root.join("Cerune.toml"),
            format!("{MANIFEST}\n[syntax]\nlet=\"{setting}\"\n"),
        )
        .unwrap();
        let replies = session(
            &mut project(root, "app"),
            vec![
                open(&math, current),
                formatting(&math, 2),
                edit(&math, 2, expected),
                open(&outside, current),
                formatting(&outside, 3),
            ],
        );
        let events: Vec<_> = replies
            .iter()
            .filter(|r| r["params"]["uri"] == math)
            .collect();
        let error = &events[0]["params"]["diagnostics"][0];
        assert!(error["message"].as_str().unwrap().contains(hint));
        assert_eq!(error["range"]["start"], json!({"line":1,"character":4}));
        assert_eq!(events[1]["params"]["diagnostics"], json!([]));
        let reply = |id| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
        assert_eq!(reply(2)[0]["newText"], expected);
        assert_eq!(reply(3), &json!([]));
        assert_eq!(
            fs::read_to_string(root.join("src/math.ceru")).unwrap(),
            GOOD
        );
    }
}

#[test]
fn block_condition_and_function_body_policies_use_unsaved_text_and_offer_edits_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    let math = uri(root, "src/math.ceru");
    let braced = "pub fn one() -> i64 /* 🌊 */ {\n    return 1;\n}\n";
    let indented = "pub fn one() -> i64 /* 🌊 */:\n    return 1;\n";
    let bare = "pub fn one() -> i64 {\n    return if /* 🌊 */ true { 1 } else { 0 };\n}\n";
    let wrapped = "pub fn one() -> i64 {\n    return if /* 🌊 */ (true) { 1 } else { 0 };\n}\n";
    let expression = "pub fn one() -> i64 /* 🌊 */ => 1;\n";
    for (option, policy, current, expected, token) in [
        ("function_bodies", "expression", braced, expression, "{"),
        ("function_bodies", "block", expression, braced, "=>"),
        ("blocks", "indent", braced, indented, "{"),
        ("blocks", "braces", indented, braced, ":"),
        ("conditions", "parenthesized", bare, wrapped, "true"),
        ("conditions", "bare", wrapped, bare, "(true)"),
    ] {
        fs::write(
            root.join("Cerune.toml"),
            format!("{MANIFEST}\n[syntax]\n{option}='{policy}'\n"),
        )
        .unwrap();
        let replies = session(
            &mut project(root, "math"),
            vec![
                open(&math, current),
                formatting(&math, 2),
                edit(&math, 2, expected),
            ],
        );
        let mut events = replies.iter().filter(|r| r["params"]["uri"] == math);
        let error = &events.next().unwrap()["params"]["diagnostics"][0];
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains(&format!("--{} {policy}", option.replace('_', "-"))),
            "{error}"
        );
        let prefix = current.split_once(token).unwrap().0;
        let line = prefix.matches('\n').count();
        let column = prefix.rsplit('\n').next().unwrap().encode_utf16().count();
        assert_eq!(
            error["range"]["start"],
            json!({"line":line,"character":column})
        );
        let result = &replies.iter().find(|r| r["id"] == 2).unwrap()["result"];
        assert_eq!(result[0]["newText"], expected);
        assert_eq!(events.next().unwrap()["params"]["diagnostics"], json!([]));
        assert_eq!(
            fs::read_to_string(root.join("src/math.ceru")).unwrap(),
            GOOD
        );
    }
}

#[test]
fn infer_diagnostics_track_the_unsaved_import_and_its_utf16_positions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    let math = uri(root, "src/math.ceru");
    for (policy, binding, token, hint, corrected) in [
        (
            "required",
            "let x: = 1;",
            ":",
            "--infer show",
            "let x: infer = 1;",
        ),
        (
            "forbidden",
            "x: infer = 1;",
            "infer",
            "--infer hide",
            "x: = 1;",
        ),
    ] {
        fs::write(
            root.join("Cerune.toml"),
            format!("{MANIFEST}\n[syntax]\nlet='{policy}'\ninfer='{policy}'\n"),
        )
        .unwrap();
        let before = "    print(\"青🌙\"); ";
        let input = "    print([\r\nx,2]);print([x,2]);";
        let text = format!(
            "pub fn one() -> i64 {{\r\n{before}{binding}\r\n{input}\r\n    return x;\r\n}}\r\n"
        );
        let arrays = "    print([\n        x,\n        2\n    ]);\n    print([x, 2]);";
        let expected = format!(
            "pub fn one() -> i64 {{\n    print(\"青🌙\");\n    {corrected}\n{arrays}\n    return x;\n}}\n"
        );
        let replies = session(
            &mut project(root, "app"),
            vec![
                open(&math, GOOD),
                edit(&math, 2, &text),
                formatting(&math, 2),
                edit(&math, 3, &expected),
                formatting(&math, 3),
            ],
        );
        let params = &replies[1]["params"];
        assert_eq!(params["uri"], math);
        assert_eq!(params["version"], 2);
        let error = &params["diagnostics"][0];
        assert!(error["message"].as_str().unwrap().contains(hint), "{error}");
        let start = before.encode_utf16().count() + binding.find(token).unwrap();
        assert_eq!(
            error["range"],
            json!({
                "start":{"line":1,"character":start},
                "end":{"line":1,"character":start + token.len()}
            })
        );
        assert_eq!(replies[2]["result"][0]["newText"], expected);
        assert_eq!(
            replies[3]["params"],
            json!({"uri":math,"version":3,"diagnostics":[]})
        );
        assert_eq!(replies[4]["result"], json!([]));
    }
    assert_eq!(
        fs::read_to_string(root.join("src/math.ceru")).unwrap(),
        GOOD
    );
}

#[test]
fn omitted_preferences_and_virtual_documents_preserve_the_original_spellings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    let math = uri(root, "src/math.ceru");
    let original = "pub fn one() -> i64 {\n    let x: infer = 1;\n    y: = x;\n    return y;\n}\n";
    let scratch = "untitled:math";
    for (settings, expected) in [
        ("", original.to_owned()),
        (
            "[syntax]\nlet='required'",
            original.replace("y: =", "let y: ="),
        ),
        (
            "[syntax]\nlet='forbidden'\ninfer='required'",
            original
                .replace("let x:", "x:")
                .replace("y: =", "y: infer ="),
        ),
    ] {
        fs::write(
            root.join("Cerune.toml"),
            format!("{MANIFEST}\n{settings}\n"),
        )
        .unwrap();
        let replies = session(
            &mut project(root, "app"),
            vec![
                open(&math, original),
                formatting(&math, 2),
                open(scratch, "x: = 1;\nlet y: infer = x;\nprint(y);\n"),
                formatting(scratch, 3),
            ],
        );
        if settings.is_empty() {
            assert_eq!(replies[0]["params"]["diagnostics"], json!([]));
            assert_eq!(replies[1]["result"], json!([]));
        } else {
            assert_eq!(replies[1]["result"][0]["newText"], expected);
        }
        assert_eq!(
            replies[2]["params"],
            json!({"uri":scratch,"version":1,"diagnostics":[]})
        );
        assert_eq!(replies[3]["result"], json!([]));
    }
}

#[test]
fn alias_navigation_follows_open_imports_and_clears_stale_locations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    fs::write(
        root.join("Cerune.toml"),
        format!("{MANIFEST}\n[syntax]\nlet='required'\n"),
    )
    .unwrap();
    let app = uri(root, "src/app.ceru");
    let math = uri(root, "src/math.ceru");
    let units = uri(root, "src/units.ceru");
    let saved = format!("pub type Mass = i64;\n{GOOD}");
    let other = "pub type Mass = i64;";
    fs::write(root.join("src/math.ceru"), &saved).unwrap();
    fs::write(root.join("src/units.ceru"), other).unwrap();
    let api = r#"pub import "units.ceru" as Mass;"#;
    fs::write(root.join("src/api.ceru"), api).unwrap();
    let revised = "/* 青🌙 */ pub type Mass = i64;\r\npub fn one() -> Mass { return 1; }";
    let caller = concat!(
        "import \"math.ceru\" as m;\r\n",
        "import \"api.ceru\" as a;\r\n",
        "fn main() -> void {\r\n",
        "    /* 青🌙 */ let weight: m::Mass = m::one();\r\n",
        "    let copy: a::Mass /* 青🌙 */ :: Mass = weight;\r\n",
        "    print(copy);\r\n}\r\n",
    );
    let replies = session(
        &mut project(root, "app"),
        vec![
            open(&app, APP),
            open(&math, revised),
            open(&units, other),
            definition(&units, 2, 0, 9), // The entry has not imported units yet.
            edit(&app, 2, caller),
            definition(&app, 3, 3, 30),
            definition(&app, 4, 4, 35),
            references(&math, 5, 0, 19, false),
            references(&app, 6, 3, 32, true),
            definition(&app, 7, 3, 28), // The second colon in m::Mass.
            references(&app, 8, 3, 33, false), // Just past Mass.
            edit(&app, 3, &caller.replace("let copy", "copy")),
            definition(&app, 9, 3, 30),
            references(&math, 10, 0, 19, true),
            edit(&app, 4, caller),
            definition(&app, 11, 3, 30),
            close(&app),
            references(&math, 12, 0, 19, false),
            open(&app, caller),
            close(&math),
            definition(&app, 13, 3, 30),
            definition(&app, 14, 4, 38),
            definition(&app, 15, 4, 17), // The first Mass names the module.
            references(&units, 16, 0, 9, false),
        ],
    );
    let result = |id: i32| {
        let reply = replies.iter().find(|r| r["id"] == id).unwrap();
        reply.get("result").unwrap_or_else(|| panic!("{reply}"))
    };
    let mass = |uri, line, start| location(uri, line, start, start + 4);
    let declaration = mass(&math, 0, 19);
    let local = mass(&math, 1, 16);
    let imported = mass(&app, 3, 29);
    for id in [2, 7, 8, 9, 10, 13, 15] {
        assert_eq!(result(id), &Value::Null, "request {id}");
    }
    assert_eq!(result(3), &declaration);
    assert_eq!(result(4), &mass(&units, 0, 9));
    for (id, count) in [(5, 2), (6, 3)] {
        let uses = result(id).as_array().unwrap();
        assert_eq!(uses.len(), count, "{uses:?}");
        assert!(uses.contains(&local) && uses.contains(&imported));
        assert_eq!(uses.contains(&declaration), id == 6);
    }
    assert_eq!(result(11), &declaration);
    assert_eq!(result(12), &json!([local]));
    assert_eq!(result(14), &mass(&units, 0, 9));
    assert_eq!(result(16), &json!([mass(&app, 4, 35)]));
    assert_eq!(
        fs::read_to_string(root.join("src/math.ceru")).unwrap(),
        saved
    );
}

#[test]
fn unsaved_import_rechecks_its_caller_and_closing_restores_disk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("青 moon");
    write_project(&root);
    let main = uri(&root, "src/app.ceru");
    let math = uri(&root, "src/math.ceru");
    let missing = "pub fn one() -> i64 {\r\nprint(\"青🌙\");return missing;\r\n}";
    let replies = session(
        &mut project(&root, "app"),
        vec![
            open(&main, APP),
            open(&math, GOOD),
            edit(&math, 2, missing),
            edit(&math, 2, GOOD), // Delayed revision.
            edit(&math, 3, "pub fn other() -> i64 { return 2; }"),
            json!({"id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":main}}}),
            close(&math),
            close(&main),
        ],
    );
    let events = |uri: &str| {
        replies
            .iter()
            .filter(|v| v["params"]["uri"] == uri)
            .map(|v| &v["params"])
            .collect::<Vec<_>>()
    };
    let m = events(&math);
    assert_eq!(m.len(), 4, "{replies:?}");
    assert_eq!(m[0]["diagnostics"], json!([]));
    assert_eq!(m[1]["version"], 2);
    assert_eq!(
        m[1]["diagnostics"][0]["range"],
        json!({"start":{"line":1,"character":20},"end":{"line":1,"character":27}})
    );
    assert_eq!(m[2]["version"], 3);
    assert_eq!(m[2]["diagnostics"], json!([]));
    assert!(m[3].get("version").is_none());
    let a = events(&main);
    assert_eq!(a.len(), 4);
    assert_eq!(a[0]["diagnostics"], json!([]));
    assert_eq!(a[1]["version"], 1);
    assert!(
        a[1]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("one")
    );
    assert_eq!(a[2]["diagnostics"], json!([]));
    assert_eq!(a[2]["version"], 1);
    assert_eq!(
        replies.iter().find(|v| v["id"] == 2).unwrap()["result"][0]["name"],
        "main"
    );
    assert_eq!(
        fs::read_to_string(root.join("src/math.ceru")).unwrap(),
        GOOD
    );
}

#[test]
fn a_buffer_cannot_authorize_an_import_or_replace_a_dependency() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    let dep = root.join("deps/units");
    fs::create_dir_all(dep.join("src")).unwrap();
    fs::write(
        dep.join("Cerune.toml"),
        r#"schema=1
[project]
name="unit"
[sources]
roots=["src"]
[targets.unit]
kind="library"
entry="src/unit.ceru"
[syntax]
let="required"
infer="required"
"#,
    )
    .unwrap();
    let unit = "deps/units/src/unit.ceru";
    let unit_uri = uri(root, unit);
    let saved = "pub fn one() -> i64 {\n    let x: infer = 1;\n    return x;\n}\n";
    fs::write(root.join(unit), saved).unwrap();
    let manifest = root.join("Cerune.toml");
    fs::write(
        &manifest,
        format!("{MANIFEST}\n[syntax]\nlet='forbidden'\ninfer='forbidden'\n[dependencies.units]\npath='deps/units'\n"),
    )
    .unwrap();
    cerune_lang::project::write_dependency_lock(&manifest, root, &root.join("Cerune.lock"))
        .unwrap();
    let locked = fs::read_to_string(&manifest)
        .unwrap()
        .replace("[project]", "[project]\nlock-dependencies=true");
    fs::write(&manifest, locked).unwrap();
    let main = uri(root, "src/app.ceru");
    let text = APP.replace("math.ceru", "pkg:units::unit");
    let replies = session(
        &mut project(root, "app"),
        vec![
            open(&main, &text),
            open(&unit_uri, &saved.replace("one()", "different()")),
            formatting(&unit_uri, 2),
            edit(&main, 2, &text),
            open(&uri(root, "src/unsaved.ceru"), GOOD),
            edit(&main, 3, &APP.replace("math.ceru", "unsaved.ceru")),
            edit(&main, 4, &text),
        ],
    );
    let events: Vec<_> = replies
        .iter()
        .filter(|v| v["params"]["uri"] == main)
        .collect();
    assert_eq!(events.len(), 4, "{replies:?}");
    for i in [0, 1, 3] {
        assert_eq!(events[i]["params"]["diagnostics"], json!([]));
    }
    assert!(
        events[2]["params"]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("unsaved.ceru")
    );
    assert!(!root.join("src/unsaved.ceru").exists());
    let formatted = replies.iter().find(|r| r["id"] == 2).unwrap();
    assert_eq!(formatted["result"], json!([]));

    // Open the dependency as a project to apply its own spelling preferences.
    let direct = session(
        &mut project(&dep, "unit"),
        vec![
            open(&unit_uri, &saved.replace("let x: infer", "x:")),
            formatting(&unit_uri, 3),
            edit(&unit_uri, 2, saved),
        ],
    );
    assert_eq!(
        direct[0]["params"]["diagnostics"].as_array().unwrap().len(),
        1
    );
    assert_eq!(direct[1]["result"][0]["newText"], saved);
    assert_eq!(direct[2]["params"]["diagnostics"], json!([]));
    assert_eq!(fs::read_to_string(root.join(unit)).unwrap(), saved);
    fs::write(root.join(unit), format!("{saved}\n")).unwrap();
    let result = run_pipe(&mut project(root, "app"), b"");
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Cerune.lock"));
}

#[test]
fn explicit_grant_target_and_library_rules_are_required() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    for (cmd, expected) in [
        (&mut project(root, "unknown"), "unknown project target"),
        (
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .args(["project", "lsp", "app", "--manifest"])
                .arg(root.join("Cerune.toml")),
            "usage: cerune project lsp",
        ),
        (
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .args(["project", "lsp", "app", "--manifest"])
                .arg(root.join("Cerune.toml"))
                .arg("--allow-read")
                .arg(root.join("src")),
            "--allow-read must identify",
        ),
    ] {
        let result = run_pipe(cmd, b"");
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains(expected));
    }
    let math = uri(root, "src/math.ceru");
    let out = session(
        &mut project(root, "math"),
        vec![open(&math, "fn main() -> void {}"), edit(&math, 2, GOOD)],
    );
    assert!(
        out[0]["params"]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("library")
    );
    assert_eq!(out[1]["params"]["diagnostics"], json!([]));
}

#[test]
fn edits_outside_the_grant_and_duplicate_uris_cannot_supply_project_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    let app = uri(root, "src/app.ceru");
    let math = uri(root, "src/math.ceru");
    let alias = math.replace("math.ceru", "m%61th.ceru");
    let remote = "file://other.invalid/src/math.ceru";
    fs::write(root.join("outside.ceru"), GOOD).unwrap();
    let bad = "pub fn wrong() -> i64 { return 1; }";
    let replies = session(
        &mut project(root, "app"),
        vec![
            open(&app, APP),
            open(&math, GOOD),
            open(&alias, bad),
            open(remote, APP),
            edit(&app, 2, APP),
            edit(&app, 3, &APP.replace("math.ceru", "../outside.ceru")),
            edit(&app, 4, APP),
        ],
    );
    let denied = &replies
        .iter()
        .find(|m| m["params"]["uri"] == alias)
        .unwrap()["params"];
    assert!(
        denied["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("already open")
    );
    let standalone = &replies
        .iter()
        .find(|m| m["params"]["uri"] == remote)
        .unwrap()["params"];
    assert!(
        standalone["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("relative imports")
    );
    let changes: Vec<_> = replies
        .iter()
        .filter(|m| m["params"]["uri"] == app)
        .map(|m| &m["params"])
        .collect();
    assert_eq!(changes.len(), 4);
    assert_eq!(changes[1]["diagnostics"], json!([]));
    assert_eq!(changes[2]["version"], 3);
    assert!(!changes[2]["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(changes[3]["diagnostics"], json!([]));
}

#[test]
fn errors_in_saved_imports_never_borrow_the_callers_range() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_project(root);
    let broken = GOOD.replace("return 1", "return missing");
    fs::write(root.join("src/math.ceru"), &broken).unwrap();
    let app = uri(root, "src/app.ceru");
    let math = uri(root, "src/math.ceru");
    let replies = session(
        &mut project(root, "app"),
        vec![open(&app, APP), open(&math, GOOD), close(&math)],
    );
    let updates: Vec<_> = replies
        .iter()
        .filter(|m| m["params"]["uri"] == app)
        .collect();
    assert_eq!(updates.len(), 3);
    assert_eq!(updates[1]["params"]["diagnostics"], json!([]));
    for i in [0, 2] {
        let err = &updates[i]["params"]["diagnostics"][0];
        assert!(
            err["message"].as_str().unwrap().contains("src/math.ceru"),
            "{err}"
        );
        assert_eq!(err["range"]["start"], json!({"line":0,"character":0}));
        assert_eq!(err["range"]["end"], err["range"]["start"]);
    }
}
