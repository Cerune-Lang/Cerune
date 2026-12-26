//! Compare captured and streamed output across four Rust execution APIs.
//! The expected text and all four compiled programs are built before sampling.
use cerune_lang::{
    bytecode, compile_to_ir, ir_executor, mir, mir_executor, run_bytecode,
    runtime::{FailureCode, RuntimeFailure, output::Output},
    ssa_executor,
};
mod allocations;

fn sample<E>(route: &str, run: impl Fn() -> Result<String, E>) -> Result<String, E> {
    drop(run());
    let (result, calls, bytes, peak) = allocations::measure(run);
    let capacity = result.as_ref().ok().map(String::capacity);
    println!(
        "{route} calls={calls} requested={bytes} peak_live_delta={peak} returned_capacity={capacity:?}"
    );
    result
}

// Keep only the unread part of the expected slice. No second output buffer.
struct Compare<'a>(&'a [u8]);

impl std::io::Write for Compare<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.strip_prefix(bytes).expect("unexpected bytes");
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn stream(
    route: &str,
    expected: &[u8],
    reference: Option<RuntimeFailure>,
    run: impl Fn(&mut Output<Compare<'_>>) -> Result<(), RuntimeFailure>,
) {
    let once = || {
        let mut sink = Output::new(Compare(expected));
        let result = run(&mut sink);
        assert!(sink.into_inner().0.is_empty());
        assert_eq!(result, reference.map_or(Ok(()), Err));
    };
    once();
    let ((), calls, bytes, peak) = allocations::measure(once);
    println!("{route} stream calls={calls} requested={bytes} peak_live_delta={peak}");
}

fn main() {
    let rows: usize = std::env::args().nth(1).map_or(2047, |s| s.parse().unwrap());
    assert!(rows <= 16384);
    let payload = "x".repeat(4096);
    let expected = format!("{payload}\n").repeat(rows);
    for stop in [false, true] {
        let tail = if stop {
            r#"print(1 / 0); print("later");"#
        } else {
            ""
        };
        let text = format!(
            r#"mut i: i64 = 0; while i < {rows} {{ print("{payload}"); i = i + 1; }} {tail}"#
        );
        let h = compile_to_ir(&text).unwrap();
        let m = mir::lower(&h).unwrap();
        let s = mir::ssa::construct(&m).unwrap();
        let b = bytecode::lower(&h).unwrap();
        println!("stop={stop} output_bytes={}", expected.len());
        let mut reference: Option<RuntimeFailure> = None;
        let mut check = |output: &str, failure: Option<RuntimeFailure>| {
            assert!(output == expected);
            assert_eq!(failure.is_some(), stop);
            if let Some(f) = failure {
                assert_eq!(f.code, FailureCode::DivisionByZero);
                assert_eq!(&text[f.span.start()..f.span.end()], "1 / 0");
                assert_eq!(*reference.get_or_insert(f), f);
            }
        };
        match sample("hir", || ir_executor::run(&h)) {
            Ok(out) => check(&out, None),
            Err(e) => check(
                e.output(),
                Some(e.runtime_failure().expect("expected runtime failure")),
            ),
        }
        match sample("mir", || mir_executor::run(&m)) {
            Ok(out) => check(&out, None),
            Err(e) => check(
                e.output(),
                Some(e.runtime_failure().expect("expected runtime failure")),
            ),
        }
        match sample("ssa", || ssa_executor::run(&s)) {
            Ok(out) => check(&out, None),
            Err(e) => check(
                e.output(),
                Some(e.runtime_failure().expect("expected runtime failure")),
            ),
        }
        match sample("vm", || run_bytecode(&b)) {
            Ok(out) => check(&out, None),
            Err(e) => check(
                e.vm_error().output(),
                Some(e.runtime_failure().expect("expected runtime failure")),
            ),
        }
        stream("hir", expected.as_bytes(), reference, |writer| {
            ir_executor::run_with_output(&h, writer)
                .map_err(|e| e.runtime_failure().expect("expected runtime failure"))
        });
        stream("mir", expected.as_bytes(), reference, |writer| {
            mir_executor::run_with_output(&m, writer)
                .map_err(|e| e.runtime_failure().expect("expected runtime failure"))
        });
        stream("ssa", expected.as_bytes(), reference, |writer| {
            ssa_executor::run_with_output(&s, writer)
                .map_err(|e| e.runtime_failure().expect("expected runtime failure"))
        });
        stream("vm", expected.as_bytes(), reference, |writer| {
            cerune_lang::run_bytecode_with_output(&b, writer)
                .map_err(|e| e.runtime_failure().expect("expected runtime failure"))
        });
        if let Some(f) = reference {
            println!("{}", f.record());
        }
    }
}
