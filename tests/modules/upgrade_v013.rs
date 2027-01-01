//! Generate the old images with the released compiler so changes to bundled
//! standard modules can be checked against the sources it actually shipped.
use super::{Workspace, process};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

fn success(w: &Workspace, bin: &Path, args: &[&str]) -> Vec<u8> {
    let out = process::bounded_output(
        Command::new(bin).args(args).current_dir(&w.0),
        &w.0,
        "v013-image",
        Duration::from_secs(30),
    )
    .unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{bin:?} {args:?}: {out:?}"
    );
    out.stdout
}

fn module_text(w: &Workspace, file: &str, name: &str) -> String {
    let bytes = fs::read(w.0.join(file)).unwrap();
    let image: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    image["imports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|module| module["name"] == name)
        .and_then(|module| module["text"].as_str())
        .unwrap_or_else(|| panic!("{file} is missing {name}"))
        .to_owned()
}

#[test]
#[ignore = "requires the released v0.13.0 compiler at CERUNE_V013_BIN"]
fn released_images_follow_bundled_standard_sources() {
    let old = PathBuf::from(std::env::var_os("CERUNE_V013_BIN").unwrap());
    let new = Path::new(env!("CARGO_BIN_EXE_cerune"));
    assert!(old.is_absolute() && old.is_file());
    assert_ne!(old.canonicalize().unwrap(), new.canonicalize().unwrap());
    assert_eq!(
        success(&Workspace::new(), &old, &["--version"]),
        b"cerune 0.13.0\n"
    );

    let collections = r#"import "std:collections" as col;
ids: [i64; 3] = [10, 4, 12];
print(col::get(borrow ids, 2));"#;
    // v0.13.0 filled the inactive array by taking an empty range of one record.
    let rows = "type Point { id: i64, flag: bool }
enum Maybe { None, Some { values: [Point] } }
x: Maybe = Maybe::None {};
print(x);";
    let select = r#"import "std:collections::select" as select;
fn positive(n: i64) -> bool { return n > 0; }
values: = [-1, 2, 5];
print(select::positions_if(borrow values, fn positive));"#;
    let ordered = r#"import "std:collections::ordered" as ord;
keys: = [10, 10, 12];
print(ord::equal_range(borrow keys, 10i64));"#;
    let search = r#"import "std:collections::search" as items;
fn positive(x: i64) -> bool { return x > 0; }
data: = [-1, 2, 5];
print(items::position_if(borrow data, fn positive));"#;
    let text = r#"import "std:string" as text; print(text::to_bytes(""));"#;
    let num = r#"import "std:num::format" as fmt; print(fmt::decimal_i64(-3));"#;
    // std:string::edit brings in std:string even though the entry only names edit.
    let indirect = r#"import "std:string::edit" as edit; print(edit::contains("sea", "ea"));"#;
    let control = r#"import "std:option" as opt; print(opt::Option::<i64>::Some { value: 3 });"#;
    let array = "a: = array_repeat::<i64>(0, 0); print(array_append(a, 5)); print(a);";
    // v0.13.0 copies a tag even when there is only one possible callee.
    let value = "fn id(x:i64)->i64 { return x; } print(invoke(fn id,7));";
    let action = "fn mark()->void { print(11); } invoke(fn mark); print(12);";
    for (source, expected, changed) in [
        (value, "7\n", None),
        (action, "11\n12\n", None),
        (collections, "Some{value: 12}\n", Some("std:collections")),
        (rows, "None{}\n", None),
        (select, "[1, 2]\n", Some("std:collections::select")),
        (ordered, "(0, 2)\n", Some("std:collections::ordered")),
        (search, "Some{value: 1}\n", Some("std:collections::search")),
        (text, "[]\n", Some("std:string")),
        (num, "-3\n", Some("std:num::format")),
        (indirect, "true\n", Some("std:string")),
        (control, "Some{value: 3}\n", None),
        (array, "[5]\n[]\n", None),
    ] {
        let w = Workspace::new();
        w.put("app.ceru", source);
        for bin in [old.as_path(), new] {
            assert_eq!(
                success(&w, bin, &["run", "app.ceru"]),
                expected.as_bytes(),
                "{source}"
            );
        }
        for route in ["ir", "vm"] {
            let save = |bin: &Path, file: &str| {
                success(
                    &w,
                    bin,
                    &["build", route, "app.ceru", "--include-sources", "-o", file],
                );
            };
            let replay = |bin: &Path, file: &str| {
                assert_eq!(
                    success(&w, bin, &["run-image", route, file]),
                    expected.as_bytes(),
                    "{bin:?} {route} {source}"
                );
            };
            let saved = format!("released.{route}.json");
            save(&old, &saved);
            replay(&old, &saved);
            if let Some(name) = changed {
                for command in ["inspect-image", "run-image"] {
                    let out = w.cli(command, Path::new(route), &[&saved]);
                    assert!(
                        !out.status.success() && out.stdout.is_empty(),
                        "{name}: {out:?}"
                    );
                    let error = String::from_utf8(out.stderr).unwrap();
                    assert!(
                        error.contains("standard module version or text differs")
                            && error.contains("Rebuild the image from trusted source files"),
                        "{command} {route} {name}: {error}"
                    );
                }
                let rebuilt = format!("rebuilt.{route}.json");
                save(new, &rebuilt);
                assert_ne!(
                    module_text(&w, &saved, name),
                    module_text(&w, &rebuilt, name)
                );
                replay(new, &rebuilt);
            } else {
                success(&w, new, &["inspect-image", route, &saved]);
                replay(new, &saved);
            }
        }
    }
}
