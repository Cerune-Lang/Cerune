use super::probe;
use crate::runtime::ffi::notifications::*;
use crate::{
    compile_to_bytecode, compile_to_ir,
    embedding::{
        HostValue::I64, IrRoute::*, invoke_function, resolve_function, resolve_ir_function,
    },
};
use std::{sync::Arc, thread};

#[test]
fn reject_full_close_and_drop_without_redirecting_old_events() {
    for n in [0, MAX_PENDING + 1, usize::MAX] {
        assert!(matches!(
            Subscription::open(n),
            Err(OpenError::InvalidCapacity)
        ));
    }
    let mut a = Subscription::open(1).unwrap();
    let (send, token) = a.endpoint();
    assert_eq!(send(0, 1), CLOSED);
    assert_eq!(send(token, i64::MIN), ACCEPTED);
    assert_eq!(send(token, 2), FULL);
    let counts = Counts {
        accepted: 1,
        pending: 1,
        rejected_full: 1,
    };
    assert_eq!(a.counts(), counts);
    assert_eq!(a.counts(), counts);
    let event = a.try_recv().unwrap();
    assert_eq!((event.sequence, event.value), (1, i64::MIN));
    assert!(a.try_recv().is_none());
    assert_eq!(send(token, i64::MAX), ACCEPTED);
    let event = a.try_recv().unwrap();
    assert_eq!((event.sequence, event.value), (2, i64::MAX));
    assert_eq!(send(token, 3), ACCEPTED);
    assert_eq!(
        a.close(),
        Counts {
            accepted: 3,
            ..counts
        }
    );
    let b = Subscription::open(MAX_PENDING).unwrap();
    let (_, second) = b.endpoint();
    assert_ne!(token, second);
    assert_eq!(send(token, 4), CLOSED);
    assert_eq!(b.counts(), Counts::default());
    drop(b);
    assert_eq!(send(second, 5), CLOSED);
}

#[test]
fn close_and_delivery_are_ordered_even_under_contention() {
    let a = Subscription::open(8).unwrap();
    let (post, token) = a.endpoint();
    let start = Arc::new(std::sync::Barrier::new(9));
    let workers: Vec<_> = (1..=8)
        .map(|n| {
            let start = start.clone();
            thread::spawn(move || {
                start.wait();
                post(token, n)
            })
        })
        .collect();
    start.wait();
    let closed = a.close();
    let mut accepted = 0;
    for worker in workers {
        match worker.join().unwrap() {
            ACCEPTED => accepted += 1,
            CLOSED => (),
            status => panic!("unexpected status {status}"),
        }
    }
    assert_eq!(closed.pending, accepted);
    assert_eq!(closed.accepted, accepted as u64);
    assert_eq!(post(token, 9), CLOSED);
}

#[test]
fn a_c_producer_returns_before_delivery_and_replay_never_repeats_the_effect() {
    let dir = tempfile::tempdir().unwrap();
    let file = probe::build(dir.path());
    let mut subscription = Subscription::open(3).unwrap();
    let (post, id) = subscription.endpoint();
    // SAFETY: these signatures match the C test adapter. The library outlives
    // every symbol and producer. Access to the adapter is serialized by join.
    let lib = unsafe { libloading::Library::new(file).unwrap() };
    let (subscribe, emit, press, calls, unsubscribe) = unsafe {
        (
            lib.get::<extern "C" fn(Notify, u64)>(b"subscribe").unwrap(),
            lib.get::<extern "C" fn() -> i32>(b"press_twice_and_close")
                .unwrap(),
            lib.get::<extern "C" fn(i64) -> i32>(b"press").unwrap(),
            lib.get::<extern "C" fn() -> u64>(b"count_calls").unwrap(),
            lib.get::<extern "C" fn()>(b"unsubscribe").unwrap(),
        )
    };
    subscribe(post, id);
    thread::scope(|s| {
        assert_eq!(s.spawn(|| emit()).join().unwrap(), ACCEPTED);
    });
    assert_eq!(calls(), 3);
    assert_eq!(subscription.counts().pending, 3);
    let mut recorded = Vec::new();
    while let Some(event) = subscription.try_recv() {
        recorded.push((event.sequence, event.value));
    }
    assert_eq!(recorded, [(1, 1), (2, 1), (3, 0)]);
    assert_eq!(subscription.close().pending, 0);
    assert_eq!(press(99), CLOSED);
    unsubscribe();
    assert_eq!(press(100), CLOSED);
    let count = calls();
    assert_eq!(count, 5);

    let src = include_str!("../../../experiments/host_calls/presses.ceru");
    let program = Arc::new(compile_to_ir(src).unwrap());
    let vm = resolve_function(Arc::new(compile_to_bytecode(src).unwrap()), "on_event").unwrap();
    let ir = [
        Hir,
        Mir,
        Ssa,
        SsaConstFoldV1,
        SsaCopyElimV1,
        SsaSccpV1,
        SsaLicmV1,
    ]
    .map(|route| resolve_ir_function(program.clone(), "on_event", route).unwrap());
    let mut failure = None;
    for f in ir.into_iter().chain([vm]) {
        let mut value = I64(0);
        for &(sequence, delta) in &recorded {
            let result = invoke_function(&f, &[value, I64(delta)]).unwrap();
            value = *result.return_value().unwrap();
            assert_eq!(result.output(), if sequence == 3 { "2\n" } else { "" });
        }
        assert_eq!(value, I64(2));
        let error = invoke_function(&f, &[I64(i64::MAX), I64(1)]).unwrap_err();
        let reason = error.runtime_failure().unwrap();
        assert_eq!(reason.code.name(), "integer-overflow");
        assert_eq!(reason.span.start(), src.find("count + increment").unwrap());
        assert_eq!(failure.get_or_insert(reason), &reason);
    }
    assert_eq!(calls(), count);
}
