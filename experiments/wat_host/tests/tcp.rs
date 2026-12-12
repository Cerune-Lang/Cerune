#[path = "../src/tcp.rs"]
mod host;
use cerune_lang::{
    bytecode::{InstructionKind, InstructionOrigin},
    runtime::net::{Failure, Network, Operation, wasm::Session},
};
use std::io::Write;
use wasmi::{Engine, Linker, Module, Store};

#[derive(Default)]
struct State(Session);
impl AsMut<Session> for State {
    fn as_mut(&mut self) -> &mut Session {
        &mut self.0
    }
}

#[test]
fn generated_receive_records_the_user_call_and_exports_only_main() {
    let expression = "tcp::receive_exact(\"unknown\", 17u64)";
    let source = format!(
        "import \"std:net::tcp\" as tcp;\nfn read() -> tcp::Outcome {{return {expression};}}\nvalue: = read();"
    );
    let vm = cerune_lang::compile_to_bytecode(&source).unwrap();
    let (node, span) = vm
        .functions
        .iter()
        .flat_map(|f| &f.instructions)
        .find_map(|i| {
            let InstructionKind::Call { function_id, .. } = i.kind else {
                return None;
            };
            let InstructionOrigin::Source { node_id, span } = i.origin else {
                return None;
            };
            if vm.functions[function_id].lowering.is_none()
                && source.get(span.start()..span.end()) == Some(expression)
            {
                Some((node_id, span))
            } else {
                None
            }
        })
        .expect("source call for receive_exact");
    let wat = cerune_lang::compile_to_wat(&source).unwrap();
    let end = "  )\n  (export \"main\"";
    assert_eq!(wat.matches(end).count(), 1);
    let wat=wat.replace(end,&format!("    (if (i64.ne (global.get $cerune_array_live) (i64.const 0)) (then unreachable))\n{end}"));
    let engine = Engine::default();
    let module = Module::new(&engine, &wat).unwrap();
    assert_eq!(
        module.exports().map(|e| e.name()).collect::<Vec<_>>(),
        ["main"]
    );
    let mut store = Store::new(&engine, State::default());
    let mut linker = Linker::new(&engine);
    linker
        .func_wrap("cerune", "flush_stdout_v1", || 0i32)
        .unwrap();
    linker
        .func_wrap("cerune", "write_error_byte", |_: i32| ())
        .unwrap();
    assert!(linker.instantiate_and_start(&mut store, &module).is_err());
    host::imports(&mut linker, |state: &mut State| {
        assert!(state.0.last_report().is_some());
    })
    .unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let main = instance.get_typed_func::<(), ()>(&store, "main").unwrap();
    main.call(&mut store, ()).unwrap();
    let report = *store.data().0.last_report().unwrap();
    assert_eq!((report.origin.node_id, report.origin.span), (node, span));
    assert_eq!(
        (
            report.operation,
            report.requested,
            report.transferred,
            report.eof,
            report.failure
        ),
        (
            Operation::ReceiveExact,
            17,
            0,
            false,
            Some(Failure::Unregistered)
        )
    );
    assert!(main.call(&mut store, ()).is_err());
    assert_eq!(store.data().0.last_report(), Some(&report));
}

#[test]
fn only_execute_performs_tcp_io_and_copy_is_repeatable() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let config = serde_json::to_vec(&serde_json::json!({
        "schema": "cerune-tcp-config-v1",
        "endpoints": [{"name": "x", "address": listener.local_addr().unwrap(), "timeout_ms": 1000, "receive_bytes": 16}]
    })).unwrap();
    let mut s = Session::new(Network::from_config(&config).unwrap());
    let site = [21, 2, 32, 45];
    s.begin(1, 0, 1, site).unwrap();
    assert!(s.begin(1, 0, 1, site).is_err());
    assert!(s.chunk(0x0178, 1).is_err());
    assert_eq!(s.chunk(120, 1).unwrap(), 0);
    assert_eq!(s.prepare().unwrap(), (0, 0));
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert!(s.last_report().is_none());
    assert_eq!(s.execute(0).unwrap(), (0, 0, 0));
    assert_eq!(s.last_report().unwrap().failure, None);
    // The client may finish connecting before the server can accept it on WSL.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let mut peer = loop {
        match listener.accept() {
            Ok((peer, _)) => break peer,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(e) => panic!("accept after successful TCP connect: {e}"),
        }
    };
    s.release().unwrap();
    s.begin(2, -1, 1, site).unwrap();
    s.chunk(120, 1).unwrap();
    assert_eq!(s.prepare().unwrap(), (0, 0));
    assert!(s.chunk(88, 1).is_err());
    s.execute(0).unwrap();
    let denied = s.last_report().unwrap();
    assert_eq!(
        (denied.failure, denied.requested, denied.transferred),
        (Some(Failure::PermissionDenied), u64::MAX, 0)
    );
    s.release().unwrap();
    peer.write_all(&[0, 255, 13, 10]).unwrap();
    s.begin(4, 4, 1, site).unwrap();
    s.chunk(120, 1).unwrap();
    assert_eq!(s.prepare().unwrap(), (4, 0));
    assert!(s.execute(3).is_err());
    s.begin(4, 4, 1, site).unwrap();
    s.chunk(120, 1).unwrap();
    s.prepare().unwrap();
    assert_eq!(s.execute(4).unwrap(), (0, 4, 0));
    let report = *s.last_report().unwrap();
    assert_eq!(s.copy(0, 4).unwrap(), 0x0a0dff00);
    assert!(s.execute(4).is_err());
    assert!(s.prepare().is_err());
    assert_eq!(s.copy(0, 4).unwrap(), 0x0a0dff00);
    assert!(s.copy(2, 3).is_err());
    s.release().unwrap();
    assert_eq!(s.last_report(), Some(&report));
}
