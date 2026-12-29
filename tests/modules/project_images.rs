use super::{Workspace, project_check::project};
use cerune_lang::{
    ir::image,
    project::{read_targets, source_sha256},
};
use std::{fs, path::Path, process::Output};

fn build(w: &Workspace, route: &str, flags: &[&str]) -> Output {
    let mut args = vec![route, "count", "--manifest", "Cerune.toml"];
    args.extend_from_slice(flags);
    args.extend(["-o", route]);
    w.cli("project", Path::new("build"), &args)
}

fn run(w: &Workspace, route: &str, flags: &[&str]) -> Output {
    let mut args = vec![
        "count",
        "--manifest",
        "Cerune.toml",
        "--allow-read",
        ".",
        "--route",
        route,
    ];
    args.extend_from_slice(flags);
    w.cli("project", Path::new("run"), &args)
}

fn replay_without_sources(w: Workspace, route: &str, bytes: &[u8], original: &Output) -> Workspace {
    let standalone = Workspace::new();
    fs::write(standalone.0.join(route), bytes).unwrap();
    let original_trace = fs::read(w.0.join("original")).unwrap();
    drop(w);
    let replay = standalone.cli(
        "run-image",
        Path::new(route),
        &[
            route,
            "--diagnostic-format",
            "runtime-v1",
            "--trace",
            "replay",
        ],
    );
    assert_eq!(replay.status, original.status);
    assert_eq!(replay.stdout, original.stdout);
    assert_eq!(replay.stderr, original.stderr);
    assert_eq!(
        fs::read(standalone.0.join("replay")).unwrap(),
        original_trace
    );
    standalone
}

#[test]
fn standard_time_constants_run_and_replay_without_a_clock() {
    let source = r#"import "std:time::units" as units;
const SLOT: i64 = units::MINUTES_PER_HOUR + 30;
fn main() -> void { print(SLOT); }"#;
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put("src/main.ceru", source);
        let original = run(
            &w,
            direct,
            &["--diagnostic-format", "runtime-v1", "--trace", "original"],
        );
        assert!(original.status.success(), "{original:?}");
        assert_eq!(original.stdout, b"90\n");
        let result = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(result.status.success(), "{result:?}");
        let bytes = fs::read(w.0.join(route)).unwrap();
        replay_without_sources(w, route, &bytes, &original);
    }
}

#[test]
fn imported_invoke_replays_captures_from_multiple_sources_without_project_files() {
    let source = r#"import "read.ceru" as library;
import "tags.ceru" as tags;
fn main() -> void {
    word: = concat("foo", "bar");
    limit: i64 = 3;
    f: = fn [word: string, limit: i64]() -> string {
        if limit > 1 { return word; }
        return "x";
    };
    print(library::read(f));
    print(library::read(tags::tag(concat("b", "ar"))));
    print(library::read(fn tags::missing));
}"#;
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put("src/main.ceru", source);
        w.put(
            "src/tags.ceru",
            r#"pub fn tag(value: string) -> fn() -> string {
    return fn [value: string]() -> string { return value; };
}
pub fn missing() -> string { return "none"; }"#,
        );
        w.put(
            "src/read.ceru",
            "pub fn read(f: fn() -> string) -> string { return invoke(f); }",
        );
        let original = run(
            &w,
            direct,
            &["--diagnostic-format", "runtime-v1", "--trace", "original"],
        );
        assert!(original.status.success(), "{original:?}");
        assert_eq!(original.stdout, b"foobar\nbar\nnone\n");
        let built = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(built.status.success(), "{built:?}");
        let bytes = fs::read(w.0.join(route)).unwrap();
        replay_without_sources(w, route, &bytes, &original);
    }
}

#[test]
fn project_timing_replays_a_new_clock_on_each_run_without_project_files() {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        include_str!("../../examples/project_timing/Cerune.toml"),
    );
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_timing/src/main.ceru"),
    );
    let standalone = Workspace::new();
    let app = ["measure", "--manifest", "Cerune.toml", "--allow-read", "."];
    for route in ["ir", "vm"] {
        let args = [&[route][..], &app, &["--include-sources", "-o", route]].concat();
        let built = w.cli("project", Path::new("build"), &args);
        assert!(built.status.success(), "{route}: {built:?}");
        fs::copy(w.0.join(route), standalone.0.join(route)).unwrap();
    }
    for (case, samples, stdout) in [
        ("elapsed", "0,77", "sum\n5550\n77\n"),
        ("short", "0", "sum\n"),
    ] {
        let flags = [
            "--clock-samples-ns",
            samples,
            "--diagnostic-format",
            "runtime-v1",
            "--",
            "elapsed",
        ];
        let direct = w.cli(
            "project",
            Path::new("run"),
            &[&app[..], &["--trace", case], &flags].concat(),
        );
        assert_eq!(direct.status.success(), case == "elapsed", "{direct:?}");
        assert_eq!(direct.stdout, stdout.as_bytes());
        if case == "short" {
            assert!(
                String::from_utf8_lossy(&direct.stderr).contains("code=clock-samples-exhausted")
            );
        }
        let trace = fs::read(w.0.join(case)).unwrap();
        for route in ["ir", "vm"] {
            let log = format!("{route}-{case}");
            let saved = standalone.cli(
                "run-image",
                Path::new(route),
                &[&[route, "--trace", &log][..], &flags].concat(),
            );
            assert_eq!(saved.status, direct.status, "{route}: {saved:?}");
            assert_eq!(saved.stdout, direct.stdout);
            assert_eq!(saved.stderr, direct.stderr);
            assert_eq!(fs::read(standalone.0.join(log)).unwrap(), trace);
        }
    }
}

#[test]
fn inspect_matches_project_check_after_moving_the_images() {
    for single_file in [true, false] {
        let w = project();
        if single_file {
            w.put("src/main.ceru", "fn main() -> void { print(1); }");
        }
        let check = w.cli(
            "project",
            Path::new("check"),
            &[
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--sources",
                "--json",
            ],
        );
        assert!(check.status.success(), "{check:?}");
        let checked: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
        let expected = &checked["sources"]["count"];
        assert_eq!(expected["files"][0]["id"], if single_file { 0 } else { 1 });
        let standalone = Workspace::new();
        for route in ["ir", "vm"] {
            let out = build(&w, route, &["--allow-read", ".", "--include-sources"]);
            assert!(out.status.success(), "{out:?}");
            fs::copy(w.0.join(route), standalone.0.join(route)).unwrap();
        }
        drop(w);
        for route in ["ir", "vm"] {
            let out = standalone.cli("inspect-image", Path::new(route), &[route, "--json"]);
            assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
            let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(&report["sources"], expected);
        }
    }
}

#[test]
fn saving_an_external_declaration_explains_why_no_image_was_written() {
    let w = project();
    w.put(
        "src/main.ceru",
        include_str!("../../examples/ffi/hypot.ceru"),
    );
    for route in ["ir", "vm"] {
        let out = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(!out.status.success() && out.stdout.is_empty());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            error.contains(r#"images do not support extern "C" declarations"#),
            "{error}"
        );
        assert!(!w.0.join(route).exists());
    }
}

#[test]
fn vm_size_errors_identify_the_body_without_exposing_the_source() {
    let w = project();
    let locals = (0..257)
        .map(|i| format!("private_marker{i}:={i};"))
        .collect::<String>();
    w.put(
        "src/main.ceru",
        &format!("fn summarize() -> void {{ {locals} }} fn main() -> void {{ summarize(); }}"),
    );
    let app = build(&w, "vm", &["--allow-read", ".", "--include-sources"]);
    w.put(
        "entry.ceru",
        &format!("{}print(\"private_marker\");", "print(1);".repeat(1024)),
    );
    let direct = w.cli(
        "build",
        Path::new("vm"),
        &["entry.ceru", "--include-sources", "-o", "vm"],
    );
    for (output, body, excess) in [
        (app, r#"function "summarize""#, "257 slots (limit 256)"),
        (direct, "entry", "2051 instructions (limit 2050)"),
    ] {
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && output.stdout.is_empty(),
            "{err}"
        );
        assert!(
            err.contains(&format!("invalid VM body size; {body} has ")),
            "{err}"
        );
        assert!(
            err.contains(excess) && !err.contains("private_marker"),
            "{err}"
        );
    }
    assert!(!w.0.join("vm").exists());
}

#[test]
fn image_source_limits_report_the_file_and_project_bytes_without_the_text() {
    let file = image::MAX_PROJECT_FILE_BYTES;
    let pad = |s: &str, length: usize| format!("{s}{}", " ".repeat(length - s.len()));
    let main = r#"import "counter.ceru" as count;
import "std:env" as env;
fn main() -> void { print(count::next(env::arg_count())); }"#;
    let counter = "pub fn next(n: i64) -> i64 { return n + 1; } // private_marker 月";
    for route in ["ir", "vm"] {
        for (entry_bytes, imported_bytes) in [(512, file + 1), (file, file + 1), (file, file)] {
            let w = project();
            w.put("src/main.ceru", &pad(main, entry_bytes));
            w.put("src/counter.ceru", &pad(counter, imported_bytes));
            // With a full entry, include a third full file to test both limits.
            let mut total = entry_bytes + imported_bytes;
            if entry_bytes == file {
                w.put(
                    "src/counter.ceru",
                    &pad(
                        &format!("import \"extra.ceru\" as e;\n{counter}"),
                        imported_bytes,
                    ),
                );
                w.put(
                    "src/extra.ceru",
                    &pad("import \"last.ceru\" as last;", file),
                );
                w.put("src/last.ceru", " ");
                total += file + 1;
            }
            let out = build(&w, route, &["--allow-read", ".", "--include-sources"]);
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && out.stdout.is_empty(), "{err}");
            assert!(!w.0.join(route).exists());
            assert!(
                err.contains("source too large") && !err.contains("private_marker"),
                "{err}"
            );
            assert_eq!(
                err.contains(r#""src/counter.ceru" has 65537 bytes (limit 65536)"#),
                imported_bytes > file,
                "{err}"
            );
            assert_eq!(
                err.contains(&format!("user sources total {total} bytes (limit 196608)")),
                total > image::MAX_PROJECT_SOURCE_BYTES,
                "{err}"
            );
        }
    }
}

#[test]
fn replay_a_full_size_project_after_removing_its_sources() {
    for limit in [image::MAX_SOURCE_BYTES, image::MAX_PROJECT_FILE_BYTES] {
        replay_padded_project(limit);
    }
}

fn replay_padded_project(limit: usize) {
    let padded = |source: &str| format!("{source}{}", " ".repeat(limit - source.len()));
    let main = padded(
        r#"import "counter.ceru" as c;
fn main() -> void {
    n := 6;
    print(c::double(n));
    flush();
    print(c::divide(0));
}"#,
    );
    let library = padded(
        r#"pub fn double(n: i64) -> i64 { return n + n; }
pub fn divide(n: i64) -> i64 { return 12 / n; }"#,
    );
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put("src/main.ceru", &main);
        if limit == image::MAX_PROJECT_FILE_BYTES {
            w.put(
                "src/counter.ceru",
                &padded(&format!(
                    "import \"extra.ceru\" as extra;\n{}",
                    library.trim_end()
                )),
            );
            w.put(
                "src/extra.ceru",
                &padded("pub fn line() -> i64 { return 1; }"),
            );
        } else {
            w.put("src/counter.ceru", &library);
        }
        let original = run(
            &w,
            direct,
            &["--diagnostic-format", "runtime-v1", "--trace", "original"],
        );
        assert!(!original.status.success());
        assert_eq!(original.stdout, b"12\n");
        let diagnostic = String::from_utf8_lossy(&original.stderr);
        assert!(
            diagnostic.contains("code=division-by-zero") && diagnostic.contains("file=2"),
            "{diagnostic}"
        );
        let built = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(built.status.success(), "{built:?}");
        let bytes = fs::read(w.0.join(route)).unwrap();
        replay_without_sources(w, route, &bytes, &original);
    }
}

#[test]
fn project_and_import_use_one_bundled_type_and_replay_the_same_stop() {
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put(
            "src/main.ceru",
            r#"import "counter.ceru" as c;
import "std:option" as o;
fn main() -> void {
    print(c::inc(o::Option::<i64>::Some { value: 3 }));
    print(c::inc(o::Option::<i64>::None {}));
    print(c::divide(0));
}"#,
        );
        w.put(
            "src/counter.ceru",
            r#"import "std:option" as opt;
pub fn inc(v: opt::Option<i64>) -> opt::Option<i64> {
    n: i64 = v?;
    return opt::Option::<i64>::Some { value: n + 1 };
}
pub fn divide(x: i64) -> i64 { return 1 / x; }"#,
        );
        let flags = ["--diagnostic-format", "runtime-v1", "--trace", "original"];
        let original = run(&w, direct, &flags);
        assert!(!original.status.success());
        let diagnostic = String::from_utf8_lossy(&original.stderr);
        assert!(
            diagnostic.contains("code=division-by-zero") && diagnostic.contains("file=2"),
            "{diagnostic}"
        );
        let output = String::from_utf8_lossy(&original.stdout);
        assert!(
            output.contains("Some") && output.contains("4") && output.contains("None"),
            "{output}"
        );
        let result = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(result.status.success(), "{result:?}");
        let bytes = fs::read(w.0.join(route)).unwrap();
        let image: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let imports = image["imports"].as_array().unwrap();
        assert_eq!(imports.len(), 2);
        assert_eq!(imports[0]["name"], "src/counter.ceru");
        assert!(imports[0].get("standard_version").is_none());
        assert_eq!(imports[1]["name"], "std:option");
        assert_eq!(imports[1]["id"], 3);
        assert_eq!(imports[1]["standard_version"], 1);
        replay_without_sources(w, route, &bytes, &original);
    }
}

#[test]
fn generic_project_remembers_inference_and_the_failure_in_the_import() {
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put(
            "src/main.ceru",
            r#"import "counter.ceru" as c;
fn main() -> void {
    n: i64 = 9;
    a: c::Pair<i64> = c::pair(n);
    print(a.first);
    print(c::divide::<i64>(n, 0));
}"#,
        );
        w.put(
            "src/counter.ceru",
            r#"pub type Pair<T>{ first:T, second:T }
pub fn pair<T>(x:T)->Pair<T>{return Pair::<T>{first:x, second:x};}
pub fn divide<T:Integer>(x:T,y:T)->T{return x / y;}"#,
        );
        let flags = ["--diagnostic-format", "runtime-v1", "--trace", "original"];
        let original = run(&w, direct, &flags);
        assert_eq!(original.stdout, b"9\n", "{original:?}");
        assert!(!original.status.success());
        let diagnostic = String::from_utf8_lossy(&original.stderr);
        assert!(
            diagnostic.contains("code=division-by-zero") && diagnostic.contains("file=2"),
            "{diagnostic}"
        );

        let result = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(result.status.success(), "{result:?}");
        let bytes = fs::read(w.0.join(route)).unwrap();
        replay_without_sources(w, route, &bytes, &original);

        if route == "vm" {
            let vm = image::load_vm(&bytes[..]).unwrap();
            let origin = vm
                .program()
                .functions
                .iter()
                .find_map(|f| {
                    vm.generic_origin(&f.name)
                        .filter(|o| o.template.ends_with("pair"))
                })
                .unwrap();
            assert_eq!(origin.definition.source_id().index(), 2);
            let site = &origin.calls[0];
            assert!(site.inferred);
            assert_eq!(site.span.source_id().index(), 1);
            assert_eq!(vm.sources().slice(site.argument_spans[0]), Some("n"));
        }
    }
}

#[test]
fn imported_lengths_and_labels_survive_removing_the_project() {
    for initializer in ["2", "1u64 + 1u64"] {
        replay_imported_length(initializer);
    }
}

fn replay_imported_length(initializer: &str) {
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put(
            "src/main.ceru",
            r#"import "generic_arrays.ceru" as a;
fn main() -> void {
    values: [a::Label; a::COUNT] = [
        a::Label { text: "日本語\0\r\n" },
        a::Label { text: "予備" },
    ];
    print(a::pair::<a::Label>(values).text);
    print(a::COUNT);
}"#,
        );
        w.put(
            "src/generic_arrays.ceru",
            &include_str!("../../examples/modules/generic_arrays.ceru")
                .replace("COUNT: u64 = 2;", &format!("COUNT: u64 = {initializer};")),
        );
        let flags = ["--diagnostic-format", "runtime-v1", "--trace", "original"];
        let original = run(&w, direct, &flags);
        assert!(original.status.success(), "{original:?}");
        assert_eq!(original.stdout, "日本語\0\r\n\n2\n".as_bytes());
        let result = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(result.status.success(), "{result:?}");
        let bytes = fs::read(w.0.join(route)).unwrap();
        replay_without_sources(w, route, &bytes, &original);

        if route == "vm" {
            let vm = image::load_vm(&bytes[..]).unwrap();
            let count = vm
                .constants()
                .iter()
                .find(|c| c.name.ends_with("COUNT"))
                .unwrap();
            assert_eq!(count.span.source_id().index(), 2);
            assert_eq!(
                vm.sources().slice(count.initializer.span),
                Some(initializer)
            );
            let [site] = &count.array_length_uses[..] else {
                panic!("expected one array length use")
            };
            assert_eq!(site.source_id().index(), 1);
            assert_eq!(vm.sources().slice(*site), Some("a::COUNT"));
        }
    }
}

#[test]
fn imported_failure_replays_after_removing_the_project() {
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put(
            "src/main.ceru",
            &include_str!("../../examples/project/tests/overflow.ceru")
                .replace("../src/counter.ceru", "counter.ceru"),
        );
        w.put(
            "src/counter.ceru",
            "// 温度\r\npub fn next(value: i64) -> i64 { return value + 1; }\r\n",
        );
        w.put("src/unrelated.ceru", "// other target data");
        let app = read_targets(&w.0.join("Cerune.toml"))
            .unwrap()
            .load_application(&w.0.join("Cerune.toml"), &w.0, "count")
            .unwrap();
        let digest = source_sha256(&app);
        let original = run(
            &w,
            direct,
            &["--diagnostic-format", "runtime-v1", "--trace", "original"],
        );
        let human = run(&w, direct, &[]);
        assert!(!original.status.success());
        assert_eq!(original.stdout, b"counting\n");
        assert_eq!(
            original.stderr,
            b"cerune: runtime-v1 code=integer-overflow node=6 file=2 bytes=51..60\n"
        );
        let result = build(
            &w,
            route,
            &[
                "--source-sha256",
                &digest,
                "--allow-read",
                ".",
                "--include-sources",
            ],
        );
        assert!(result.status.success(), "{result:?}");
        let bytes = fs::read(w.0.join(route)).unwrap();
        let ir = app.to_ir().unwrap();
        let serialized = if route == "ir" {
            let loaded = image::load_ir(&bytes[..]).unwrap();
            assert_eq!(loaded.program(), &ir);
            image::save_ir_with_sources(&ir, &app.sources, loaded.call_depth_limit())
        } else {
            let loaded = image::load_vm(&bytes[..]).unwrap();
            image::save_vm_with_sources(&ir, &app.sources, loaded.call_depth_limit())
        }
        .unwrap();
        assert_eq!(serialized, bytes);
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["source_name"], "src/main.ceru");
        assert_eq!(json["imports"].as_array().unwrap().len(), 1);
        assert_eq!(json["imports"][0]["name"], "src/counter.ceru");
        assert!(!String::from_utf8_lossy(&bytes).contains("other target data"));

        let standalone = replay_without_sources(w, route, &bytes, &original);
        let stopped = standalone.cli("run-image", Path::new(route), &[route]);
        assert!(
            String::from_utf8_lossy(&stopped.stderr).contains("src/counter.ceru:2:41 (file=2)")
        );
        assert_eq!(stopped.stderr, human.stderr);
    }
}

#[test]
fn project_images_copy_only_explicitly_authorized_sources() {
    let w = project();
    w.put("src/main.ceru", "fn main() -> void { print(7); }");
    for flags in [
        &["--allow-read", "."][..],
        &["--include-sources"],
        &["--allow-read", "src", "--include-sources"],
        &["--plan", "--include-sources"],
        &[
            "--profile",
            "baseline",
            "--allow-read",
            ".",
            "--include-sources",
        ],
        &[
            "--source-sha256",
            &"0".repeat(64),
            "--allow-read",
            ".",
            "--include-sources",
        ],
        &[
            "--dependency-lock-sha256",
            &"0".repeat(64),
            "--allow-read",
            ".",
            "--include-sources",
        ],
        &["--allow-read", ".", "--include-sources", "--stdout"],
    ] {
        let result = build(&w, "ir", flags);
        assert!(
            !result.status.success() && result.stdout.is_empty(),
            "{flags:?}"
        );
        assert!(!w.0.join("ir").exists());
    }
    let flags = ["--allow-read", ".", "--include-sources"];
    w.put(
        "src/main.ceru",
        r#"import "std:net::tcp" as tcp; fn main() -> void { print(7); }"#,
    );
    for route in ["ir", "vm"] {
        let refused = build(&w, route, &flags);
        assert!(!refused.status.success() && !w.0.join(route).exists());
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("images do not support TCP"),
            "{refused:?}"
        );
    }
    w.put("src/main.ceru", "fn main() -> void { print(7); }");
    for route in ["ir", "vm"] {
        let result = build(&w, route, &flags);
        assert!(result.status.success(), "{result:?}");
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(w.0.join(route)).unwrap()).unwrap();
        assert_eq!(json["source_id"], 0);
        assert!(json.get("imports").is_none());
        let replay = w.cli("run-image", Path::new(route), &[route]);
        assert!(replay.status.success());
        assert_eq!(replay.stdout, b"7\n");
        assert!(!build(&w, route, &flags).status.success());
    }
}

#[test]
fn row_writes_in_an_import_keep_the_column_failure_in_that_file() {
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put(
            "src/main.ceru",
            r#"import "counter.ceru" as c; fn main() -> void { c::change(); }"#,
        );
        w.put(
            "src/counter.ceru",
            "pub fn change() -> void { mut m: [[i64;1];1] = [[7]]; print(m); m[0][1]=8; }",
        );
        let expected = run(&w, direct, &["--diagnostic-format", "runtime-v1"]);
        assert_eq!(expected.stdout, b"[[7]]\n");
        assert!(String::from_utf8_lossy(&expected.stderr).contains(" file=2 "));
        let built = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(built.status.success(), "{built:?}");
        let saved = w.cli(
            "run-image",
            Path::new(route),
            &[route, "--diagnostic-format", "runtime-v1"],
        );
        assert!(!saved.status.success());
        assert_eq!(saved.stdout, expected.stdout);
        assert_eq!(saved.stderr, expected.stderr);
    }
}

#[test]
fn an_imported_record_keeps_its_declaration_and_division_failure() {
    imported_value_failure(
        "c::Item { n: 7 }",
        "pub type Item { n:i64 } pub fn show(item:Item)->void{print(item.n);print(1/(item.n-7));}",
        b"7\n",
    );
}

#[test]
fn a_guard_failure_keeps_the_imported_enum_and_its_source() {
    imported_value_failure(
        "c::Item::Value { n: 7 }",
        "pub enum Item { Value { n:i64 }, Empty }
         pub fn show(item:Item)->void{
             print(item);
             match item {
                 Item::Value { n:n } if 1/(n-7)>0 => { print(n); },
                 Item::Value { n:_ } => { print(1); },
                 Item::Empty {} => { print(2); },
             }
         }",
        b"Value{n: 7}\n",
    );
}

#[test]
fn an_omitted_field_stops_at_the_imported_default_after_the_explicit_argument() {
    imported_value_failure(
        "c::Item { n: c::read() }",
        "pub type Item { q:i64 = 12 / 0, n:i64 }
         pub fn read()->i64{print(7);return 2;}
         pub fn show(item:Item)->void{print(item.n);}",
        b"7\n",
    );
}

fn imported_value_failure(value: &str, module: &str, prior: &[u8]) {
    for (route, direct) in [("ir", "hir"), ("vm", "vm")] {
        let w = project();
        w.put(
            "src/main.ceru",
            &format!(r#"import "counter.ceru" as c; fn main() -> void {{ c::show({value}); }}"#),
        );
        w.put("src/counter.ceru", module);
        let expected = run(&w, direct, &["--diagnostic-format", "runtime-v1"]);
        assert_eq!(expected.stdout, prior, "{expected:?}");
        assert!(String::from_utf8_lossy(&expected.stderr).contains("code=division-by-zero"));
        assert!(String::from_utf8_lossy(&expected.stderr).contains(" file=2 "));
        let built = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(built.status.success(), "{built:?}");
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(w.0.join(route)).unwrap()).unwrap();
        let record = &json["records"][0];
        assert_eq!(record["span"]["file"], 2);
        assert_eq!(record["fields"][0]["span"]["file"], 2);
        let saved = w.cli(
            "run-image",
            Path::new(route),
            &[route, "--diagnostic-format", "runtime-v1"],
        );
        assert!(!saved.status.success());
        assert_eq!(saved.stdout, expected.stdout);
        assert_eq!(saved.stderr, expected.stderr);
    }
}

#[test]
fn imported_defaults_survive_ownership_lowering_and_keep_the_right_failure_site() {
    let module = r#"pub type Item { q:i64 = 12 / 0, n:i64 }"#;
    for (prefix, value, source, prior) in [
        (r#"print(concat("a","b"));"#, "c::Item{n:4}", 2, "ab\n"),
        (
            "xs:=array_copy([1,2]);print(xs[0]);",
            "c::Item{n:4}",
            2,
            "1\n",
        ),
        (
            "print(false && c::Item{n:1}.q==0);",
            "c::Item{n:5}",
            2,
            "false\n",
        ),
        ("print(7);", "c::Item{n:16 / 0}", 1, "7\n"),
    ] {
        let w = project();
        let main =
            format!(r#"import "counter.ceru" as c; fn main()->void{{{prefix}print({value}.q);}}"#);
        w.put("src/main.ceru", &main);
        w.put("src/counter.ceru", module);
        let start = if source == 2 {
            module.find("12 / 0").unwrap()
        } else {
            main.find("16 / 0").unwrap()
        };
        let expected = run(
            &w,
            "hir",
            &["--diagnostic-format", "runtime-v1", "--trace", "direct"],
        );
        assert_eq!(expected.stdout, prior.as_bytes(), "{expected:?}");
        let diagnostic = String::from_utf8_lossy(&expected.stderr);
        assert!(diagnostic.contains("code=division-by-zero"));
        assert!(
            diagnostic.contains(&format!(" file={source} bytes={start}..{}", start + 6)),
            "{diagnostic}"
        );
        let trace = fs::read(w.0.join("direct")).unwrap();
        let replay = Workspace::new();
        for route in ["ir", "vm"] {
            let saved = build(&w, route, &["--allow-read", ".", "--include-sources"]);
            assert!(saved.status.success(), "{saved:?}");
            fs::copy(w.0.join(route), replay.0.join(route)).unwrap();
        }
        drop(w);
        for route in ["ir", "vm"] {
            let log = format!("{route}.trace");
            let saved = replay.cli(
                "run-image",
                Path::new(route),
                &[route, "--diagnostic-format", "runtime-v1", "--trace", &log],
            );
            assert_eq!(saved.status, expected.status);
            assert_eq!(saved.stdout, expected.stdout);
            assert_eq!(saved.stderr, expected.stderr);
            assert_eq!(fs::read(replay.0.join(log)).unwrap(), trace);
        }
    }
}

#[test]
fn an_imported_default_can_create_and_release_a_temporary_string() {
    let w = project();
    w.put(
        "src/main.ceru",
        r#"import "counter.ceru" as c; fn main()->void{print(c::Item{n:3}.v);}"#,
    );
    w.put(
        "src/counter.ceru",
        r#"pub type Item { n:i64, v:i64=byte_len(concat("雪","!")) }"#,
    );
    for route in ["ir", "vm"] {
        let saved = build(&w, route, &["--allow-read", ".", "--include-sources"]);
        assert!(saved.status.success(), "{saved:?}");
        let replay = w.cli("run-image", Path::new(route), &[route]);
        assert_eq!(replay.stdout, b"4\n", "{replay:?}");
        let mut data: serde_json::Value =
            serde_json::from_slice(&fs::read(w.0.join(route)).unwrap()).unwrap();
        if route == "ir" {
            let body = data["functions"][0]["body"].as_array_mut().unwrap();
            let op = body
                .iter_mut()
                .find(|op| op["file"] == 2 && op["op"]["bind"].is_object())
                .unwrap();
            op["file"] = 1.into();
            assert!(image::load_ir(&serde_json::to_vec(&data).unwrap()[..]).is_err());
        } else {
            let body = data["functions"][0]["body"]["instructions"]
                .as_array_mut()
                .unwrap();
            let op = body.iter_mut().find(|op| op["op"] == "release").unwrap();
            op["origin"][1]["file"] = 1.into();
            assert!(image::load_vm(&serde_json::to_vec(&data).unwrap()[..]).is_err());
        }
    }
}
