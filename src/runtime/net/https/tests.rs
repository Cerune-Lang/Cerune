use super::{MAX_FRAMING, MAX_HEAD, Response};
use crate::runtime::net::{Failure, Operation, Outcome, Report, tests::origin};
use std::io::Read;

// Feed the production decoder synthetic bytes. Only a test can provide this
// reader. A configured HTTPS client always authenticates its peer first.
fn decode(mut reader: impl Read, limit: u64) -> (Result<(), Failure>, Option<u16>, Vec<u8>) {
    let mut out = Outcome {
        report: Report {
            endpoint: Some(0),
            operation: Operation::HttpsGet,
            origin: origin(5),
            requested: limit,
            transferred: 0,
            eof: false,
            http_code: None,
            lease: None,
            failure: None,
        },
        bytes: Vec::new(),
    };
    let result = Response::new(|b: &mut [u8]| Ok(reader.read(b).unwrap())).receive(&mut out);
    (result, out.report.http_code, out.bytes)
}

#[test]
fn every_split_preserves_binary_bytes_and_every_incomplete_prefix_fails() {
    let cases: &[&[u8]] = &[
        b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n\0\r\n\xff",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\n\0\r\n3\r\n\r\n\xff\r\n0\r\n\r\n",
    ];
    for &message in cases {
        for i in 0..message.len() {
            let (first, rest) = message.split_at(i);
            let (status, code, body) = decode(first.chain(rest), 4);
            assert_eq!((status, code), (Ok(()), Some(200)), "split at {i}");
            assert_eq!(body, b"\0\r\n\xff");
            let (status, _, prefix) = decode(first, 4);
            assert_eq!(status, Err(Failure::HttpTruncated), "end at {i}");
            assert!(body.starts_with(&prefix));
        }
    }
}

#[test]
fn reject_ambiguous_framing_before_returning_a_body() {
    for fields in [
        "Content-Length: 2\r\nContent-Length: 2",
        "Transfer-Encoding: chunked\r\nContent-Length: 2",
        "Content-Length: 2, 2",
        "Content-Length: 18446744073709551616",
        "Content-Length: 2\nSet-Cookie: sample",
        "Transfer-Encoding: gzip, chunked",
        "Content-Encoding: gzip\r\nContent-Length: 2",
        "Trailer: X-End\r\nTransfer-Encoding: chunked",
    ] {
        let bytes = format!("HTTP/1.1 200 OK\r\n{fields}\r\n\r\nok");
        assert_eq!(
            decode(bytes.as_bytes(), 2),
            (Err(Failure::HttpProtocol), None, vec![])
        );
    }
}

#[test]
fn headers_and_chunk_metadata_have_limits_even_with_small_bodies() {
    let prefix = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nX-Pad: ";
    let room = MAX_HEAD - prefix.len() - 4;
    let header = |n| format!("{prefix}{}\r\n\r\n", "a".repeat(n));
    assert_eq!(decode(header(room).as_bytes(), 0).0, Ok(()));
    assert_eq!(
        decode(header(room + 1).as_bytes(), 0).0,
        Err(Failure::ByteLimit)
    );

    let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
    let tail = "0\r\n\r\n";
    // Each one-byte chunk uses five bytes of framing in addition to its data.
    let count = (MAX_FRAMING - head.len() - tail.len()) / 5;
    for n in [count, count + 1] {
        let msg = format!("{head}{}{tail}", "1\r\nx\r\n".repeat(n));
        let (result, code, body) = decode(msg.as_bytes(), n as u64);
        assert_eq!(code, Some(200));
        assert_eq!(
            result,
            if n == count {
                Ok(())
            } else {
                Err(Failure::ByteLimit)
            }
        );
        assert_eq!(body.len(), n);
    }
}
