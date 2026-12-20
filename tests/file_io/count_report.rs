use super::{Memory, execute, hir};
use cerune_lang::runtime::files::{Code, Files};
use std::process::Output;

pub(super) const SOURCE: &str = include_str!("../../examples/files/count_report.ceru");

// The same input "4" reaches division only when the destination is free.
pub(super) fn check(mut run: impl FnMut(&str, Option<&str>) -> (Output, Option<Vec<u8>>)) {
    let program = hir(SOURCE);
    let invalid = "invalid count\ncontinued\n";
    for (input, previous, lines, expected) in [
        ("x", None, invalid, None),
        ("9223372036854775808", None, invalid, None),
        ("-1", None, invalid, None),
        (
            "0",
            None,
            "saving\ndivision-by-zero\ncontinued\n",
            Some("0"),
        ),
        ("4", Some("0"), "saving\n", Some("0")),
        ("4", None, "saving\n30\ncontinued\n", Some("4")),
    ] {
        let (out, saved) = run(input, previous);
        assert_eq!(
            saved.as_deref(),
            expected.map(str::as_bytes),
            "{input} {out:?}"
        );
        assert_eq!(out.stdout, lines.as_bytes(), "{input} {out:?}");
        if let Some(old) = previous {
            let memory = Memory::default();
            {
                let mut state = memory.0.borrow_mut();
                state
                    .files
                    .insert("count.txt".into(), input.as_bytes().to_vec());
                state
                    .files
                    .insert("count.saved".into(), old.as_bytes().to_vec());
            }
            let (failure, prior) = execute(0, &program, &mut Files::new(memory)).unwrap_err();
            assert_eq!(failure.code, Code::AlreadyExists);
            assert_eq!(prior, lines);
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(
                String::from_utf8(out.stderr).unwrap().replace("\r\n", "\n"),
                format!("cerune: {}\n", failure.record())
            );
        } else {
            assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        }
    }
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) fn on_disk(dir: &std::path::Path, run: impl Fn(&std::path::Path) -> Output) {
    use std::fs;
    let mut case = 0;
    check(|input, previous| {
        let root = dir.join(format!("counts-{case}"));
        case += 1;
        fs::create_dir(&root).unwrap();
        fs::write(root.join("count.txt"), input).unwrap();
        let destination = root.join("count.saved");
        if let Some(text) = previous {
            fs::write(&destination, text).unwrap();
        }
        let output = run(&root);
        let saved = destination
            .try_exists()
            .unwrap()
            .then(|| fs::read(destination).unwrap());
        (output, saved)
    });
}
