//! What each kind of scope means to the host (ADR 0335 D2): the port it is on, what the project's ceiling leaves of
//! it, whether a stored one covers another, its line for a person and the requests it admits. A new scope is one
//! [`ScopeRules`] and one arm of [`rules`], the one dispatch over `PortScope` these answers go through.

use specforge_package::Sha256;
use specforge_protocol_types::{
    ARGV_PLACEHOLDERS, EffectRequest, FsAccess, FsOp, FsScope, GitScope, Hosts, HttpMethod,
    HttpScope, Operation, PortScope, ProcessScope,
};
use url::Url;

use crate::CollectorRun;
use crate::ceiling::{DEFAULT_ROOTS, EffectsCeiling, Narrow, Removed, host_covers};
use crate::collected::{config_files, run_lines};
use crate::gate::Port;

/// Whether a capability on `scope` for `call_kinds` posts queries (ADR 0338 D12): an http one whose only call kind is
/// `check_values`, whose hosts it lists and whose methods include POST. Its POST reads, as a GET does: a person approves
/// it as a query, and a fresh record of it answers again (ADR 0335 D4).
pub fn posts_queries(scope: &PortScope, call_kinds: &[Operation]) -> bool {
    matches!(scope, PortScope::Http(http)
        if call_kinds == [Operation::CheckValues]
            && matches!(http.hosts, Hosts::List(_))
            && http.methods.contains(&HttpMethod::Post))
}

/// `http`'s line for a person, its POST read `POST (query)` when it `queries` ([`posts_queries`]).
pub fn http_line(http: &HttpScope, queries: bool) -> String {
    let hosts = match &http.hosts {
        Hosts::List(hosts) => words(hosts, ","),
        Hosts::FromValues => "the hosts the project's values name".to_string(),
    };
    let methods = if http.methods.is_empty() {
        "any method".to_string()
    } else {
        http.methods
            .iter()
            .map(|m| match m {
                HttpMethod::Post if queries => "POST (query)",
                m => m.as_str(),
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let schemes = if http.schemes.is_empty() {
        "http,https".to_string()
    } else {
        words(&http.schemes, ",")
    };
    format!("http {methods} {schemes} {hosts}")
}

/// What one kind of scope means.
pub trait ScopeRules {
    /// The port it is on.
    fn port(&self) -> Port;
    /// What `ceiling` leaves of it, noting in `removed` what went; `None`: nothing is left.
    fn narrowed(&self, ceiling: &EffectsCeiling, removed: &mut Vec<Removed>) -> Option<PortScope>;
    /// Whether it, stored, allows everything `current` does.
    fn covers(&self, current: &PortScope) -> bool;
    /// One line for a person: `http GET,HEAD https *.example.com`, `process cargo test`; a process one with the files of
    /// the collectors that run it, `runs`.
    fn summary(&self, runs: &[CollectorRun]) -> String;
    /// Whether it admits `request`. Under the user's grant an fs scope with no roots reaches any root and a process
    /// scope with no argv runs any command.
    fn admits(&self, request: &EffectRequest, user: bool) -> bool;
}

/// `scope`'s rules.
pub fn rules(scope: &PortScope) -> &dyn ScopeRules {
    match scope {
        PortScope::Http(http) => http,
        PortScope::Fs(fs) => fs,
        PortScope::Process(process) => process,
        PortScope::Git(git) => git,
    }
}

impl ScopeRules for HttpScope {
    fn port(&self) -> Port {
        Port::Http
    }

    fn narrowed(&self, ceiling: &EffectsCeiling, removed: &mut Vec<Removed>) -> Option<PortScope> {
        let ceiling = match &ceiling.http {
            Narrow::Open => return Some(PortScope::Http(self.clone())),
            Narrow::Off => return off("http", removed),
            Narrow::Only(ceiling) => ceiling,
        };
        let mut http = self.clone();
        let mut left = true;
        if let Some(hosts) = &ceiling.hosts {
            let kept = match &http.hosts {
                Hosts::FromValues => hosts.clone(),
                Hosts::List(declared) => meet_hosts(declared, hosts),
            };
            if http.hosts != Hosts::List(kept.clone()) {
                removed.push(Removed {
                    key: "effects.http.hosts".into(),
                    what: format!("hosts other than {}", or_none(&kept)),
                });
            }
            left &= !kept.is_empty();
            http.hosts = Hosts::List(kept);
        }
        if let Some(schemes) = &ceiling.schemes {
            left &= meet(
                &mut http.schemes,
                schemes,
                "effects.http.schemes",
                "schemes",
                removed,
            );
        }
        if let Some(methods) = &ceiling.methods {
            left &= meet(
                &mut http.methods,
                methods,
                "effects.http.methods",
                "methods",
                removed,
            );
        }
        left.then_some(PortScope::Http(http))
    }

    fn covers(&self, current: &PortScope) -> bool {
        let PortScope::Http(current) = current else {
            return false;
        };
        let hosts = match (&self.hosts, &current.hosts) {
            (Hosts::FromValues, _) => true,
            (Hosts::List(_), Hosts::FromValues) => false,
            (Hosts::List(s), Hosts::List(c)) => {
                c.iter().all(|c| s.iter().any(|s| host_covers(s, c)))
            }
        };
        hosts
            && subset(&self.schemes, &current.schemes)
            && subset(&self.methods, &current.methods)
            && self.secret_header == current.secret_header
    }

    fn summary(&self, _runs: &[CollectorRun]) -> String {
        http_line(self, false)
    }

    fn admits(&self, request: &EffectRequest, _user: bool) -> bool {
        // A name's addresses and a handshake are asked of a host the scope lists; a handshake is `https`'s.
        let reached = |host: &str| match &self.hosts {
            Hosts::FromValues => !host.is_empty(),
            Hosts::List(hosts) => hosts.iter().any(|h| host_covers(h, host)),
        };
        let request = match request {
            EffectRequest::Http(request) => request,
            EffectRequest::Resolve(asked) => return reached(&asked.host),
            EffectRequest::Tls(asked) => {
                let https = self.schemes.is_empty()
                    || self.schemes.iter().any(|s| s.eq_ignore_ascii_case("https"));
                return https && reached(&asked.host);
            }
            EffectRequest::Process(_) | EffectRequest::Fs(_) => return false,
        };
        // The parser the adapter requests with (WHATWG): what is judged is what is sent.
        let Ok(url) = Url::parse(&request.url) else {
            return false;
        };
        let host = url.host_str().unwrap_or_default();
        let schemes_ok = if self.schemes.is_empty() {
            matches!(url.scheme(), "http" | "https")
        } else {
            self.schemes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(url.scheme()))
        };
        let method_ok = self.methods.is_empty()
            || self
                .methods
                .iter()
                .any(|m| m.as_str().eq_ignore_ascii_case(&request.method));
        schemes_ok && method_ok && reached(host)
    }
}

impl ScopeRules for FsScope {
    fn port(&self) -> Port {
        Port::Fs
    }

    fn narrowed(&self, ceiling: &EffectsCeiling, removed: &mut Vec<Removed>) -> Option<PortScope> {
        let ceiling = match &ceiling.fs {
            Narrow::Open => return Some(PortScope::Fs(self.clone())),
            Narrow::Off => return off("fs", removed),
            Narrow::Only(ceiling) => ceiling,
        };
        let mut fs = self.clone();
        let mut left = true;
        if let Some(roots) = &ceiling.roots {
            if fs.roots.is_empty() {
                fs.roots = DEFAULT_ROOTS.map(String::from).to_vec();
            }
            left &= meet(&mut fs.roots, roots, "effects.fs.roots", "roots", removed);
        }
        if let Some(ops) = &ceiling.ops {
            left &= meet(&mut fs.ops, ops, "effects.fs.ops", "ops", removed);
        }
        left.then_some(PortScope::Fs(fs))
    }

    fn covers(&self, current: &PortScope) -> bool {
        let PortScope::Fs(current) = current else {
            return false;
        };
        let roots = |roots: &[String]| {
            if roots.is_empty() {
                DEFAULT_ROOTS.map(String::from).to_vec()
            } else {
                roots.to_vec()
            }
        };
        subset(&roots(&self.roots), &roots(&current.roots)) && subset(&self.ops, &current.ops)
    }

    fn summary(&self, _runs: &[CollectorRun]) -> String {
        format!(
            "fs {} in {}",
            lowercase_list(&self.ops),
            if self.roots.is_empty() {
                "spec,project".to_string()
            } else {
                words(&self.roots, ",")
            }
        )
    }

    fn admits(&self, request: &EffectRequest, user: bool) -> bool {
        let EffectRequest::Fs(request) = request else {
            return false;
        };
        let root_ok = if self.roots.is_empty() {
            user || DEFAULT_ROOTS.contains(&request.root.as_str())
        } else {
            self.roots.contains(&request.root)
        };
        let op = match request.op {
            FsOp::Stat => FsAccess::Stat,
            FsOp::Read { .. } | FsOp::Digest => FsAccess::Read,
            FsOp::Walk { .. } => FsAccess::Walk,
        };
        root_ok && self.ops.contains(&op)
    }
}

impl ScopeRules for ProcessScope {
    fn port(&self) -> Port {
        Port::Process
    }

    fn narrowed(&self, ceiling: &EffectsCeiling, removed: &mut Vec<Removed>) -> Option<PortScope> {
        match ceiling.process {
            Narrow::Off => off("process", removed),
            // A process is all or nothing: `Only` is never written.
            Narrow::Open | Narrow::Only(()) => Some(PortScope::Process(self.clone())),
        }
    }

    fn covers(&self, current: &PortScope) -> bool {
        matches!(current, PortScope::Process(current) if self == current)
    }

    fn summary(&self, runs: &[CollectorRun]) -> String {
        let mut parts = vec![format!("process {}", argv_line(&self.argv))];
        parts.extend(given(self, runs));
        if let (Some(config), Some(files)) = (&self.config, config_files(self, runs)) {
            let digest = Sha256::of(config.template.as_bytes()).to_string();
            parts.push(format!("writes {files} (sha256:{})", &digest[..12]));
        }
        parts.join(", ")
    }

    fn admits(&self, request: &EffectRequest, user: bool) -> bool {
        let EffectRequest::Process(request) = request else {
            return false;
        };
        // A placeholder is the host's to fill with its own paths (ADR 0348 D3), and a filter is the host's to append
        // with a caller's text: no request fills either, so a capability whose argv names a placeholder, or that
        // declares a filter, admits none; the host's own run is `Grant::permits_command`.
        !host_run_only(self) && ((user && self.argv.is_empty()) || self.argv == request.argv)
    }
}

/// Whether `scope` admits no request, so only the host runs its command (a collector's): its argv names a placeholder
/// or it declares a filter.
fn host_run_only(scope: &ProcessScope) -> bool {
    templated(&scope.argv) || !scope.filter.is_empty()
}

impl ScopeRules for GitScope {
    fn port(&self) -> Port {
        Port::Git
    }

    fn narrowed(&self, ceiling: &EffectsCeiling, removed: &mut Vec<Removed>) -> Option<PortScope> {
        let ceiling = match &ceiling.git {
            Narrow::Open => return Some(PortScope::Git(self.clone())),
            Narrow::Off => return off("git", removed),
            Narrow::Only(ceiling) => ceiling,
        };
        let mut git = self.clone();
        let left = match &ceiling.ops {
            Some(ops) => meet(&mut git.ops, ops, "effects.git.ops", "ops", removed),
            None => true,
        };
        left.then_some(PortScope::Git(git))
    }

    fn covers(&self, current: &PortScope) -> bool {
        matches!(current, PortScope::Git(current) if subset(&self.ops, &current.ops))
    }

    fn summary(&self, _runs: &[CollectorRun]) -> String {
        format!("git {}", lowercase_list(&self.ops))
    }

    // `EffectRequest` has no git request.
    fn admits(&self, _request: &EffectRequest, _user: bool) -> bool {
        false
    }
}

/// Whether a stored list allows everything `current` does: empty means any.
fn subset<T: PartialEq>(stored: &[T], current: &[T]) -> bool {
    stored.is_empty() || (!current.is_empty() && current.iter().all(|c| stored.contains(c)))
}

fn lowercase_list<T: serde::Serialize>(items: &[T]) -> String {
    if items.is_empty() {
        return "no op".to_string();
    }
    names(items).join(",")
}

/// What `scope`'s command is given beside its argv and its config file, as a person approves it, one line each: its
/// environment by who runs it, the arguments a caller's filter adds, and the files the collectors of `runs` name.
pub fn given(scope: &ProcessScope, runs: &[CollectorRun]) -> Vec<String> {
    let mut lines = environment(scope, !runs.is_empty());
    if !scope.filter.is_empty() {
        lines.push(format!("takes a filter as {}", argv_line(&scope.filter)));
    }
    lines.extend(run_lines(scope, runs));
    lines
}

/// Who runs `scope`'s command and the environment its program gets of each (D-36(2)): the host, when a collector names
/// it (`collected`), in the caller's environment; the extension's own request, when one is admitted, with what any
/// program needs and what the capability declares, on the input the request holds. No run passes a credential (the process
/// runner's credential filter).
fn environment(scope: &ProcessScope, collected: bool) -> Vec<String> {
    let env = words(&scope.env, ",");
    let mut lines = Vec::new();
    if collected {
        let reads = match scope.env.is_empty() {
            true => String::new(),
            false => format!(" (reads {env})"),
        };
        lines.push(format!(
            "runs in the caller's environment less credentials{reads}"
        ));
    }
    if !host_run_only(scope) {
        let sets = match scope.env.is_empty() {
            true => String::new(),
            false => format!(" and {env}, which it may set"),
        };
        lines.push(format!(
            "the extension may run it itself, on input it writes, with what any program needs of the \
             environment{sets}, never a credential"
        ));
    } else if !collected {
        lines.push("nothing runs it: no collector names it".to_string());
    }
    lines
}

/// `argv` in every line that shows a command (D-35(5)): the question a person answers, `grants`, W170, `running`, a
/// refusal. Each argument is one [`word`], so where it ends is read, and what is read back is what runs.
pub fn argv_line(argv: &[String]) -> String {
    words(argv, " ")
}

/// A config file's `template` as the question shows it (D-35(5)): each of its lines on one, indented, a backslash
/// doubled and what [`word`] escapes escaped, so a typed `\n` or a carriage return is never a line's end; its last line
/// says so when no line break ends it.
pub fn template_lines(template: &str) -> String {
    let (text, unended) = match template.strip_suffix('\n') {
        Some(text) => (text, ""),
        None => (template, "  (no line break ends the last line)\n"),
    };
    let mut lines: String = text
        .split('\n')
        .map(|line| {
            let quoted = format!("{line:?}");
            format!("  {}\n", quoted[1..quoted.len() - 1].replace("\\\"", "\""))
        })
        .collect();
    lines.push_str(unended);
    lines
}

/// Each of `items` as one [`word`], joined by `by`.
fn words(items: &[String], by: &str) -> String {
    let words: Vec<String> = items.iter().map(|item| word(item)).collect();
    words.join(by)
}

/// `text` as one word of a line a person approves: bare when it holds only letters, digits and `@%+=:,./_-{}*`, else
/// in double quotes as Rust writes a string (a quote and a backslash behind a backslash, a line break `\n`, a control,
/// an invisible or a bidirectional character its code), so two texts never read alike.
pub fn word(text: &str) -> String {
    let bare = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@%+=:,./_-{}*".contains(c));
    if bare {
        text.to_string()
    } else {
        format!("{text:?}")
    }
}

/// Whether `argv` names a placeholder the host fills (`{report}`, `{config}`): a command only the host runs.
fn templated(argv: &[String]) -> bool {
    argv.iter().any(|arg| {
        ARGV_PLACEHOLDERS
            .iter()
            .any(|placeholder| arg.contains(placeholder))
    })
}

fn off(port: &str, removed: &mut Vec<Removed>) -> Option<PortScope> {
    removed.push(Removed {
        key: format!("effects.{port}"),
        what: format!("the {port} port is off"),
    });
    None
}

/// Keep of `declared` what `ceiling` lists (all of `ceiling` when `declared` is empty, which means any); note what
/// went. False when nothing is left.
fn meet<T: Clone + PartialEq + serde::Serialize>(
    declared: &mut Vec<T>,
    ceiling: &[T],
    key: &str,
    what: &str,
    removed: &mut Vec<Removed>,
) -> bool {
    let kept: Vec<T> = if declared.is_empty() {
        ceiling.to_vec()
    } else {
        declared
            .iter()
            .filter(|d| ceiling.contains(d))
            .cloned()
            .collect()
    };
    if kept != *declared {
        let gone: Vec<String> = if declared.is_empty() {
            vec![format!("{what} other than {}", or_none(&names(&kept)))]
        } else {
            names(
                &declared
                    .iter()
                    .filter(|d| !kept.contains(d))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        };
        removed.push(Removed {
            key: key.to_string(),
            what: gone.join(", "),
        });
    }
    *declared = kept;
    !declared.is_empty()
}

/// Each item by its name, lowercased: an op as its JSON names it, a string itself (raw: the message that quotes it is
/// shown through the display door).
fn names<T: serde::Serialize>(items: &[T]) -> Vec<String> {
    items
        .iter()
        .map(|item| match serde_json::to_value(item) {
            Ok(serde_json::Value::String(name)) => name.to_lowercase(),
            _ => String::new(),
        })
        .collect()
}

fn or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(", ")
    }
}

/// The host patterns both `declared` and `ceiling` allow: a declared pattern a ceiling one covers, or a ceiling
/// pattern a declared one covers.
fn meet_hosts(declared: &[String], ceiling: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for d in declared {
        for c in ceiling {
            let both = if host_covers(c, d) {
                Some(d)
            } else if host_covers(d, c) {
                Some(c)
            } else {
                None
            };
            if let Some(host) = both.filter(|h| !kept.contains(h)) {
                kept.push(host.clone());
            }
        }
    }
    kept
}

#[cfg(test)]
mod tests;
