//! Where each call goes (ADR 0044 as amended by ADR 0075). A user names a registry by its root
//! (`https://registry.example`); every call goes to the root, then the protocol's version prefix (`/v1`), then the
//! call's path. A client sends a call to [`RegistryRoot::address`]; the server mounts [`Endpoint::route`]; both fill
//! the one template per endpoint.

use std::fmt;

use specforge_package::{PackageName, Version};

use crate::SearchQuery;

/// The protocol version every call is served under, after a registry's root. Only this module spells it.
const PREFIX: &str = "/v1";

/// What a registry serves outside the prefix: a liveness probe. No client call goes there.
pub const HEALTH: &str = "/health";

/// One route of the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Endpoint {
    Package,
    Version,
    Download,
    Search,
    AuthVerify,
    AdminTokens,
    AdminToken,
}

impl Endpoint {
    /// The server's route pattern in axum's syntax: the prefix, then the path, with `{name}`, `{version}` and
    /// `{prefix}` where a call puts its values. `Endpoint::Version.route()` is `/v1/packages/{name}/{version}`.
    pub fn route(self) -> String {
        format!("{PREFIX}{}", self.template())
    }

    /// The path after the prefix, with placeholders.
    fn template(self) -> &'static str {
        match self {
            Self::Package => "/packages/{name}",
            Self::Version => "/packages/{name}/{version}",
            Self::Download => "/packages/{name}/{version}/download",
            Self::Search => "/search",
            Self::AuthVerify => "/auth/verify",
            Self::AdminTokens => "/admin/tokens",
            Self::AdminToken => "/admin/tokens/{prefix}",
        }
    }
}

/// One call: its endpoint and the values that fill its route.
#[derive(Debug, Clone, Copy)]
pub enum Call<'a> {
    /// `GET` lists a package's versions ([`crate::VersionList`]).
    Package(&'a PackageName),
    /// `GET` one version's metadata, `PUT` publishes it, `DELETE` yanks it; the version as `Version` displays it,
    /// `+build` included.
    Version(&'a PackageName, &'a Version),
    /// One version's binary.
    Download(&'a PackageName, &'a Version),
    /// `GET` a search; its query string follows the path.
    Search(&'a SearchQuery),
    /// `POST` a token check.
    AuthVerify,
    /// `POST` issues a token, `GET` lists them (an admin token authenticates both).
    AdminTokens,
    /// `DELETE` revokes the token with this id (the 8 hex digits a listing shows).
    AdminToken(&'a str),
}

impl Call<'_> {
    /// The route this call goes to.
    pub fn endpoint(&self) -> Endpoint {
        match self {
            Self::Package(_) => Endpoint::Package,
            Self::Version(..) => Endpoint::Version,
            Self::Download(..) => Endpoint::Download,
            Self::Search(_) => Endpoint::Search,
            Self::AuthVerify => Endpoint::AuthVerify,
            Self::AdminTokens => Endpoint::AdminTokens,
            Self::AdminToken(_) => Endpoint::AdminToken,
        }
    }

    /// What follows a registry's root: the endpoint's route with this call's values (a package name as one segment,
    /// `PackageName::url_segment`), and a search's query string (`SearchQuery::to_query_string`).
    /// `/v1/packages/@acme%2Ftool/1.0.0`, `/v1/search?q=a%26b&limit=50`.
    pub fn path(&self) -> String {
        let route = self.endpoint().route();
        match self {
            Self::Package(name) => route.replace("{name}", &name.url_segment()),
            Self::Version(name, version) | Self::Download(name, version) => route
                .replace("{name}", &name.url_segment())
                .replace("{version}", &version.to_string()),
            Self::Search(query) => format!("{route}?{}", query.to_query_string()),
            Self::AuthVerify | Self::AdminTokens => route,
            Self::AdminToken(prefix) => route.replace("{prefix}", prefix),
        }
    }
}

/// The URL a `registries` entry names: where a registry is, without the protocol's version prefix
/// (`https://registry.example`, `https://example.com/registry`). An `http` or `https` URL with a host, no query, no
/// fragment, no user info and no control character, whose path does not end in `/v1`; held without a trailing `/`,
/// as the `url` crate writes it (what a request goes to, and what two roots are compared by) and as the user wrote it
/// (what a message names, [`RegistryRoot::written`]). It reads from JSON as the user's text and writes to JSON as the
/// `url` crate's.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RegistryRoot {
    /// The URL's serialization, without a trailing `/`.
    root: String,
    /// The text as the user wrote it, trimmed and without a trailing `/`.
    written: String,
}

impl PartialEq for RegistryRoot {
    /// Two roots are one when the `url` crate writes them alike, however each was written.
    fn eq(&self, other: &Self) -> bool {
        self.root == other.root
    }
}

impl Eq for RegistryRoot {}

impl std::hash::Hash for RegistryRoot {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.root.hash(state);
    }
}

impl RegistryRoot {
    /// `text` as a registry root, or why it is not one. A control character is refused before the URL is read: a URL
    /// reader drops a tab or a line feed and percent-encodes the rest, so the address asked would not be the text
    /// written.
    pub fn parse(text: &str) -> Result<Self, RootError> {
        let text = text.trim();
        if text.chars().any(char::is_control) {
            return Err(RootError::Control {
                text: text.to_string(),
            });
        }
        let url = url::Url::parse(text).map_err(|e| RootError::NotAUrl {
            text: text.to_string(),
            why: e.to_string(),
        })?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(RootError::NotHttp {
                text: text.to_string(),
            });
        }
        let extra = |part| RootError::Extra {
            text: text.to_string(),
            part,
        };
        if url.query().is_some() {
            return Err(extra("query"));
        }
        if url.fragment().is_some() {
            return Err(extra("fragment"));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(extra("user name or password"));
        }
        let root = url.as_str().trim_end_matches('/');
        let written = text.trim_end_matches('/');
        if url.path().trim_end_matches('/').ends_with(PREFIX) {
            return Err(RootError::EndsInPrefix {
                text: text.to_string(),
                root: meant(written, root),
            });
        }
        Ok(Self {
            root: root.to_string(),
            written: written.to_string(),
        })
    }

    /// The root as the `url` crate writes it, without a trailing `/`: what a request goes to and a credential is kept
    /// under. Never a message's text: a message names [`RegistryRoot::written`].
    pub fn as_str(&self) -> &str {
        &self.root
    }

    /// The root as the user wrote it (in `specforge.json`, in the credential store, on the command line), without a
    /// trailing `/`: what a message names, masked and escaped by the caller's door.
    pub fn written(&self) -> &str {
        &self.written
    }

    /// The URL `call` is sent to: the root, then [`Call::path`].
    pub fn address(&self, call: &Call<'_>) -> String {
        format!("{}{}", self.root, call.path())
    }

    /// [`RegistryRoot::address`] as a message names it: the root as the user wrote it, then [`Call::path`].
    pub fn written_address(&self, call: &Call<'_>) -> String {
        format!("{}{}", self.written, call.path())
    }

    /// Where a metadata answer's `wasm_url` downloads from, as the URL a request is sent to: an `http` or `https`
    /// URL (a CDN may serve the binary), or a path (`/v1/packages/…/download`, as the server answers) at this root,
    /// written as that URL's serialization (percent-encoded: no control or bidirectional character is kept, ADR
    /// 0245). Anything else, a network-path reference (`//host/x`) and other schemes (`file:`) included, is not the
    /// protocol's: `Err` says why, and a client refuses the answer (R009).
    pub fn download_address(&self, wasm_url: &str) -> Result<String, String> {
        let at_root = wasm_url.starts_with('/') && !wasm_url.starts_with("//");
        let text = if at_root {
            format!("{}{wasm_url}", self.root)
        } else {
            wasm_url.to_string()
        };
        match url::Url::parse(&text) {
            Ok(url)
                if matches!(url.scheme(), "http" | "https")
                    && url.username().is_empty()
                    && url.password().is_none() =>
            {
                Ok(url.into())
            }
            _ => Err(format!(
                "its wasm_url '{wasm_url}' is neither an http or https URL nor a path at the registry's root (a URL carries no credentials)"
            )),
        }
    }

    /// Whether `url` has this root's origin (scheme, host and port): the only place a request carries the
    /// registry's credential. A text that is no URL has no origin.
    pub fn same_origin(&self, url: &str) -> bool {
        match (url::Url::parse(url), url::Url::parse(&self.root)) {
            (Ok(a), Ok(b)) => {
                a.scheme() == b.scheme()
                    && a.host_str() == b.host_str()
                    && a.port_or_known_default() == b.port_or_known_default()
            }
            _ => false,
        }
    }
}

/// The root a user meant by a text whose path ends in the protocol's version prefix: the text as they wrote it
/// (`written`) without its trailing `/v1`s when that is tidy ([`tidy`]: the parser would not resolve any of its path)
/// and the parser takes it as a root, else the `url` crate's root (`root`) without them, which it always takes and
/// which is tidy (`…/x/v1/.`, `…/x/v1/%2e` and `…/x\v1` reach `/v1` only once normalized, so their written text holds
/// no `/v1` to cut; `…/x/v1/../v1` and `…/x/%2e%2e/v1` hold one, but the dot segment before it is resolved). Either
/// way E067's remedy is a root [`RegistryRoot::parse`] accepts, as the request will use it: following it clears the
/// error.
fn meant(written: &str, root: &str) -> String {
    let cut = |mut text: &str| {
        while let Some(without) = text.strip_suffix(PREFIX) {
            text = without.trim_end_matches('/');
        }
        text.to_string()
    };
    let as_written = cut(written);
    // The guard keeps the check one level deep: a text that is its own cut goes to the `url` crate's root.
    if as_written != written && tidy(&as_written) && RegistryRoot::parse(&as_written).is_ok() {
        as_written
    } else {
        cut(root)
    }
}

/// Whether the path of `text` (after its `scheme://` authority) holds nothing the parser resolves or rewrites: no
/// `\` and no dot segment, `.` or `..`, a dot written as `%2e` (any case) or as itself.
fn tidy(text: &str) -> bool {
    let path = text.split_once("://").map_or(text, |(_, rest)| rest);
    !path.contains('\\')
        && !path.split('/').skip(1).any(|segment| {
            matches!(
                segment.to_ascii_lowercase().replace("%2e", ".").as_str(),
                "." | ".."
            )
        })
}

/// The root as the `url` crate writes it ([`RegistryRoot::as_str`]). A message names [`RegistryRoot::written`]
/// through its door instead.
impl fmt::Display for RegistryRoot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.root)
    }
}

impl TryFrom<String> for RegistryRoot {
    type Error = RootError;

    fn try_from(text: String) -> Result<Self, RootError> {
        Self::parse(&text)
    }
}

impl From<RegistryRoot> for String {
    fn from(root: RegistryRoot) -> String {
        root.root
    }
}

impl std::str::FromStr for RegistryRoot {
    type Err = RootError;

    fn from_str(text: &str) -> Result<Self, RootError> {
        Self::parse(text)
    }
}

/// Why a text is not a registry root. Its `Display` is the sentence E067 quotes, naming the text as it was written
/// (raw: the caller masks and escapes it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootError {
    /// `'{text}' is not a URL ({why})`.
    NotAUrl { text: String, why: String },
    /// `'{text}' is not an http or https URL`.
    NotHttp { text: String },
    /// `'{text}' carries a {part}; a registry root has none` (`query`, `fragment`, `user name or password`).
    Extra { text: String, part: &'static str },
    /// `'{text}' ends in the registry protocol's version prefix /v1; name the registry's root: '{root}'`, `root` a
    /// root the parser takes: the text as written without its `/v1`s, or the `url` crate's root without them when
    /// only normalizing reached `/v1` (`meant`).
    EndsInPrefix { text: String, root: String },
    /// `'{text}' holds a control character; a registry root has none`.
    Control { text: String },
}

impl fmt::Display for RootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAUrl { text, why } => write!(f, "'{text}' is not a URL ({why})"),
            Self::NotHttp { text } => write!(f, "'{text}' is not an http or https URL"),
            Self::Extra { text, part } => {
                write!(f, "'{text}' carries a {part}; a registry root has none")
            }
            Self::EndsInPrefix { text, root } => write!(
                f,
                "'{text}' ends in the registry protocol's version prefix {PREFIX}; name the registry's root: '{root}'"
            ),
            Self::Control { text } => {
                write!(
                    f,
                    "'{text}' holds a control character; a registry root has none"
                )
            }
        }
    }
}

impl std::error::Error for RootError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(text: &str) -> RegistryRoot {
        RegistryRoot::parse(text).unwrap()
    }

    #[specforge_test_macros::test(requirement = "FEATURE-030")]
    fn a_registry_root_is_an_http_url_without_the_version_prefix() {
        for (text, expected) in [
            ("https://registry.example", "https://registry.example"),
            ("https://registry.example/", "https://registry.example"),
            ("HTTPS://Registry.Example:443/", "https://registry.example"),
            ("http://h:8080/registry/", "http://h:8080/registry"),
        ] {
            assert_eq!(root(text).as_str(), expected, "{text}");
        }
        for (text, expected) in [
            ("https://h/v1", "https://h"),
            ("https://h/v1/", "https://h"),
            ("https://h/api/v1", "https://h/api"),
        ] {
            let error = RegistryRoot::parse(text).unwrap_err();
            assert_eq!(
                error,
                RootError::EndsInPrefix {
                    text: text.to_string(),
                    root: expected.to_string()
                },
                "{text}"
            );
        }
        assert_eq!(
            RegistryRoot::parse("https://h/v1").unwrap_err().to_string(),
            "'https://h/v1' ends in the registry protocol's version prefix /v1; name the registry's root: 'https://h'"
        );
        for text in ["registry.example.com", "127.0.0.1:4873"] {
            assert!(
                matches!(RegistryRoot::parse(text), Err(RootError::NotAUrl { .. })),
                "{text}"
            );
        }
        for text in ["ftp://h", "memory://x", "localhost:4873"] {
            assert!(
                matches!(RegistryRoot::parse(text), Err(RootError::NotHttp { .. })),
                "{text}"
            );
        }
        for (text, part) in [
            ("https://h?x=1", "query"),
            ("https://h#x", "fragment"),
            ("https://u:p@h", "user name or password"),
        ] {
            assert_eq!(
                RegistryRoot::parse(text).unwrap_err(),
                RootError::Extra {
                    text: text.to_string(),
                    part
                },
                "{text}"
            );
        }

        let read: RegistryRoot = serde_json::from_str("\"https://h/\"").unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), "\"https://h\"");
        let refused = serde_json::from_str::<RegistryRoot>("\"https://h/v1\"").unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("'https://h/v1' ends in the registry protocol's version prefix /v1"),
            "{refused}"
        );
    }

    /// A root keeps the text the user wrote for every message (a key after a space or a wide letter is not
    /// percent-encoded there), is one root with every spelling the `url` crate writes alike, is stored as that
    /// spelling, and refuses a control character, which a URL reader would drop or rewrite.
    #[specforge_test_macros::test(requirement = "FEATURE-030")]
    fn a_root_is_named_as_written_and_compared_as_the_url_crate_writes_it() {
        const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
        for before in [" ", "é", "\u{202e}"] {
            let text = format!("HTTP://127.0.0.1:1/p{before}{KEY}/");
            let read = root(&text);
            assert_eq!(read.written(), format!("HTTP://127.0.0.1:1/p{before}{KEY}"));
            assert!(
                read.as_str().starts_with("http://127.0.0.1:1/p%"),
                "{read:?}"
            );
            assert_eq!(read, root(read.as_str()));
            assert_eq!(
                read.written_address(&Call::AuthVerify),
                format!("HTTP://127.0.0.1:1/p{before}{KEY}/v1/auth/verify")
            );
            assert_eq!(
                serde_json::to_value(&read).unwrap(),
                serde_json::json!(read.as_str())
            );
            let refused = RegistryRoot::parse(&format!("{text}v1")).unwrap_err();
            assert_eq!(
                refused,
                RootError::EndsInPrefix {
                    text: format!("{text}v1"),
                    root: format!("HTTP://127.0.0.1:1/p{before}{KEY}")
                }
            );
        }
        for control in ["\n", "\t", "\r", "\u{1b}", "\u{7f}", "\u{9b}"] {
            let text = format!("http://127.0.0.1:1/p{control}{KEY}");
            assert_eq!(
                RegistryRoot::parse(&text).unwrap_err(),
                RootError::Control { text: text.clone() },
                "{control:?}"
            );
            assert!(
                RegistryRoot::parse(&text)
                    .unwrap_err()
                    .to_string()
                    .ends_with("holds a control character; a registry root has none"),
                "{control:?}"
            );
        }
        // Around it, whitespace is not the root's: it is trimmed, as before.
        assert_eq!(root(" https://h/x\n").written(), "https://h/x");
    }

    /// E067's remedy is a root the parser takes: the text as written without its `/v1`s when that is one, else the
    /// `url` crate's root without them, for a path that reaches `/v1` only once normalized (a dot segment, an
    /// escaped dot, a backslash). Following the remedy clears the error.
    #[specforge_test_macros::test(requirement = "FEATURE-030")]
    fn e067_s_remedy_is_a_root_the_parser_takes() {
        for (text, remedy) in [
            ("http://127.0.0.1:1/x/v1", "http://127.0.0.1:1/x"),
            ("HTTP://127.0.0.1:1/x/v1/", "HTTP://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x//v1", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/v1/v1", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/v1/.", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/v1/%2e", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/v1/%2E/", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x\\v1", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/v1/y/..", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/v1/./v1", "http://127.0.0.1:1/x"),
            ("HTTP://127.0.0.1:1/p q/v1/.", "http://127.0.0.1:1/p%20q"),
            ("http://127.0.0.1:1/v1/.", "http://127.0.0.1:1"),
            // A dot segment written before the last `/v1`: the parser resolves it, so the remedy is the tidied root.
            ("http://127.0.0.1:1/x/v1/../v1", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/%2e%2e/v1", "http://127.0.0.1:1"),
            ("http://127.0.0.1:1/x/v1/%2e%2e/v1", "http://127.0.0.1:1/x"),
            ("http://127.0.0.1:1/x/./y/v1", "http://127.0.0.1:1/x/y"),
            ("http://127.0.0.1:1/x/%2E./v1", "http://127.0.0.1:1"),
        ] {
            let Err(RootError::EndsInPrefix { root: named, .. }) = RegistryRoot::parse(text) else {
                panic!("{text}: not refused for its /v1");
            };
            assert_eq!(named, remedy, "{text}");
            let followed = RegistryRoot::parse(&named);
            assert!(
                followed.is_ok(),
                "{text}: the remedy {named:?} is refused: {followed:?}"
            );
        }
    }

    /// The route of `call` with its placeholders filled the way a client fills them, the query string left off.
    fn filled(call: &Call<'_>, name: &PackageName, version: &Version) -> String {
        let route = call.endpoint().route();
        match call.endpoint() {
            Endpoint::Package => route.replace("{name}", &name.url_segment()),
            Endpoint::Version | Endpoint::Download => route
                .replace("{name}", &name.url_segment())
                .replace("{version}", &version.to_string()),
            Endpoint::Search | Endpoint::AuthVerify | Endpoint::AdminTokens => route,
            Endpoint::AdminToken => route.replace("{prefix}", "abcd1234"),
        }
    }

    #[specforge_test_macros::test(requirement = "FEATURE-030")]
    fn every_call_goes_where_its_route_is_mounted() {
        let name = PackageName::parse("@acme/tool").unwrap();
        let version = Version::parse("1.0.0").unwrap();
        let query = SearchQuery::new("tool");
        let calls = [
            Call::Package(&name),
            Call::Version(&name, &version),
            Call::Download(&name, &version),
            Call::Search(&query),
            Call::AuthVerify,
            Call::AdminTokens,
            Call::AdminToken("abcd1234"),
        ];
        // A new endpoint does not compile without a case here.
        for call in calls {
            match call.endpoint() {
                Endpoint::Package
                | Endpoint::Version
                | Endpoint::Download
                | Endpoint::Search
                | Endpoint::AuthVerify
                | Endpoint::AdminTokens
                | Endpoint::AdminToken => {}
            }
            let path = call.path();
            let path = path.split('?').next().unwrap();
            assert_eq!(path, filled(&call, &name, &version), "{call:?}");
        }

        let tool = PackageName::parse("@acme/tool").unwrap();
        assert_eq!(
            Call::Download(&tool, &version).path(),
            "/v1/packages/@acme%2Ftool/1.0.0/download"
        );
        assert_eq!(
            Call::Version(&tool, &Version::parse("2.0.0+build.1").unwrap()).path(),
            "/v1/packages/@acme%2Ftool/2.0.0+build.1"
        );
        assert_eq!(
            Call::Search(&SearchQuery::new("a&b")).path(),
            "/v1/search?q=a%26b&limit=50"
        );
        assert_eq!(
            Call::AdminToken("abcd1234").path(),
            "/v1/admin/tokens/abcd1234"
        );
        assert_eq!(
            root("http://h/registry").address(&Call::Package(&tool)),
            "http://h/registry/v1/packages/@acme%2Ftool"
        );
    }

    #[specforge_test_macros::test(requirement = "FEATURE-030")]
    fn a_download_address_is_absolute_or_a_path_at_the_root() {
        let root = root("https://h/registry");
        assert_eq!(
            root.download_address("/v1/packages/x/download").unwrap(),
            "https://h/registry/v1/packages/x/download"
        );
        assert_eq!(
            root.download_address("https://cdn.example/x").unwrap(),
            "https://cdn.example/x"
        );
        for wasm_url in [
            "download",
            "//cdn/x",
            "file:///etc/passwd",
            "ftp://h/x",
            "",
            "https://u:p@cdn/x",
        ] {
            let why = root.download_address(wasm_url).unwrap_err();
            assert!(
                why.contains("is neither an http or https URL nor a path at the registry's root"),
                "{wasm_url}: {why}"
            );
        }
    }

    #[specforge_test_macros::test(requirement = "FEATURE-030")]
    fn a_download_address_is_its_urls_serialization() {
        let root = root("https://h/registry");
        for (wasm_url, expected) in [
            (
                "https://cdn.example/dl/\u{1b}]0;T\u{7}\u{1b}[2J",
                "https://cdn.example/dl/%1B]0;T%07%1B[2J",
            ),
            ("/dl/\u{1b}[31mRED", "https://h/registry/dl/%1B[31mRED"),
            (
                "https://cdn.example/abc\u{202e}exe",
                "https://cdn.example/abc%E2%80%AEexe",
            ),
            ("HTTPS://CDN.Example:443/x", "https://cdn.example/x"),
        ] {
            assert_eq!(
                root.download_address(wasm_url).unwrap(),
                expected,
                "{wasm_url:?}"
            );
        }
    }

    #[specforge_test_macros::test(requirement = "FEATURE-110")]
    fn a_download_elsewhere_carries_no_credential() {
        let root = root("http://a:1");
        assert!(root.same_origin("http://a:1/v1/packages/x/download"));
        assert!(!root.same_origin("http://b:1/v1/packages/x/download"));
        assert!(!root.same_origin("https://a:1/v1/packages/x/download"));
        assert!(!root.same_origin("http://a:2/v1/packages/x/download"));
        assert!(!root.same_origin("not a url"));
    }
}
