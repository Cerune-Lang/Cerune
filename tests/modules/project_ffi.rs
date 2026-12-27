use super::super::ffi::probe;
use super::{MANIFEST, failure, pin, plan, project, run};
use std::path::Path;

#[test]
fn ffi_requires_an_explicit_plan_before_reading_the_registration_file() {
    let w = project();
    let config = ["--ffi-config", "not-present.json"];
    failure(run(&w, Some(&pin(&w)), &config), "requests no FFI targets");
    w.put(
        "Cerune.permissions.toml",
        "schema=1\n[run.copy]\nffi-targets=['measure']",
    );
    let approved = pin(&w);
    failure(run(&w, None, &config), "--permissions-sha256");
    failure(
        run(
            &w,
            None,
            &["--saved-grant", "notes", "--ffi-config", "not-present.json"],
        ),
        "saved file grants cannot connect C functions",
    );
    w.put(
        "Cerune.permissions.toml",
        "schema=1\n[run.copy]\nffi-targets=['another']",
    );
    failure(
        run(&w, Some(&approved), &config),
        "differ from the approved",
    );
    w.put(
        "Cerune.toml",
        &MANIFEST.replace("run-permissions = true", ""),
    );
    failure(run(&w, None, &config), "requires declared FFI permissions");
}

#[test]
fn grouped_functions_require_the_exact_registration_across_imports() {
    use serde_json::json;
    let w = project();
    let lib = probe::build(&w.0);
    w.put(
        "src/api.ceru",
        r#"extern "C" from "probe" {
    pub fn mark() -> void;
    fn count_calls() -> u64;
}
pub fn calls() -> u64 { return count_calls(); }"#,
    );
    let entry = |body: &str| {
        w.put(
            "src/copy.ceru",
            &format!(
                r#"import "api.ceru" as renamed;
fn main() -> void {{ {body} }}"#
            ),
        );
    };
    let grant = |targets: &str| {
        w.put(
            "Cerune.permissions.toml",
            &format!("schema=1\n[run.copy]\nffi-targets=[{targets}]"),
        );
        pin(&w)
    };
    let config = |key: &str| {
        w.put("probe.json", &json!({"schema":"cerune-ffi-v1","functions":[
            {"name":key,"library":lib,"symbol":"mark","abi":"C","parameters":[],"result":"void"},
            {"name":"probe::count_calls","library":lib,"symbol":"count_calls","abi":"C","parameters":[],"result":"u64"}
        ]}).to_string());
    };
    let allowed = "'probe::mark','probe::count_calls'";
    let approved = grant(allowed);
    config("probe::mark");
    entry("print(renamed::count_calls());");
    let options = ["--ffi-config", "probe.json"];
    let hidden = run(&w, Some(&approved), &options);
    assert!(!hidden.status.success());
    assert!(
        String::from_utf8_lossy(&hidden.stderr).contains("count_calls"),
        "{hidden:?}"
    );
    entry("renamed::mark(); print(renamed::calls());");
    for route in super::super::project_routes() {
        let args = ["--route", route, "--ffi-config", "probe.json"];
        let ok = run(&w, Some(&approved), &args);
        assert!(ok.status.success(), "{route}: {ok:?}");
        assert_eq!(ok.stdout, b"1\n");
    }
    let other = grant("'mark','renamed::mark','probe::count_calls'");
    failure(run(&w, Some(&other), &options), "ffi-permission-denied");
    config("mark");
    failure(run(&w, Some(&other), &options), "ffi-unregistered");
}

#[test]
fn project_filters_c_and_byte_calls_by_approved_name_before_loading() {
    use serde_json::{Value, json};
    let w = project();
    let lib = probe::build(&w.0);
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[targets.other]\nkind='application'\nentry='src/other.ceru'"),
    );
    w.put("src/other.ceru", "fn main() -> void { print(1); }");
    w.put("src/api.ceru", r#"pub extern "C" fn mark() -> void;"#);
    let source = r#"import "std:ffi" as ffi;
import "api.ceru" as api;
extern "C" fn count_calls() -> u64;
extern "C" fn count_releases() -> u64;

fn main() -> void {
    args: = [ffi::Value::U64 { value: 3u64 }];
    bytes: = [0u8, 255u8];
    print(ffi::call("blocked_alias", borrow args[0..0]).status);
    print(ffi::call("absent", borrow args[0..0]).status);
    print(ffi::call("allowed_alias", borrow args[0..0]).status);
    print(ffi::call_bytes("buffer", borrow bytes, 2u64).status);
    print(ffi::call_bytes("owned", borrow bytes, 2u64).bytes);
    print(count_calls());
    print(count_releases());
    api::mark();
    print(99);
}"#;
    w.put("src/copy.ceru", source);
    w.put(
        "Cerune.permissions.toml",
        r#"
schema = 1
[run.copy]
ffi-targets = ["owned", "allowed_alias", "count_calls", "count_releases", "absent"]
[run.other]
ffi-targets = ["mark", "blocked_alias", "buffer"]
"#,
    );
    let policy: Value = serde_json::from_slice(&plan(&w).stdout).unwrap();
    assert_eq!(
        policy["run_permissions"]["ffi-targets"],
        json!([
            "absent",
            "allowed_alias",
            "count_calls",
            "count_releases",
            "owned"
        ])
    );
    let approved = pin(&w);
    let text = w.cli(
        "project",
        Path::new("plan"),
        &["copy", "--manifest", "Cerune.toml"],
    );
    assert!(text.status.success());
    assert!(
        String::from_utf8(text.stdout)
            .unwrap()
            .contains("ffi-target\towned\n")
    );
    let scalar = |name: &str, symbol: &str, result: &str| json!({"name":name,"symbol":symbol,"library":lib,"abi":"C","parameters":[],"result":result});
    let config = json!({"schema":"cerune-ffi-v1","functions":[
        scalar("blocked_alias","mark","void"),
        scalar("allowed_alias","mark","void"),
        {"name":"buffer","library":w.0.join("absent-library"),"symbol":"copy_buffer","abi":"cerune-buffer-v1"},
        {"name":"owned","library":lib,"symbol":"copy_owned","abi":"cerune-owned-v1","context":"hidden-context","release":"release_output"},
        scalar("count_calls","count_calls","u64"),
        scalar("count_releases","count_releases","u64"),
        scalar("mark","mark","void")
    ]});
    w.put("functions.json", &config.to_string());
    let mut expected = None;
    for route in super::super::project_routes() {
        let mut args = vec![
            "--route",
            route,
            "--ffi-config",
            "functions.json",
            "--diagnostic-format",
            "runtime-v1",
        ];
        let plain = run(&w, Some(&approved), &args);
        assert!(!plain.status.success(), "{plain:?}");
        assert_eq!(
            plain.stdout,
            b"PermissionDenied{}\nUnregistered{}\nOk{}\nPermissionDenied{}\n[0, 255]\n2\n1\n",
            "{route}: {plain:?}"
        );
        let message = String::from_utf8_lossy(&plain.stderr);
        assert!(
            message.contains("ffi-permission-denied") && message.contains("node="),
            "{route}: {message}"
        );
        let path = format!("events-{route}.jsonl");
        args.extend(["--trace", &path]);
        let traced = run(&w, Some(&approved), &args);
        assert_eq!(traced, plain, "{route}");
        let trace = std::fs::read_to_string(w.0.join(path)).unwrap();
        for private in [
            "blocked_alias",
            "allowed_alias",
            "hidden-context",
            "absent-library",
            "probe.",
        ] {
            assert!(
                !trace.contains(private) && !message.contains(private),
                "{route}: {private}"
            );
        }
        let events = trace
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .filter(|e| matches!(e["event"].as_str(), Some("ffi" | "ffi-bytes")))
            .collect::<Vec<_>>();
        assert_eq!(events.len(), 8, "{route}: {trace}");
        let bindings = events.iter().map(|e| &e["binding"]).collect::<Vec<_>>();
        assert_eq!(json!(bindings), json!([0, null, 1, 2, 3, 4, 5, 6]));
        for i in [0, 3, 7] {
            assert_eq!(events[i]["status"], "ffi-permission-denied");
        }
        assert_eq!(events[3]["processed"], 0);
        assert!(events[3]["release_code"].is_null());
        assert_eq!(events[4]["release_code"], 0);
        assert_eq!(events[7]["start"], source.find("api::mark();").unwrap());
        assert_eq!(
            expected.get_or_insert((plain.stderr.clone(), events.clone())),
            &(plain.stderr, events),
            "{route}"
        );
    }
}
