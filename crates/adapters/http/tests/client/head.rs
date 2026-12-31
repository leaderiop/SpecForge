//! An answer's head past what the client reads, and a connection closed before any answer (D-26(5), D-26(6)): each
//! reads the same on every run, whatever the transport's timing. A head past the bound is the cause `NotHttp` (an answer
//! this client cannot read as HTTP), whether hyper refused it in pieces or parsed it whole in one read.

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::time::Duration;

use specforge_effects::http::{Any, MAX_HEAD_BYTES};
use specforge_effects::{Cause, Http as _, OutcomeClass, Unreachable};
use specforge_http::Client;

use super::private;

/// A server on loopback that reads each request's head, then writes `answer` as `pieces` writes (one, or many of 1 KiB
/// with a pause between them) and closes. Its port.
fn serve(answer: Vec<u8>, pieces: bool) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut read = Vec::new();
            let mut byte = [0u8; 1024];
            while !read.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => read.extend_from_slice(&byte[..n]),
                }
            }
            if pieces {
                for chunk in answer.chunks(1024) {
                    if stream.write_all(chunk).is_err() {
                        break;
                    }
                    let _ = stream.flush();
                    std::thread::sleep(Duration::from_micros(200));
                }
            } else {
                let _ = stream.write_all(&answer);
            }
            let _ = stream.flush();
        }
    });
    port
}

/// `HTTP/1.1 200 OK` with one header of `size` bytes of value, and no body.
fn head_of(size: usize) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nX-A: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        "a".repeat(size)
    )
    .into_bytes()
}

#[test]
fn a_head_past_the_bound_reads_the_same_in_one_read_and_in_pieces() {
    for pieces in [false, true] {
        let port = serve(head_of(600_000), pieces);
        for _ in 0..5 {
            let outcome =
                Client::new().request(&private(&format!("http://127.0.0.1:{port}/")), &Any);
            assert_eq!(
                (outcome.class, outcome.cause),
                (
                    OutcomeClass::Unreachable(Unreachable::Reset),
                    Some(Cause::NotHttp)
                ),
                "pieces {pieces}: {outcome:?}"
            );
        }
    }
}

/// A head past the bound but under hyper's buffer (8 KiB and 400 KiB): hyper parses it whole on every run, in one read
/// or in pieces, and the adapter weighs it and refuses it as hyper refuses a head past its buffer.
#[test]
fn a_head_hyper_parses_past_the_bound_reads_as_one_hyper_refuses() {
    for pieces in [false, true] {
        let port = serve(head_of(300_000), pieces);
        for _ in 0..3 {
            let outcome =
                Client::new().request(&private(&format!("http://127.0.0.1:{port}/")), &Any);
            assert_eq!(
                (outcome.class, outcome.cause),
                (
                    OutcomeClass::Unreachable(Unreachable::Reset),
                    Some(Cause::NotHttp)
                ),
                "pieces {pieces}: {outcome:?}"
            );
            assert!(
                outcome
                    .detail
                    .as_deref()
                    .is_some_and(|d| d.contains(&format!("more than the {MAX_HEAD_BYTES}"))),
                "{outcome:?}"
            );
        }
    }
}

#[test]
fn a_head_under_the_bound_is_read_in_one_read_and_in_pieces() {
    for pieces in [false, true] {
        let port = serve(head_of(MAX_HEAD_BYTES / 2), pieces);
        let outcome = Client::new().request(&private(&format!("http://127.0.0.1:{port}/")), &Any);
        assert_eq!(
            outcome.class,
            OutcomeClass::Ok,
            "pieces {pieces}: {outcome:?}"
        );
        assert_eq!(outcome.status, Some(200));
    }
}

/// A head of more header lines than hyper's client reads (150 of `X-n: a`, about 1.5 KB): no HTTP this client reads,
/// the cause [`Cause::NotHttp`] whose words name the header count beside the bound, in one read and in pieces.
#[test]
fn a_head_of_more_headers_than_the_client_reads_is_not_http() {
    let headers: String = (0..150).map(|n| format!("X-{n}: a\r\n")).collect();
    let answer =
        format!("HTTP/1.1 200 OK\r\n{headers}Content-Length: 0\r\nConnection: close\r\n\r\n");
    assert!(answer.len() < 2048 && 150 > specforge_effects::http::MAX_HEADERS);
    for pieces in [false, true] {
        let port = serve(answer.clone().into_bytes(), pieces);
        for _ in 0..5 {
            let outcome =
                Client::new().request(&private(&format!("http://127.0.0.1:{port}/")), &Any);
            assert_eq!(outcome.cause, Some(Cause::NotHttp), "{pieces}: {outcome:?}");
        }
    }
}

/// A server that takes the connection, reads what the client sends first (a TLS ClientHello holds no `\r\n\r\n`) and
/// closes it: a connection was made, and closed, before any answer.
#[test]
fn a_connection_closed_in_the_handshake_reads_as_closed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut byte = [0u8; 4096];
            let _ = stream.read(&mut byte);
        }
    });
    for _ in 0..5 {
        let outcome = Client::new().request(&private(&format!("https://127.0.0.1:{port}/")), &Any);
        assert_eq!(
            outcome.class,
            OutcomeClass::Unreachable(Unreachable::Reset),
            "{outcome:?}"
        );
    }
}
