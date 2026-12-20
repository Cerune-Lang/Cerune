use super::{Memory, Step, execute, hir};
use cerune_lang::{ir, runtime::files::*};
use std::process::Output;

const SIZE: usize = 3;
pub(super) const CASES: [(&str, &[u8; SIZE]); 2] = [
    (
        r#"import "std:fs" as fs;
print("before");
fs::write_new("a.txt", "港", 3);
print("after");"#,
        b"\xe6\xb8\xaf",
    ),
    (
        r#"import "std:fs::bytes" as fs;
print("before");
data: [u8] = array_copy([0u8, 255u8, 10u8]);
fs::write_bytes_new("a.txt", data, 3);
print("after");"#,
        &[0, 255, 10],
    ),
];

// A restart gets a fresh connection to the same file, including an empty file.
fn attempts(
    program: &ir::Program,
    route: usize,
    prefix: &[u8],
    trace: usize,
) -> [Option<Failure>; 2] {
    let memory = Memory::default();
    if !prefix.is_empty() {
        memory
            .0
            .borrow_mut()
            .writes
            .push_back(Step::Count(prefix.len()));
    }
    if prefix.len() < SIZE {
        memory.0.borrow_mut().writes.push_back(Step::Fail);
    }
    std::array::from_fn(|attempt| {
        memory.0.borrow_mut().calls.clear();
        let mut files = Files::with_trace_limit(memory.clone(), trace);
        let result = execute(route, program, &mut files);
        let failure = if attempt == 0 && prefix.len() == SIZE {
            assert_eq!(result.unwrap(), "before\nafter\n");
            None
        } else {
            let (f, output) = result.unwrap_err();
            assert_eq!(output, "before\n");
            let d = f.details;
            assert_eq!((d.limit, d.requested, d.progress_known), (3, Some(3), true));
            let expected = if attempt == 0 {
                (
                    Code::WriteFailed,
                    Phase::Write,
                    prefix.len() as u64,
                    Created::Yes,
                    Cleanup::Closed,
                )
            } else {
                (
                    Code::AlreadyExists,
                    Phase::Open,
                    0,
                    Created::No,
                    Cleanup::NotAttempted,
                )
            };
            assert_eq!(
                (f.code, d.phase, d.transferred, d.created, d.cleanup),
                expected
            );
            Some(f)
        };
        let state = memory.0.borrow();
        assert_eq!(state.files["a.txt"], prefix);
        if attempt == 1 {
            assert_eq!(state.calls, ["open:create:a.txt"]);
        }
        assert_eq!(files.failure(), failure);
        assert_eq!(files.events().len(), usize::from(trace > 0));
        if let Some(event) = files.events().first() {
            assert_eq!(event.failure, failure.map(|f| f.code));
            if let Some(f) = failure {
                assert_eq!(event.details, f.details);
            }
        }
        failure
    })
}

#[test]
fn partial_write_and_restart_preserve_bytes_with_and_without_observation() {
    for (source, data) in CASES {
        let p = hir(source);
        for n in 0..=data.len() {
            let prefix = &data[..n];
            let expected = attempts(&p, 0, prefix, 0);
            for route in 0..4 {
                for trace in [0, 1] {
                    assert_eq!(
                        attempts(&p, route, prefix, trace),
                        expected,
                        "route={route}, n={n}"
                    );
                }
            }
        }
    }
}

#[test]
fn partial_write_is_impossible_when_the_program_limit_rejects_the_payload() {
    for (source, _) in CASES {
        let program = hir(&source.replace(", 3);", ", 2);"));
        for route in 0..4 {
            let memory = Memory::default();
            let mut files = Files::new(memory.clone());
            let (f, output) = execute(route, &program, &mut files).unwrap_err();
            assert_eq!(output, "before\n");
            assert_eq!(
                (f.code, f.details.phase),
                (Code::LimitExceeded, Phase::Validate)
            );
            assert_eq!((f.details.created, f.details.transferred), (Created::No, 0));
            assert!(memory.0.borrow().calls.is_empty());
        }
    }
}

pub(super) fn compare(
    program: &ir::Program,
    prefix: &[u8],
    mut run: impl FnMut() -> (Output, Vec<u8>),
) {
    for failure in attempts(program, 0, prefix, 0) {
        let (out, saved) = run();
        assert_eq!(saved, prefix);
        check_output(out, failure);
    }
}

pub(super) fn check_output(out: Output, failure: Option<Failure>) {
    if let Some(f) = failure {
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert_eq!(out.stdout, b"before\n");
        assert_eq!(
            String::from_utf8(out.stderr).unwrap().replace("\r\n", "\n"),
            format!("cerune: {}\n", f.record())
        );
    } else {
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"before\nafter\n");
        assert!(out.stderr.is_empty());
    }
}

#[cfg(target_os = "linux")]
pub(super) fn on_disk(
    program: &ir::Program,
    data: &[u8],
    dir: &std::path::Path,
    configure: impl Fn(&mut std::process::Command, &std::path::Path),
) {
    use std::{fs, process::Command};
    for n in 0..=data.len() {
        let root = dir.join(format!("limit-{n}"));
        fs::create_dir(&root).unwrap();
        // Limit only the child. Ignoring SIGXFSZ lets write report EFBIG.
        // Keep stdout and stderr on pipes so the limit applies only to the data file.
        let mut cmd = Command::new("timeout");
        cmd.current_dir(dir)
            .args(["-k", "1s", "20s", "env", "--ignore-signal=XFSZ", "prlimit"])
            .arg(format!("--fsize={n}:{n}"))
            .arg("--");
        configure(&mut cmd, &root);
        compare(program, &data[..n], || {
            let output = cmd
                .output()
                .expect("Linux file tests require coreutils and util-linux");
            let saved = fs::read(root.join("a.txt")).unwrap_or_else(|e| panic!("{e}: {output:?}"));
            (output, saved)
        });
    }
}
