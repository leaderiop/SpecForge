//! What a request that got no answer met, read off the error's chain by type (ADR 0335): its class, the same on every
//! OS ([`class_of`]); its cause, when a person must tell it apart to fix it ([`cause_of`]); its text for a person
//! ([`chain`]); and the weight of an answer's head ([`head_bytes`]), which the adapter bounds.

use std::error::Error as StdError;

use reqwest::blocking::Response;
use specforge_effects::{Cause, Unreachable};

use crate::address::Failed;

/// The size of `response`'s head as the server wrote it: its status line, each header line and the blank line.
pub(crate) fn head_bytes(response: &Response) -> usize {
    "HTTP/1.1 000 \r\n\r\n".len()
        + response.status().canonical_reason().map_or(0, str::len)
        + response
            .headers()
            .iter()
            .map(|(name, value)| name.as_str().len() + ": \r\n".len() + value.len())
            .sum::<usize>()
}

/// Why a request got no answer, the same on every OS: any rustls or verifier rejection is `tls`; a connection the
/// server closed (an end of stream, a reset) before any answer, even in the TLS handshake, is `reset`, never no
/// connection made: one was.
pub(crate) fn class_of(error: &reqwest::Error) -> Unreachable {
    let mut source: Option<&(dyn StdError + 'static)> = Some(error);
    while let Some(e) = source {
        match e.downcast_ref::<Failed>() {
            Some(Failed::Dns(_)) => return Unreachable::Dns,
            Some(Failed::Refused(_)) => return Unreachable::RefusedAddress,
            None => {}
        }
        if e.is::<rustls::Error>() {
            return Unreachable::Tls;
        }
        if e.downcast_ref::<std::io::Error>().is_some_and(|io| {
            use std::io::ErrorKind::{ConnectionAborted, ConnectionReset, UnexpectedEof};
            matches!(
                io.kind(),
                UnexpectedEof | ConnectionReset | ConnectionAborted
            )
        }) {
            return Unreachable::Reset;
        }
        // An `io::Error`'s `source` skips the error it wraps: step into it.
        source = match e
            .downcast_ref::<std::io::Error>()
            .and_then(|io| io.get_ref())
        {
            Some(inner) => Some(inner as &(dyn StdError + 'static)),
            None => e.source(),
        };
    }
    if error.is_timeout() {
        Unreachable::Timeout
    } else if error.is_connect() {
        Unreachable::Connect
    } else {
        Unreachable::Reset
    }
}

/// What `error` met, finer than [`class_of`], when it is a cause a person must tell apart to fix it (ADR 0335), each
/// known by its type in the error's chain: a certificate this machine does not trust (rustls's `InvalidCertificate`,
/// whatever the verifier's reason), an `https://` server that answered in something other than TLS (rustls could not
/// read its record: `InvalidMessage`), an answer this client cannot read as HTTP (any of hyper's parse errors, a head,
/// a status, a header, a URI, its own, a head past its buffer or with more header lines than
/// [`specforge_effects::http::MAX_HEADERS`]: hyper names those apart only with its `server` feature; and bytes the
/// server sent before the request, [`unexpected_message`]: all one cause, [`Cause::NotHttp`]), or a redirect whose
/// `Location` the url crate refused (a port past 65535, an IPv4 address past 255: reqwest reads it before any policy).
pub(crate) fn cause_of(error: &reqwest::Error) -> Option<Cause> {
    cause_in(error)
}

/// [`cause_of`] over any error and its chain: what a test makes of hyper's own error reads as reqwest's would.
fn cause_in(error: &(dyn StdError + 'static)) -> Option<Cause> {
    let mut source: Option<&(dyn StdError + 'static)> = Some(error);
    while let Some(e) = source {
        match e.downcast_ref::<rustls::Error>() {
            Some(rustls::Error::InvalidCertificate(_)) => return Some(Cause::UntrustedCertificate),
            Some(rustls::Error::InvalidMessage(_)) => return Some(Cause::NotTls),
            Some(_) => return None,
            None => {}
        }
        if e.downcast_ref::<hyper::Error>()
            .is_some_and(|hyper| hyper.is_parse() || unexpected_message(hyper))
        {
            return Some(Cause::NotHttp);
        }
        if e.is::<url::ParseError>() {
            return Some(Cause::LocationNoUrl);
        }
        // An `io::Error`'s `source` skips the error it wraps: step into it.
        source = match e
            .downcast_ref::<std::io::Error>()
            .and_then(|io| io.get_ref())
        {
            Some(inner) => Some(inner as &(dyn StdError + 'static)),
            None => e.source(),
        };
    }
    None
}

/// Whether `error` is hyper's unexpected message: bytes the server sent while the client had no request in flight
/// (an SSH, SMTP or FTP server speaks first). Whether hyper reads them before it writes the request, or reads them as a
/// head it cannot parse after, is the scheduling's, so both are one cause ([`cause_of`]). hyper names that kind by no
/// predicate: it is the one kind none of them names that carries no source (an I/O, a body's or a write's error
/// carries the error it met).
fn unexpected_message(error: &hyper::Error) -> bool {
    let named = error.is_parse()
        || error.is_user()
        || error.is_canceled()
        || error.is_closed()
        || error.is_incomplete_message()
        || error.is_body_write_aborted()
        || error.is_shutdown()
        || error.is_timeout();
    !named && error.source().is_none()
}

/// `error` and its causes, for a person.
pub(crate) fn chain(error: &dyn StdError) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(e) = source {
        let cause = e.to_string();
        if !text.contains(&cause) {
            text.push_str(": ");
            text.push_str(&cause);
        }
        source = e.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// hyper's unexpected message, made for sure: a server that writes an SSH banner on accept, and an HTTP/1
    /// connection over it whose dispatcher is polled with no request ever sent, so hyper reads the banner while
    /// nothing is in flight. The error is no parse error (no predicate of hyper's names it) and carries no source;
    /// [`cause_in`] reads it as no HTTP only through [`unexpected_message`]. The end-to-end loops in
    /// `tests/client/tls.rs` race the same bytes against the request; this one does not race.
    #[test]
    fn bytes_before_any_request_are_hyper_s_unexpected_message_and_read_as_no_http() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port");
        let address = listener.local_addr().expect("its address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("the client connects");
            stream
                .write_all(b"SSH-2.0-OpenSSH_9.6\r\n")
                .expect("the banner is written");
            // Held open until the client has read the banner and closed.
            let mut rest = Vec::new();
            let _ = std::io::Read::read_to_end(&mut stream, &mut rest);
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let error = runtime.block_on(async {
            let stream = tokio::net::TcpStream::connect(address)
                .await
                .expect("the server listens");
            let (sender, connection) = hyper::client::conn::http1::handshake::<_, String>(
                hyper_util::rt::TokioIo::new(stream),
            )
            .await
            .expect("an HTTP/1 handshake needs no bytes");
            // No request is sent: the connection is driven until it fails on the banner.
            let ended = tokio::time::timeout(std::time::Duration::from_secs(10), connection)
                .await
                .expect("the connection ends on the banner");
            drop(sender);
            ended.expect_err("bytes with no request in flight are an error")
        });
        server.join().expect("the server ends");
        assert!(!error.is_parse(), "{error:?}");
        assert!(unexpected_message(&error), "{error:?}");
        assert_eq!(cause_in(&error), Some(Cause::NotHttp), "{error:?}");
    }
}
