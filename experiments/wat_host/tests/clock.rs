use wasmi::{Caller, Engine, Linker, Module, Store};

#[test]
fn guest_checks_host_readings_before_the_next_call() {
    let source = r#"import "std:time" as t;
a: = t::monotonic_ns();
b: = t::monotonic_ns();
c: = t::monotonic_ns();
"#;
    let engine = Engine::default();
    let module = Module::new(&engine, cerune_lang::compile_to_wat(source).unwrap()).unwrap();
    assert_eq!(
        module.exports().map(|e| e.name()).collect::<Vec<_>>(),
        ["main"]
    );
    struct State {
        samples: std::vec::IntoIter<(i64, i32)>,
        diagnostic: Vec<u8>,
    }
    let mut linker = Linker::new(&engine);
    linker
        .func_wrap("cerune", "flush_stdout_v1", || 0i32)
        .unwrap();
    linker
        .func_wrap(
            "cerune",
            "write_error_byte",
            |mut c: Caller<'_, State>, b: i32| c.data_mut().diagnostic.push(b as u8),
        )
        .unwrap();
    let mut empty = Store::new(
        &engine,
        State {
            samples: vec![].into_iter(),
            diagnostic: vec![],
        },
    );
    assert!(linker.instantiate_and_start(&mut empty, &module).is_err());
    linker
        .func_wrap(
            "cerune",
            "clock_monotonic_ns_v1",
            |mut c: Caller<'_, State>, _: i64, _: i64, _: i64, _: i64| {
                c.data_mut().samples.next().expect("read after failure")
            },
        )
        .unwrap();
    for (samples, expected) in [
        (vec![(1, 0)], "cerune-clock-abi-v1"),
        (vec![(0, 0), (0, 7)], "cerune-clock-abi-v1"),
        (vec![(0, 0), (0, 3)], "clock-out-of-range"),
        (vec![(0, 0), (-1, 0), (1, 0)], "clock-reversed"),
        (vec![(0, 0), (0, 2)], "clock-reversed"),
    ] {
        let call = source
            .match_indices("t::monotonic_ns()")
            .nth(samples.len() - 1)
            .unwrap();
        let mut store = Store::new(
            &engine,
            State {
                samples: samples.into_iter(),
                diagnostic: vec![],
            },
        );
        let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
        let main = instance.get_typed_func::<(), ()>(&store, "main").unwrap();
        assert!(main.call(&mut store, ()).is_err());
        let text = std::str::from_utf8(&store.data().diagnostic).unwrap();
        assert!(text.contains(expected), "{text}");
        assert!(
            text.ends_with(&format!(" bytes={}..{}\n", call.0, call.0 + call.1.len())),
            "{text}"
        );
        assert_eq!(store.data().samples.len(), 0);
    }
}
