use std::time::{Duration, SystemTime};

use http::StatusCode;
use serde::de::DeserializeOwned;
use specforge_effects::http::{Any, MAX_REDIRECTS};
use specforge_effects::{
    Cause, Header, HttpOutcome, HttpRequest, OutcomeClass, Redirected, SharedHttp, Unreachable,
};
use specforge_registry_wire::reply::{self, Failure};
use specforge_registry_wire::{
    ErrorCode, PackageMetadata, PackageSignature, PublishReceipt, SearchHit, SearchQuery,
    SearchResults, Timestamp, TokenVerified, VersionList, address::Call, form,
};

use super::registry_client::{RegistryClient, RegistryError};
use super::registry_config::{RegistryConfig, RegistryCredential};
use specforge_package::DeclaredPackage;
use specforge_package::MAX_PACKAGE_BYTES;
use specforge_package::PackageName;
use specforge_package::Version;

/// The registry protocol over the effect plane's `Http` port (ADR 0335): the token is a sensitive header (dropped on
/// a redirect to another origin), every call is held to one timeout, and every body to its cap.
pub struct HttpRegistryClient {
    http: SharedHttp,
    timeout: Duration,
}

impl HttpRegistryClient {
    pub fn new(http: SharedHttp) -> Self {
        Self {
            http,
            timeout: Duration::from_secs(30),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// `method url` with `credential` as its bearer token, its body read up to `cap` bytes. A registry is where its
    /// user configured it, so a private address is allowed.
    fn call(
        &self,
        method: &str,
        url: &str,
        credential: Option<&RegistryCredential>,
        cap: u64,
    ) -> HttpRequest {
        HttpRequest {
            method: method.into(),
            url: url.into(),
            headers: credential
                .map(|c| Header::sensitive("Authorization", format!("Bearer {}", c.token())))
                .into_iter()
                .collect(),
            body: None,
            body_cap: cap,
            timeout_ms: self.timeout.as_millis() as u64,
            max_redirects: MAX_REDIRECTS,
            allow_private: specforge_effects::Private::Any,
            keep_headers: vec!["retry-after".into()],
            secret: None,
        }
    }

    fn send(&self, request: &HttpRequest) -> HttpOutcome {
        self.http.request(request, &Any)
    }

    /// `GET address` with `credential`, its answer read as `T`; an error names the address as `named`.
    fn get<T: DeserializeOwned>(
        &self,
        address: &str,
        named: &str,
        credential: Option<&RegistryCredential>,
        subject: &str,
    ) -> Result<T, RegistryError> {
        let outcome = self.send(&self.call("GET", address, credential, MAX_PACKAGE_BYTES));
        answer(outcome, address, named, subject)
    }
}

impl RegistryClient for HttpRegistryClient {
    fn versions(
        &self,
        name: &PackageName,
        registry: &RegistryConfig,
        credential: Option<&RegistryCredential>,
    ) -> Result<Vec<Version>, RegistryError> {
        let credential = credential.filter(|c| c.is_for(registry));
        let call = Call::Package(name);
        let (address, named) = (
            registry.url.address(&call),
            registry.url.written_address(&call),
        );
        let body: VersionList = self.get(&address, &named, credential, name.as_str())?;
        Ok(body.versions)
    }

    fn metadata(
        &self,
        name: &PackageName,
        version: &Version,
        registry: &RegistryConfig,
        credential: Option<&RegistryCredential>,
    ) -> Result<PackageMetadata, RegistryError> {
        let credential = credential.filter(|c| c.is_for(registry));
        let subject = format!("{name}@{version}");
        let call = Call::Version(name, version);
        let (address, named) = (
            registry.url.address(&call),
            registry.url.written_address(&call),
        );
        let mut body: PackageMetadata = self.get(&address, &named, credential, &subject)?;
        body.wasm_url = registry
            .url
            .download_address(&body.wasm_url)
            .map_err(|why| RegistryError::InvalidReply {
                subject,
                message: format!("{named}: {why}"),
            })?;
        Ok(body)
    }

    fn download(
        &self,
        metadata: &PackageMetadata,
        registry: &RegistryConfig,
        credential: Option<&RegistryCredential>,
    ) -> Result<Vec<u8>, RegistryError> {
        let wasm_url = metadata.wasm_url.as_str();
        // The registry's token goes to the registry, not to wherever it points a download.
        let credential =
            credential.filter(|c| c.is_for(registry) && registry.url.same_origin(wasm_url));
        let outcome = self.send(&self.call("GET", wasm_url, credential, metadata.download_limit()));
        match outcome.status {
            Some(200) | None => read(outcome, wasm_url)
                .map(|(_, body)| body)
                .map_err(|why| {
                    unread(why, wasm_url, &subject_of(metadata), || over_text(metadata))
                }),
            Some(_) => Err(failure_of(outcome, wasm_url, wasm_url)),
        }
    }

    fn search(
        &self,
        query: &SearchQuery,
        registry: &RegistryConfig,
        credential: Option<&RegistryCredential>,
    ) -> Result<Vec<SearchHit>, RegistryError> {
        let credential = credential.filter(|c| c.is_for(registry));
        let call = Call::Search(query);
        let (address, named) = (
            registry.url.address(&call),
            registry.url.written_address(&call),
        );
        let body: SearchResults = self.get(&address, &named, credential, &query.q)?;
        Ok(body.results)
    }

    fn publish(
        &self,
        package: &DeclaredPackage<'_>,
        wasm: &[u8],
        manifest_json: &str,
        signature: &PackageSignature,
        registry: &RegistryConfig,
        credential: Option<&RegistryCredential>,
    ) -> Result<PublishReceipt, RegistryError> {
        let credential = credential.filter(|c| c.is_for(registry));
        let (name, version) = (package.name(), package.version());
        let call = Call::Version(name, version);
        let (url, named) = (
            registry.url.address(&call),
            registry.url.written_address(&call),
        );

        // The multipart body is built here: deterministic and length-known.
        let boundary = format!(
            "specforge-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let mut request = self.call("PUT", &url, credential, MAX_PACKAGE_BYTES);
        request
            .headers
            .push(Header::plain("Content-Type", form::content_type(&boundary)));
        request.body = Some(form::body(
            &boundary,
            manifest_json,
            wasm,
            Some(&signature.to_json()),
        ));

        let outcome = self.send(&request);
        if outcome.status == Some(409) {
            return Err(RegistryError::DuplicateVersion {
                name: name.to_string(),
                version: version.to_string(),
            });
        }
        answer(outcome, &url, &named, &format!("{name}@{version}"))
    }

    fn authenticate(
        &self,
        registry: &RegistryConfig,
        credential: &RegistryCredential,
    ) -> Result<Option<Timestamp>, RegistryError> {
        let (url, named) = (
            registry.url.address(&Call::AuthVerify),
            registry.url.written_address(&Call::AuthVerify),
        );
        let mut request = self.call("POST", &url, Some(credential), MAX_PACKAGE_BYTES);
        request
            .headers
            .push(Header::plain("Content-Type", "application/json"));
        request.body = Some(b"{}".to_vec());
        let body: TokenVerified =
            answer(self.send(&request), &url, &named, registry.url.written())?;
        Ok(body.expires_at)
    }
}

/// Why a call's answer was not read to its end, and the hop it reached when a redirect led it away from the address
/// it was sent to.
struct Unread {
    why: Why,
    /// The address that failed when it is not the one called (the transport's `final_url`: a redirect's target, the
    /// server's text, masked and escaped with the rest of the message through the door).
    hop: Option<String>,
}

/// What stopped a call.
enum Why {
    /// Longer than its limit: its `Content-Length` said so, or its `limit + 1`th byte arrived.
    Over,
    /// No answer, or a body still arriving, when the call's timeout ran out.
    Late,
    /// The transport failed while reading the body, for this reason.
    Broken(Unreachable, Option<Cause>),
    /// No answer came: the class of what stopped the call, and the finer cause the transport knew.
    Unanswered(OutcomeClass, Option<Cause>),
}

/// An answer's status and whole body (ADR 0250: the port read at most the call's cap, all of it within its
/// timeout), or why there is none, for the call sent to `sent`. The transport's own text (`outcome.detail`) is not
/// kept: it names the address as the `url` crate rewrote it, so an error names the address as written, and says the
/// class and the cause in words ([`unanswered`]), and the hop that failed when a redirect led elsewhere.
fn read(outcome: HttpOutcome, sent: &str) -> Result<(u16, Vec<u8>), Unread> {
    let hop = (outcome.final_url != sent).then(|| outcome.final_url.clone());
    let why = match (outcome.class, outcome.status) {
        (OutcomeClass::Ok | OutcomeClass::Status(_), Some(status)) => {
            return Ok((status, outcome.body));
        }
        (OutcomeClass::Capped, _) => Why::Over,
        (OutcomeClass::Unreachable(Unreachable::Timeout), _) => Why::Late,
        (OutcomeClass::Unreachable(why), Some(_)) => Why::Broken(why, outcome.cause),
        (class, _) => Why::Unanswered(class, outcome.cause),
    };
    Err(Unread { why, hop })
}

/// What stopped a call, in words: the cause the transport knew when it is one a person must tell apart, else the
/// class of its outcome.
fn unanswered(class: OutcomeClass, cause: Option<Cause>) -> String {
    match cause {
        Some(Cause::UntrustedCertificate) => {
            return "the server's certificate is not one this machine trusts".into();
        }
        Some(Cause::NotTls) => {
            return "the server does not speak TLS, though the address is https://".into();
        }
        Some(Cause::NotHttp) => {
            return format!(
                "the server answered with something this client cannot read as HTTP: no HTTP, more than {} headers, \
                 or a head larger than the {} KiB it reads",
                specforge_effects::http::MAX_HEADERS,
                specforge_effects::http::MAX_HEAD_BYTES / 1024
            );
        }
        Some(Cause::LocationNoUrl) => {
            return "it was redirected to a Location that is no URL".into();
        }
        None => {}
    }
    match class {
        OutcomeClass::Unreachable(why) => match why {
            Unreachable::Dns => "its host name did not resolve",
            Unreachable::Connect => "no connection could be made",
            Unreachable::Tls => "the TLS handshake failed",
            Unreachable::Timeout => "it timed out",
            Unreachable::Reset => "the connection was closed",
            Unreachable::Proxy => "the proxy failed",
            Unreachable::RefusedAddress => "its host resolves only to addresses no call may reach",
        }
        .into(),
        OutcomeClass::Redirect(Redirected::Limit) => {
            format!("it was redirected more than {MAX_REDIRECTS} times")
        }
        OutcomeClass::Redirect(Redirected::Downgrade) => {
            "it was redirected from https to http".into()
        }
        OutcomeClass::Redirect(Redirected::Refused) => "a redirect was refused".into(),
        OutcomeClass::Deadline => "it ran out of time".into(),
        OutcomeClass::Denied => "the call was not permitted".into(),
        other => format!("the call ended as {other}"),
    }
}

/// The download of `metadata`'s binary, longer than [`PackageMetadata::download_limit`] allows (ADR 0250): the
/// error both adapters give, so their text is one.
#[cfg(any(test, feature = "testing"))]
pub(crate) fn oversized(metadata: &PackageMetadata) -> RegistryError {
    // Read at the address called: the memory registry follows no redirect.
    let over = Unread {
        why: Why::Over,
        hop: None,
    };
    unread(over, &metadata.wasm_url, &subject_of(metadata), || {
        over_text(metadata)
    })
}

fn subject_of(metadata: &PackageMetadata) -> String {
    format!("{}@{}", metadata.name, metadata.version)
}

/// What a download over its limit exceeded: the size its reply declares, else the ceiling.
fn over_text(metadata: &PackageMetadata) -> String {
    let limit = metadata.download_limit();
    if metadata.size_bytes == limit {
        format!("the download is larger than the {limit} bytes its reply declares (size_bytes)")
    } else {
        "the download is larger than 64 MiB (67108864 bytes), the largest package a registry accepts"
            .into()
    }
}

/// The error a body that was read as `unread` is, for the answer at `address` about `subject`; `over` says what it
/// exceeded. When a redirect led the call to another hop, the error names that hop as where it failed (D-24(3)): the
/// address called answered, with the redirect.
fn unread(
    unread: Unread,
    address: &str,
    subject: &str,
    over: impl FnOnce() -> String,
) -> RegistryError {
    let at = |said: String| match &unread.hop {
        Some(hop) => format!("it was redirected to {hop}, where {said}"),
        None => said,
    };
    match unread.why {
        Why::Over => RegistryError::InvalidReply {
            subject: subject.to_string(),
            message: format!("{address}: {}", at(over())),
        },
        Why::Late => RegistryError::Timeout {
            url: match &unread.hop {
                Some(hop) => format!("{address}, redirected to {hop}"),
                None => address.to_string(),
            },
        },
        Why::Broken(why, cause) => RegistryError::NetworkError {
            message: format!(
                "failed to read the response body from {address}: {}",
                at(unanswered(OutcomeClass::Unreachable(why), cause))
            ),
        },
        Why::Unanswered(class, cause) => RegistryError::NetworkError {
            message: format!(
                "error sending request for {address}: {}",
                at(unanswered(class, cause))
            ),
        },
    }
}

/// `outcome`, the answer to the call sent to `sent`, read the one way every call reads (ADR 0044 D2 as amended
/// by ADR 0075). `address` is the call's address as an error names it: the registry's root as the user wrote it
/// ([`specforge_registry_wire::RegistryRoot::written_address`]), never as the `url` crate rewrote it.
fn answer<T: DeserializeOwned>(
    outcome: HttpOutcome,
    sent: &str,
    address: &str,
    subject: &str,
) -> Result<T, RegistryError> {
    let retry_after = outcome.header("retry-after").map(str::to_string);
    let (status, body) = read(outcome, sent).map_err(|why| {
        unread(why, address, subject, || {
            "the answer is larger than 64 MiB (67108864 bytes), more than any registry answer may be"
                .into()
        })
    })?;
    reply::read(status, &body).map_err(|failure| {
        error_of(
            failure,
            retry_after.as_deref(),
            address,
            subject,
            SystemTime::now(),
        )
    })
}

/// Read a failure answer (`outcome` has a status) to the call sent to `address`: its status, `Retry-After` and
/// body, as [`error_of`] sees them.
fn failure_of(outcome: HttpOutcome, address: &str, subject: &str) -> RegistryError {
    let status = outcome.status.unwrap_or_default();
    let retry_after = outcome.header("retry-after").map(str::to_string);
    // An over-long or broken failure body is read as none: the status alone decides.
    let answered = outcome.final_url.clone();
    let body = read(outcome, &answered)
        .map(|(_, body)| body)
        .unwrap_or_default();
    error_of(
        reply::failure(status, &body),
        retry_after.as_deref(),
        address,
        subject,
        SystemTime::now(),
    )
}

/// What a failure means to a client, the same for every call (ADR 0044): 400 `Refused` (the registry's code and
/// message, else `Unknown` and "registry answered 400 Bad Request"); 401 `Unauthorized` and 403 `Forbidden` (the
/// registry's message as guidance, else a default); a 404 with the protocol's `NOT_FOUND` `NotFound` naming
/// `subject`; 429 `RateLimited` (its `Retry-After` as `now` sees it); not a registry's answer `InvalidReply` naming
/// `subject`, its message `"{address}: {why}"` (R009); anything else `NetworkError` with the registry's message,
/// else "registry answered {status}". Publish reads 409 as `DuplicateVersion` before asking this.
fn error_of(
    failure: Failure,
    retry_after: Option<&str>,
    address: &str,
    subject: &str,
    now: SystemTime,
) -> RegistryError {
    let (status, message, code) = match failure {
        Failure::NotRegistry { why, .. } => {
            return RegistryError::InvalidReply {
                subject: subject.to_string(),
                message: format!("{address}: {why}"),
            };
        }
        Failure::Error { status, error } => (status, Some(error.message), error.code),
        Failure::Status { status } => (status, None, ErrorCode::Unknown),
    };
    let named = StatusCode::from_u16(status)
        .map(|s| s.to_string())
        .unwrap_or_else(|_| status.to_string());
    match status {
        400 => RegistryError::Refused {
            code,
            message: message.unwrap_or_else(|| format!("registry answered {named}")),
        },
        401 => RegistryError::Unauthorized {
            guidance: message.unwrap_or_else(|| "token expired or invalid".to_string()),
        },
        403 => RegistryError::Forbidden {
            guidance: message.unwrap_or_else(|| "insufficient permissions".to_string()),
        },
        404 => RegistryError::NotFound {
            specifier: subject.to_string(),
        },
        429 => RegistryError::RateLimited {
            retry_after_ms: parse_retry_after_ms(retry_after, now),
        },
        _ => RegistryError::NetworkError {
            message: message.unwrap_or_else(|| format!("registry answered {named}")),
        },
    }
}

/// Fallback delay when a 429 response carries no usable `Retry-After`.
const DEFAULT_RETRY_AFTER_MS: u64 = 5000;

/// Parse a `Retry-After` header value into a delay in milliseconds.
///
/// Per RFC 9110 the value is either delta-seconds or an HTTP-date. Falls back
/// to [`DEFAULT_RETRY_AFTER_MS`] when the header is absent or malformed. An
/// HTTP-date in the past yields `0`.
fn parse_retry_after_ms(header: Option<&str>, now: SystemTime) -> u64 {
    let Some(value) = header.map(str::trim) else {
        return DEFAULT_RETRY_AFTER_MS;
    };

    if let Ok(seconds) = value.parse::<u64>() {
        return seconds.saturating_mul(1000);
    }

    match httpdate::parse_http_date(value) {
        Ok(retry_at) => match retry_at.duration_since(now) {
            Ok(wait) => wait.as_millis() as u64,
            Err(_) => 0,
        },
        Err(_) => DEFAULT_RETRY_AFTER_MS,
    }
}

#[cfg(test)]
mod tests;
