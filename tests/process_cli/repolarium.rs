use super::{ROUTES, Workspace, config, json};
use crate::project_git::{driver, git};
use std::fs;

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "requires CERUNE_TEST_PROCESS_SUPERVISOR"
)]
fn reads_git_status_without_changing_the_index_and_continues_after_errors() {
    let w = Workspace::new();
    // Exercise the parser with records Git would never produce, after the real queries.
    let sample = include_str!("../../examples/repolarium/status.ceru");
    let source = w.put(
        "status.ceru",
        &format!(
            r##"{sample}
empty: = text::to_bytes("# branch.head \0# branch.head main\0");
duplicate: = text::to_bytes("# branch.head main\0# branch.head other\0");
summarize("empty", borrow empty);
summarize("duplicate", borrow duplicate);
"##
        ),
    );
    let clean = w.0.join("clean");
    let dirty = w.0.join("dirty");
    let outside = w.0.join("outside");
    for dir in [&clean, &dirty, &outside] {
        fs::create_dir(dir).unwrap();
    }
    for dir in [&clean, &dirty] {
        git(dir, &["init", "--quiet", "--template="]);
        git(dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        fs::write(dir.join("tracked"), "original").unwrap();
        git(dir, &["add", "tracked"]);
        git(dir, &["commit", "-qm", "initial"]);
    }
    fs::write(dirty.join("tracked"), "edited").unwrap();
    fs::write(dirty.join("untracked 日本語"), "new").unwrap();
    #[cfg(unix)]
    fs::write(dirty.join("line\n? embedded"), "new").unwrap();
    let entries = git(&dirty, &["status", "--porcelain=v2", "-z"]);
    let changes = entries.bytes().filter(|b| *b == 0).count();
    assert_eq!(changes, if cfg!(unix) { 3 } else { 2 });
    let snapshot = || {
        [&dirty, &clean].map(|dir| {
            [".git/HEAD", ".git/index", "tracked"].map(|file| fs::read(dir.join(file)).unwrap())
        })
    };
    let initial = snapshot();
    let mut cfg = config(&w);
    cfg["limits"]["output_bytes"] = json!(69632);
    cfg["transfer_bytes"] = json!(81920);
    if cfg!(target_os = "linux") {
        cfg["linux_supervisor"] = json!(std::env::var("CERUNE_TEST_PROCESS_SUPERVISOR").unwrap());
    }
    let target = |name, dir| {
        let mut env = vec![
            json!(["GIT_CONFIG_NOSYSTEM", "1"]),
            json!(["GIT_CONFIG_GLOBAL", w.0.join("no-global-config")]),
            json!(["GIT_CEILING_DIRECTORIES", w.0]),
        ];
        if let Ok(root) = std::env::var("SystemRoot") {
            env.push(json!(["SystemRoot", root]));
        }
        json!({"name":name, "executable":driver(), "directory":dir, "environment":env})
    };
    cfg["targets"] = json!([
        target("clean", &clean),
        target("dirty", &dirty),
        target("outside", &outside)
    ]);
    let file = w.put("git.json", &cfg.to_string());
    let expected = format!(
        "outside\nCode{{value: 128}}\n\
         {{repository: \"dirty\", branch: \"main\", changes: {changes}}}\n\
         {{repository: \"clean\", branch: \"main\", changes: 0}}\n\
         empty\nincomplete git status\nduplicate\nduplicate branch\n"
    );
    for (route, flags) in ROUTES {
        let mut args = flags.to_vec();
        args.extend([
            "--process-config",
            file.to_str().unwrap(),
            "--",
            "outside",
            "dirty",
            "clean",
        ]);
        let out = w.cli(route, &source, &args);
        assert!(out.status.success(), "{route} {out:?}");
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{route}");
        assert_eq!(snapshot(), initial, "{route}");
    }
}

#[test]
fn repolarium_borrows_byte_ranges_without_an_extra_array() {
    let w = Workspace::new();
    let search = w.put(
        "search.ceru",
        include_str!("../../examples/repolarium/search.ceru"),
    );
    let dynamic = w.put(
        "dynamic.ceru",
        r#"
import "std:bytes" as scan;
mut values: [u8] = array_repeat::<u8>(1u8, 1024);
values[1023] = 0u8;
mark: [u8; 2] = [1u8, 0u8];
print(scan::find(borrow values, borrow mark));
print(scan::starts_with(borrow values[1022 .. 1024], borrow mark));
print(scan::find(borrow values, borrow values[1022 .. 1024]));
print(values[1023]);
"#,
    );
    for (route, flags) in ROUTES {
        for (file, limit, expected) in [
            (
                &search,
                "0",
                "0\n-1\n0\n1\n0\n2\n3\n-1\n-1\n-1\n5\ntrue\nfalse\ntrue\ntrue\ntrue\nfalse\nfalse\nfalse\n",
            ),
            (
                &dynamic,
                "8192",
                "Some{value: 1022}\ntrue\nSome{value: 1022}\n0\n",
            ),
        ] {
            let mut args = flags.to_vec();
            args.extend(["--array-heap-limit", limit]);
            let out = w.cli(route, file, &args);
            assert!(out.status.success(), "{route} {file:?}: {out:?}");
            assert_eq!(
                String::from_utf8(out.stdout).unwrap(),
                expected,
                "{route} {file:?}"
            );
        }
        let mut args = flags.to_vec();
        args.extend(["--array-heap-limit", "8191"]);
        let out = w.cli(route, &dynamic, &args);
        assert!(
            !out.status.success() && out.stdout.is_empty(),
            "{route}: {out:?}"
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("allocation-limit-exceeded"),
            "{route}: {out:?}"
        );
    }
}
