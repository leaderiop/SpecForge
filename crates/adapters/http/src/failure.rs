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
/// a status, a header, a URI, its own, or a head past its buffer: hyper names that one apart only with its `server`
/// feature, so it is the same cause, [`Cause::NotHttp`]), or a redirect whose `Location` the url crate refused (a port
/// past 65535, an IPv4 address past 255: reqwest reads it before any policy).
pub(crate) fn cause_of(error: &reqwest::Error) -> Option<Cause> {
    let mut source: Option<&(dyn StdError + 'static)> = Some(error);
    while let Some(e) = source {
        match e.downcast_ref::<rustls::Error>() {
            Some(rustls::Error::InvalidCertificate(_)) => return Some(Cause::UntrustedCertificate),
            Some(rustls::Error::InvalidMessage(_)) => return Some(Cause::NotTls),
            Some(_) => return None,
            None => {}
        }
        if e.downcast_ref::<hyper::Error>()
            .is_some_and(hyper::Error::is_parse)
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
