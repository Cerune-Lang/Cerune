use super::*;
use crate::{
    ir::NodeId,
    source::{SourceId, Span},
};
use std::{
    net::{Shutdown, TcpListener},
    thread,
};

pub(super) fn origin(node: usize) -> Origin {
    Origin {
        node_id: NodeId(node),
        span: Span::in_source(SourceId::from_index(2), 7, 15),
    }
}

fn endpoint(listener: &TcpListener) -> Endpoint {
    Endpoint {
        name: "echo".into(),
        address: listener.local_addr().unwrap(),
        timeout_ms: NonZeroU32::new(5000).unwrap(),
        send_bytes: Some(8),
        receive_bytes: Some(8),
    }
}

#[test]
fn debugging_an_endpoint_omits_the_registration_and_address() {
    let endpoint = Endpoint {
        name: "private-service".into(),
        address: "192.0.2.40:443".parse().unwrap(),
        timeout_ms: NonZeroU32::new(100).unwrap(),
        send_bytes: Some(80),
        receive_bytes: None,
    };
    for view in [format!("{endpoint:?}"), format!("{endpoint:#?}")] {
        assert!(!view.contains("private-service") && !view.contains("192.0.2.40"));
        assert!(view.contains("timeout_ms"));
    }
}

#[test]
fn config_uses_named_socket_addresses_and_explicit_limits() {
    let config = r#"{
  "schema": "cerune-tcp-config-v1",
  "endpoints": [
    { "name": "echo", "address": "127.0.0.1:7000", "timeout_ms": 2000,
      "send_bytes": 1024, "receive_bytes": 4096 }
  ]
}"#;
    let mut net = Network::from_config(config.as_bytes()).unwrap();
    assert_eq!(
        net.execute("echo", Request::Receive(4097), origin(0))
            .report
            .failure,
        Some(Failure::ByteLimit)
    );
    assert_eq!(
        net.execute("echo", Request::Receive(4096), origin(0))
            .report
            .failure,
        Some(Failure::NotConnected)
    );
    for (from, to) in [
        ("127.0.0.1:7000", "localhost:7000"),
        ("127.0.0.1:7000", "127.0.0.1:0"),
        ("2000", "0"),
        ("tcp-config-v1", "tcp-config-v2"),
        ("send_bytes", "send_byte"),
    ] {
        assert!(
            Network::from_config(config.replace(from, to).as_bytes()).is_err(),
            "{to}"
        );
    }
    let mut receive_only = Network::from_config(config.replace("1024", "null").as_bytes()).unwrap();
    assert_eq!(
        receive_only
            .execute("echo", Request::Send(&[]), origin(1))
            .report
            .failure,
        Some(Failure::PermissionDenied)
    );
    assert!(Network::from_config(&vec![b' '; Network::MAX_CONFIG_BYTES + 1]).is_err());
}

#[test]
fn a_held_connection_rejects_reads_before_reserving_their_result() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut net = Network::new(vec![endpoint(&listener)]).unwrap();
    let connected = net.execute("echo", Request::Connect, origin(1));
    assert_eq!(connected.report.failure, None);
    let (mut peer, _) = listener.accept().unwrap();
    peer.write_all(b"ok").unwrap();

    let (work, _, lease) = net
        .prepare_task("echo", task::Data::ReceiveExact(1), origin(2))
        .unwrap();
    // The caller owns the lease before the worker starts and until collection.
    // Neither a heap limit nor worker scheduling should hide PermissionDenied.
    for (operation, request) in [
        (Operation::Receive, Request::Receive(8)),
        (Operation::ReceiveExact, Request::ReceiveExact(8)),
    ] {
        assert_eq!(net.result_capacity("echo", operation, 8), 0);
        let read = net.execute("echo", request, origin(3));
        assert_eq!(read.report.failure, Some(Failure::PermissionDenied));
        assert_eq!(read.report.transferred, 0);
        assert!(read.bytes.is_empty());
    }
    drop(work);
    drop(lease);
    assert_eq!(net.result_capacity("echo", Operation::ReceiveExact, 8), 8);
    let read = net.execute("echo", Request::ReceiveExact(2), origin(4));
    assert_eq!(read.bytes, b"ok");
}

#[test]
fn split_binary_reply_eof_and_reconnect() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut net = Network::new(vec![endpoint(&listener)]).unwrap();
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut got = [0; 3];
        stream.read_exact(&mut got).unwrap();
        assert_eq!(got, [0, 255, 10]);
        stream.write_all(&[0, 255]).unwrap();
        stream.write_all(b"\r\n!").unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        stream.read_exact(&mut got[..1]).unwrap();
        assert_eq!(got[0], 42);
        let (mut second, _) = listener.accept().unwrap();
        second.write_all(b"B").unwrap();
    });
    let c = net.execute("echo", Request::Connect, origin(1)).report;
    assert_eq!(c.failure, None);
    assert_eq!(c.endpoint, Some(0));
    assert_eq!(c.origin, origin(1));
    assert_eq!(net.last_report(), Some(&c));
    assert_eq!(net.last_report(), Some(&c));
    assert_eq!(
        net.execute("echo", Request::Connect, origin(2))
            .report
            .failure,
        Some(Failure::AlreadyConnected)
    );
    let sent = net
        .execute("echo", Request::Send(&[0, 255, 10]), origin(3))
        .report;
    assert_eq!((sent.transferred, sent.failure), (3, None));
    let empty = net.execute("echo", Request::Receive(0), origin(4));
    assert!(empty.bytes.is_empty() && !empty.report.eof && empty.report.failure.is_none());
    let first = net.execute("echo", Request::ReceiveExact(4), origin(5));
    assert_eq!(first.bytes, [0, 255, 13, 10]);
    assert!(!first.report.eof);
    let rest = net.execute("echo", Request::ReceiveExact(4), origin(6));
    assert_eq!(rest.bytes, b"!");
    assert_eq!(
        (
            rest.report.requested,
            rest.report.transferred,
            rest.report.eof,
            rest.report.failure
        ),
        (4, 1, true, None)
    );
    assert!(
        net.execute("echo", Request::Receive(1), origin(7))
            .report
            .eof
    );
    assert_eq!(
        net.execute("echo", Request::Send(&[42]), origin(8))
            .report
            .transferred,
        1
    );
    assert_eq!(
        net.execute("echo", Request::Disconnect, origin(9))
            .report
            .failure,
        None
    );
    assert_eq!(
        net.execute("echo", Request::Receive(1), origin(10))
            .report
            .failure,
        Some(Failure::NotConnected)
    );
    assert_eq!(
        net.execute("echo", Request::Connect, origin(11))
            .report
            .failure,
        None
    );
    let exact = net.execute("echo", Request::Receive(1), origin(12));
    assert_eq!(exact.bytes, b"B");
    assert!(!exact.report.eof); // Reading exactly one byte never probes for a second.
    assert_eq!(
        net.execute("echo", Request::Disconnect, origin(13))
            .report
            .failure,
        None
    );
    peer.join().unwrap();
}

#[test]
fn receive_returns_while_the_peer_waits_for_our_reply() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut ep = endpoint(&listener);
    ep.receive_bytes = Some(100);
    let mut net = Network::new(vec![ep]).unwrap();
    assert_eq!(
        net.execute("echo", Request::Connect, origin(0))
            .report
            .failure,
        None
    );
    let (mut peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    peer.write_all(b"abc").unwrap();
    let mut received = Vec::new();
    while received.len() < 3 {
        let fragment = net.execute("echo", Request::Receive(100), origin(1));
        assert_eq!(fragment.report.operation, Operation::Receive);
        assert_eq!(fragment.report.requested, 100);
        assert_eq!(fragment.report.transferred, fragment.bytes.len() as u64);
        assert!(
            !fragment.bytes.is_empty() && !fragment.report.eof && fragment.report.failure.is_none()
        );
        received.extend_from_slice(&fragment.bytes);
    }
    assert_eq!(received, b"abc");
    assert_eq!(
        net.execute("echo", Request::Send(b"!"), origin(2))
            .report
            .transferred,
        1
    );
    let mut ack = [0; 1];
    peer.read_exact(&mut ack).unwrap();
    assert_eq!(ack, *b"!");
    peer.shutdown(Shutdown::Write).unwrap();
    let end = net.execute("echo", Request::ReceiveExact(2), origin(3));
    assert_eq!(end.report.operation, Operation::ReceiveExact);
    assert!(end.bytes.is_empty() && end.report.eof && end.report.failure.is_none());
}

#[test]
fn one_receive_joins_more_than_one_socket_buffer_without_lookahead() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut ep = endpoint(&listener);
    ep.receive_bytes = Some(16385);
    let mut net = Network::new(vec![ep]).unwrap();
    assert_eq!(
        net.execute("echo", Request::Connect, origin(0))
            .report
            .failure,
        None
    );
    let (mut peer, _) = listener.accept().unwrap();
    let payload: Vec<u8> = (0..16385).map(|n| (n % 251) as u8).collect();
    peer.write_all(&payload).unwrap();
    let out = net.execute("echo", Request::ReceiveExact(16385), origin(1));
    assert_eq!(
        (out.report.transferred, out.report.eof, out.report.failure),
        (16385, false, None)
    );
    assert_eq!(out.bytes, payload);
    peer.shutdown(Shutdown::Write).unwrap();
    assert!(
        net.execute("echo", Request::Receive(1), origin(2))
            .report
            .eof
    );
}

#[test]
fn denied_and_oversize_operations_do_not_touch_the_peer() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut ep = endpoint(&listener);
    assert!(Network::new(vec![ep.clone(), ep.clone()]).is_err());
    ep.send_bytes = None;
    let mut net = Network::new(vec![ep]).unwrap();
    assert_eq!(
        net.execute("127.0.0.1", Request::Connect, origin(0))
            .report
            .failure,
        Some(Failure::Unregistered)
    );
    assert_eq!(
        net.execute("echo", Request::Disconnect, origin(1))
            .report
            .failure,
        Some(Failure::NotConnected)
    );
    assert_eq!(
        net.execute("echo", Request::Connect, origin(2))
            .report
            .failure,
        None
    );
    let (mut peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    peer.write_all(b"x").unwrap();
    let refused = net.execute("echo", Request::Send(b"secret"), origin(3));
    assert_eq!(
        (refused.report.failure, refused.report.transferred),
        (Some(Failure::PermissionDenied), 0)
    );
    let large = net.execute("echo", Request::Receive(u64::MAX), origin(4));
    assert_eq!(
        (large.report.failure, large.report.transferred),
        (Some(Failure::ByteLimit), 0)
    );
    assert_eq!(
        net.execute("echo", Request::Receive(1), origin(5)).bytes,
        b"x"
    );
    assert_eq!(
        net.execute("echo", Request::Disconnect, origin(6))
            .report
            .failure,
        None
    );
    assert_eq!(peer.read(&mut [0; 8]).unwrap(), 0);
}

#[test]
fn receive_timeout_keeps_prefix_and_next_call_reads_only_the_suffix() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut ep = endpoint(&listener);
    ep.timeout_ms = NonZeroU32::new(200).unwrap();
    let mut net = Network::new(vec![ep]).unwrap();
    assert_eq!(
        net.execute("echo", Request::Connect, origin(0))
            .report
            .failure,
        None
    );
    let (mut peer, _) = listener.accept().unwrap();
    peer.write_all(b"x").unwrap();
    // The peer stays open with no second byte until the receive returns.
    let out = net.execute("echo", Request::ReceiveExact(2), origin(1));
    assert_eq!(
        (out.report.transferred, out.report.failure, out.report.eof),
        (1, Some(Failure::TimedOut), false)
    );
    assert_eq!(out.bytes, b"x");
    peer.write_all(b"y").unwrap();
    assert_eq!(
        net.execute("echo", Request::Receive(1), origin(2)).bytes,
        b"y"
    );
}

#[test]
fn send_retries_only_unaccepted_bytes_and_preserves_progress_on_error() {
    let mut report = Report {
        endpoint: Some(0),
        operation: Operation::Send,
        origin: origin(1),
        requested: 5,
        transferred: 0,
        eof: false,
        http_code: None,
        lease: None,
        failure: None,
    };
    let mut calls = vec![];
    let mut replies = [
        Ok(2),
        Err(io::ErrorKind::Interrupted.into()),
        Ok(1),
        Err(io::ErrorKind::BrokenPipe.into()),
    ]
    .into_iter();
    let result = transfer(&mut report, Duration::from_secs(5), |offset, _| {
        calls.push(offset);
        replies.next().unwrap()
    });
    assert_eq!(result, Err(Failure::Transport));
    assert_eq!(report.transferred, 3);
    assert_eq!(calls, [0, 2, 2, 3]);
    assert_eq!(
        transfer(&mut report, Duration::from_secs(5), |_, _| Ok(0)),
        Err(Failure::NoProgress)
    );
    assert_eq!(report.transferred, 3);
}

#[test]
fn tickets_follow_the_live_stream_and_survive_rejected_operations() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let ep = endpoint(&listener);
    let mut other = ep.clone();
    other.name = "other".into();
    let mut net = Network::new(vec![ep, other]).unwrap();
    let run = |net: &mut Network, name, op| net.execute(name, op, origin(8)).report;
    let denied = Some(Failure::PermissionDenied);
    assert_eq!(
        run(&mut net, "missing", Request::Claim).failure,
        Some(Failure::Unregistered)
    );
    assert_eq!(
        run(&mut net, "echo", Request::Claim).failure,
        Some(Failure::NotConnected)
    );
    for name in ["echo", "other"] {
        assert_eq!(run(&mut net, name, Request::Connect).failure, None);
        let _ = listener.accept().unwrap();
    }
    assert_eq!(run(&mut net, "echo", Request::Close(0)).failure, denied);
    let id = run(&mut net, "echo", Request::Claim).lease.unwrap();
    let other = run(&mut net, "other", Request::Claim).lease.unwrap();
    assert_ne!(id, other);
    for request in [
        Request::Claim,
        Request::Transfer(other),
        Request::Close(other),
        Request::Disconnect,
    ] {
        let report = run(&mut net, "echo", request);
        assert_eq!(report.failure, denied);
        assert_eq!(report.lease, None);
    }
    net.last_lease = u64::MAX - 1;
    let last = run(&mut net, "echo", Request::Transfer(id)).lease.unwrap();
    assert_eq!(last, u64::MAX);
    let failed = run(&mut net, "echo", Request::Transfer(last));
    assert_eq!(failed.failure, Some(Failure::AllocationFailed));
    assert_eq!(failed.lease, None);
    assert_eq!(run(&mut net, "echo", Request::Close(last)).failure, None);
    assert_eq!(
        run(&mut net, "echo", Request::Close(last)).failure,
        Some(Failure::NotConnected)
    );
    assert_eq!(run(&mut net, "other", Request::Close(other)).failure, None);
}

#[test]
fn listener_permissions_and_socket_lifetimes_follow_each_operation() {
    for owned in [false, true] {
        check_listener(owned);
    }
}

fn check_listener(owned: bool) {
    let reserved = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut ep = endpoint(&reserved);
    ep.timeout_ms = 15.try_into().unwrap();
    let mut outbound = Network::new(vec![ep.clone()]).unwrap();
    assert_eq!(
        outbound
            .execute("echo", Request::Listen, origin(0))
            .report
            .failure,
        Some(Failure::PermissionDenied)
    );
    assert!(Network::with_listeners(vec![ep.clone()], vec![ep.clone()]).is_err());
    let names = ["echo".to_owned()].into_iter().collect();
    let mut only_client = Network::with_listeners(vec![], vec![ep.clone()])
        .unwrap()
        .restrict_names(&names);
    assert_eq!(
        only_client
            .execute("echo", Request::Listen, origin(0))
            .report
            .failure,
        Some(Failure::Unregistered)
    );
    let addr = ep.address;
    let mut net = Network::with_listeners(vec![], vec![ep])
        .unwrap()
        .restrict_roles(&Default::default(), &names);
    let mut run = |op| net.execute("echo", op, origin(9)).report.failure;
    assert_eq!(run(Request::Connect), Some(Failure::PermissionDenied));
    assert_eq!(run(Request::Accept), Some(Failure::NotConnected));
    assert_eq!(run(Request::Listen), Some(Failure::Transport));
    drop(reserved);
    assert_eq!(run(Request::Listen), None);
    assert_eq!(run(Request::Listen), None);
    assert_eq!(run(Request::Accept), Some(Failure::TimedOut));
    let mut peer = TcpStream::connect(addr).unwrap();
    assert_eq!(run(Request::Accept), None);
    assert_eq!(run(Request::Accept), Some(Failure::AlreadyConnected));
    if owned {
        assert_eq!(run(Request::Claim), None);
        assert_eq!(run(Request::Disconnect), Some(Failure::PermissionDenied));
    }
    assert_eq!(run(Request::CloseListener), None);
    assert_eq!(run(Request::CloseListener), None);
    assert_eq!(run(Request::Send(&[42])), None);
    let mut byte = [0];
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    peer.read_exact(&mut byte).unwrap();
    assert_eq!(byte, [42]);
    assert_eq!(
        run(if owned {
            Request::Close(1)
        } else {
            Request::Disconnect
        }),
        None
    );
    assert_eq!(run(Request::Accept), Some(Failure::NotConnected));
    assert_eq!(net.last_report().unwrap().origin, origin(9));
}

#[cfg(feature = "tls")]
#[test]
fn secure_registrations_require_explicit_protocol_authority_and_limits() {
    use serde_json::json;
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let client = endpoint(&listener);
    let mut cfg = json!({"schema":"cerune-tcp-config-v3","endpoints":[client],"listeners":[],
        "tls":[{"name":"probe","address":addr,"server_name":"localhost","timeout_ms":100,"receive_bytes":16}],
        "https":[{"name":"app","address":addr,"server_name":"localhost","path":"/checks","timeout_ms":100,"send_bytes":256,"receive_bytes":16}]});
    let network = |v: &serde_json::Value| Network::from_config(&serde_json::to_vec(v).unwrap());
    let mut net = network(&cfg).unwrap();
    for (name, req) in [
        ("probe", Request::Connect),
        ("echo", Request::ConnectTls),
        ("echo", Request::HttpsGet(1)),
        ("app", Request::Connect),
        ("app", Request::ConnectTls),
        ("probe", Request::HttpsGet(1)),
        ("probe", Request::Send(b"forbidden")),
    ] {
        assert_eq!(
            net.execute(name, req, origin(7)).report.failure,
            Some(Failure::PermissionDenied)
        );
    }
    assert_eq!(
        net.execute("app", Request::HttpsGet(17), origin(8))
            .report
            .failure,
        Some(Failure::ByteLimit)
    );
    let mut net = net.restrict_roles(&Default::default(), &["probe".into(), "app".into()].into());
    assert_eq!(
        net.execute("probe", Request::ConnectTls, origin(9))
            .report
            .failure,
        Some(Failure::Unregistered)
    );
    assert_eq!(
        net.execute("app", Request::HttpsGet(1), origin(10))
            .report
            .failure,
        Some(Failure::Unregistered)
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    for (key, value) in [
        ("path", "//other.invalid"),
        ("path", "bad"),
        ("path", "/x#token"),
        ("path", "/a\r\nCookie: credential"),
        ("server_name", "credential@localhost"),
        ("server_name", "localhost\r\n"),
        ("name", "probe"),
        ("cookie", "credential"),
        ("ca_pem", "-----BEGIN PRIVATE KEY-----credential"),
    ] {
        let mut bad = cfg.clone();
        bad["https"][0][key] = json!(value);
        let Err(message) = network(&bad) else {
            panic!("invalid {key} accepted");
        };
        assert!(!message.contains("credential"));
    }
    cfg["https"][0]["send_bytes"] = json!(1);
    assert!(network(&cfg).is_err());
}
