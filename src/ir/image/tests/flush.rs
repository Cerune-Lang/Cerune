use super::*;
use crate::runtime::output::{Operation, Output};
use serde_json::json;
use std::io::{self, Write};

#[test]
fn flush_requires_its_format_and_a_statement_position() {
    let (ir, vm) = images("print(1); flush(); print(2);");
    assert_eq!(ir["format_version"], IR_FLUSH);
    assert_eq!(vm["vm_format_version"], VM_FLUSH);
    assert_eq!(ir["entry"]["top_level"][1][4], "flush");
    assert_eq!(vm["entry"]["instructions"][2][2], "flush");
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_PROCESS)),
            ("/entry/top_level/1/0", json!(0)),
        ],
    );
    let mut middle = vm["entry"]["instructions"].clone();
    middle.as_array_mut().unwrap().swap(1, 2);
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_PROCESS)),
            ("/entry/instructions/2/0", Json::Null),
            ("/entry/instructions", middle),
        ],
    );
}

#[test]
fn flush_preserves_the_ownership_rules_of_the_program() {
    for code in [
        r#"a: string = "hi"; print(a); flush();"#,
        r#"fn hello() -> string { return "hi"; } print(hello()); flush();"#,
        r#"fn send(s: string) -> void { print(s); flush(); } send("hi");"#,
    ] {
        images(code);
    }
    let (_, vm) = images(r#"a := concat("h", "i"); print(a); flush();"#);
    let mut ops = vm["entry"]["instructions"].clone();
    let steps = ops.as_array_mut().unwrap();
    let release = steps.iter().position(|op| op[2] == "release").unwrap();
    steps.drain(release - 1..=release);
    reject_edits(&vm, &[("/entry/instructions", ops)]);
}

#[derive(Default)]
struct FailingFlush {
    bytes: Vec<u8>,
    attempts: usize,
}

impl Write for FailingFlush {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.attempts += 1;
        Err(io::ErrorKind::BrokenPipe.into())
    }
}

#[test]
fn restored_failure_preserves_the_exact_flush_and_only_prior_output() {
    let text = r#"fn skipped() -> bool { flush(); return true; }
print(false && skipped());
print("雪");
flush();
print(99);"#;
    let (ir, vm) = save(text);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let mut expected = None;
    for trace in [0, 1, 32] {
        for machine in [false, true] {
            let mut out = Output::with_trace_limit(FailingFlush::default(), trace);
            if machine {
                crate::vm::run_with_output(vm.program(), &mut out).unwrap_err();
            } else {
                ir_executor::run_with_output(ir.program(), &mut out).unwrap_err();
            }
            let failure = out.failure().unwrap();
            assert_eq!(failure.operation, Operation::Flush);
            assert_eq!((failure.requested, failure.accepted), (0, 0));
            let origin = failure.origin.unwrap();
            assert_eq!(origin.span.start(), text.rfind("flush();").unwrap());
            assert_eq!(&text[origin.span.start()..origin.span.end()], "flush();");
            assert_eq!(*expected.get_or_insert(failure), failure);
            if trace == 32 {
                let last = out.events().last().unwrap();
                assert_eq!(
                    (last.operation, last.origin),
                    (Operation::Flush, Some(origin))
                );
            }
            assert_eq!(out.flush(), Err(failure));
            let sink = out.into_inner();
            assert_eq!(sink.attempts, 1);
            assert_eq!(sink.bytes, "false\n雪\n".as_bytes());
        }
    }
}
