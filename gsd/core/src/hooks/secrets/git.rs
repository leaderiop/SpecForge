//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the git, container and copy readers of `findSecretRead`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! What git, a container runtime, `cp`/`mv` and a search command take that is only a name: a pathspec, an
//! `--env-file` value, a copy's target, a search pattern, jq program or exclusion value (#5884). And the settings
//! `git -c` and `--config-env` give, and the `ext::` remotes, judged by `git_config`.

use super::git_config;
use super::names::last_segment;
use super::programs;
use super::rereaders::{Judge, xargs_args};
use super::shell::Token;

const CONTAINER_RUNTIMES: [&str; 4] = ["docker", "docker-compose", "podman", "nerdctl"];
const COPY_NAME_ONLY_FLAGS: [&str; 8] = [
    "-f",
    "--force",
    "-i",
    "--interactive",
    "-n",
    "--no-clobber",
    "-v",
    "--verbose",
];
const GIT_GLOBAL_VALUE_OPTIONS: [&str; 8] = [
    "-C",
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--config-env",
    "--attr-source",
    "--shallow-file",
];
const GIT_GLOBAL_EQUALS_FORM_OPTIONS: [&str; 6] = [
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--config-env",
    "--attr-source",
    "--exec-path",
];
const GIT_GLOBAL_FLAGS: [&str; 13] = [
    "-p",
    "--paginate",
    "-P",
    "--no-pager",
    "--no-replace-objects",
    "--no-lazy-fetch",
    "--no-optional-locks",
    "--no-advice",
    "--bare",
    "--literal-pathspecs",
    "--glob-pathspecs",
    "--noglob-pathspecs",
    "--icase-pathspecs",
];
const CHECK_IGNORE_FLAGS: &[&str] = &[
    "-q",
    "--quiet",
    "-v",
    "--verbose",
    "--stdin",
    "-z",
    "-n",
    "--non-matching",
    "--no-index",
    "--index",
];
const LS_FILES_FLAGS: &[&str] = &[
    "-z",
    "-t",
    "-v",
    "-f",
    "-c",
    "--cached",
    "-d",
    "--deleted",
    "-m",
    "--modified",
    "-o",
    "--others",
    "-i",
    "--ignored",
    "-s",
    "--stage",
    "-k",
    "--killed",
    "-u",
    "--unmerged",
    "--directory",
    "--eol",
    "--no-empty-directory",
    "--resolve-undo",
    "--exclude-standard",
    "--full-name",
    "--recurse-submodules",
    "--error-unmatch",
    "--abbrev",
    "--debug",
    "--deduplicate",
    "--sparse",
];
const RM_FLAGS: &[&str] = &[
    "--cached",
    "-f",
    "--force",
    "-n",
    "--dry-run",
    "-q",
    "--quiet",
    "-r",
    "--ignore-unmatch",
    "--sparse",
];

/// A setting a git global option gives: `-c key=value`, or `--config-env key=VAR` (`from_env`).
struct Setting {
    text: String,
    from_env: bool,
}

/// `(sub, settings)`: the index of the git subcommand (none when an unknown option hides it) and every `-c` and
/// `--config-env` setting before it.
fn walk_git_globals(operands: &[&Token]) -> (Option<usize>, Vec<Setting>) {
    let mut configs = Vec::new();
    let mut k = 0;
    while k < operands.len() {
        let t = operands[k].text.as_str();
        if !t.starts_with('-') {
            return (Some(k), configs);
        }
        if GIT_GLOBAL_VALUE_OPTIONS.contains(&t) {
            if (t == "-c" || t == "--config-env") && k + 1 < operands.len() {
                configs.push(Setting {
                    text: operands[k + 1].text.clone(),
                    from_env: t != "-c",
                });
            }
            k += 2;
            continue;
        }
        if GIT_GLOBAL_FLAGS.contains(&t) {
            k += 1;
            continue;
        }
        if let Some((o, value)) = t.split_once('=')
            && t.starts_with("--")
            && GIT_GLOBAL_EQUALS_FORM_OPTIONS.contains(&o)
        {
            if o == "--config-env" {
                configs.push(Setting {
                    text: value.to_string(),
                    from_env: true,
                });
            }
            k += 1;
            continue;
        }
        let mut j = k + 1;
        while j + 1 < operands.len() {
            if operands[j].text == "-c" {
                j += 1;
                configs.push(Setting {
                    text: operands[j].text.clone(),
                    from_env: false,
                });
            }
            j += 1;
        }
        return (None, configs);
    }
    (None, configs)
}

/// The secret a git command's settings read (`git_config`), with `assigns` the variables the command sets, and an
/// `ext::` remote among its operands.
pub(super) fn scan_git_config(
    operands: &[&Token],
    assigns: &[&Token],
    depth: usize,
    judge: Judge,
) -> Option<String> {
    let settings = walk_git_globals(operands).1.into_iter().find_map(|s| {
        if s.from_env {
            return git_config::config_env_read(&s.text, assigns, depth, judge);
        }
        let (key, value) = s.text.split_once('=')?;
        git_config::setting_read(key, value, depth, judge)
    });
    settings.or_else(|| {
        operands
            .iter()
            .find_map(|o| git_config::ext_read(&o.text, depth, judge))
    })
}

fn is_listed_flag(text: &str, flags: &[&str]) -> bool {
    if text.starts_with("--") {
        return flags.contains(&text);
    }
    text.len() > 1
        && text[1..].chars().all(|c| c.is_ascii_alphabetic())
        && text.starts_with('-')
        && text[1..]
            .chars()
            .all(|c| flags.contains(&format!("-{c}").as_str()))
}

/// The indices of the operands that are only names: a container's `--env-file` value, a git pathspec, a copy's target,
/// a search command's pattern, program or exclusion value (also as xargs's sub-command).
pub(super) fn name_only(base: &str, operands: &[&Token]) -> Vec<usize> {
    if CONTAINER_RUNTIMES.contains(&base) {
        let mut out = Vec::new();
        let mut k = 0;
        while k < operands.len() {
            let t = &operands[k].text;
            if t == "--env-file" || t.starts_with("--env-file=") {
                out.push(k);
                if !t.contains('=') {
                    k += 1;
                    out.push(k);
                }
            }
            k += 1;
        }
        out
    } else if base == "git" {
        git_pathspecs(operands)
    } else if let Some(spec) = search_spec(base) {
        search_operands(spec, operands)
    } else if base == "xargs" {
        xargs_search_operands(operands)
    } else if let Some(program) = programs::program(base, operands) {
        program.names
    } else if base == "cp" || base == "mv" {
        let mut positional = Vec::new();
        let mut end_of_options = false;
        for (k, o) in operands.iter().enumerate() {
            let t = o.text.as_str();
            if end_of_options || !t.starts_with('-') || t == "-" {
                positional.push(k);
            } else if !positional.is_empty() {
                return Vec::new();
            } else if t == "--" {
                end_of_options = true;
            } else if !is_listed_flag(t, &COPY_NAME_ONLY_FLAGS) {
                return Vec::new();
            }
        }
        if positional.len() == 2 {
            vec![positional[1]]
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    }
}

fn git_pathspecs(operands: &[&Token]) -> Vec<usize> {
    let Some(sub) = walk_git_globals(operands).0 else {
        return Vec::new();
    };
    let (flags, requires): (&[&str], Option<&str>) = match operands[sub].text.as_str() {
        // `git grep`'s pattern, as grep's (its pathspecs and revisions stay reads)
        "grep" => {
            return search_operands(&GREP, &operands[sub + 1..])
                .into_iter()
                .map(|k| k + sub + 1)
                .collect();
        }
        "check-ignore" => (CHECK_IGNORE_FLAGS, None),
        "ls-files" => (LS_FILES_FLAGS, None),
        "rm" => (RM_FLAGS, Some("--cached")),
        _ => return Vec::new(),
    };
    let mut pathspecs = Vec::new();
    let mut required = requires.is_none();
    let mut end_of_options = false;
    for (k, o) in operands.iter().enumerate().skip(sub + 1) {
        let t = o.text.as_str();
        if end_of_options || !t.starts_with('-') || t == "-" {
            pathspecs.push(k);
        } else if t == "--" {
            end_of_options = true;
        } else if !is_listed_flag(t, flags) {
            return Vec::new();
        } else if Some(t) == requires {
            required = true;
        }
    }
    if required { pathspecs } else { Vec::new() }
}

/// A search command's option vocabulary (#5884; grep(1) GNU and BSD, rg(1), jq(1)): letters and names without a
/// value, with one, with one that is the pattern or program (`-e`, `-f`: a pattern file stays a read), with one that
/// is a name to skip, and the long options whose value is a name only when negated (`rg --glob '!.env'`). An option in
/// none of them withdraws the whole carve-out: an unknown option may take a value, and a value taken for the pattern
/// would exempt the real pattern or a file.
struct SearchSpec {
    no_short: &'static str,
    value_short: &'static str,
    pattern_short: &'static str,
    /// The pattern options whose value is the pattern itself (`-e`), a name; the other pattern options name a file.
    expr_short: &'static str,
    name_short: &'static str,
    no_long: &'static [&'static str],
    /// Each with the number of words it takes (`jq --arg NAME VALUE` takes two).
    value_long: &'static [(&'static str, usize)],
    optional_long: &'static [&'static str],
    pattern_long: &'static [&'static str],
    expr_long: &'static [&'static str],
    name_long: &'static [&'static str],
    negated_long: &'static [&'static str],
    /// grep's `-NUM` context count may sit in a short cluster.
    digits: bool,
}

const GREP: SearchSpec = SearchSpec {
    no_short: "EFGPiyvwxcLloqsbHhnTZzaIrRUuVOpS",
    // `-C` is not here: BSD grep takes an optional count, so `grep -C 3 .env` reads `.env` there
    value_short: "mABdD",
    pattern_short: "ef",
    expr_short: "e",
    name_short: "",
    no_long: &[
        "extended-regexp",
        "fixed-strings",
        "basic-regexp",
        "perl-regexp",
        "ignore-case",
        "no-ignore-case",
        "invert-match",
        "word-regexp",
        "line-regexp",
        "count",
        "files-without-match",
        "files-with-matches",
        "only-matching",
        "quiet",
        "silent",
        "no-messages",
        "byte-offset",
        "with-filename",
        "no-filename",
        "initial-tab",
        "null",
        "null-data",
        "text",
        "recursive",
        "dereference-recursive",
        "line-number",
        "line-buffered",
        "unix-byte-offsets",
        "no-group-separator",
        "help",
        "version",
        "binary",
        "mmap",
    ],
    // `--include` selects the files searched, so `--include=.env` reads `.env`: its value stays a read
    value_long: &[
        ("max-count", 1),
        ("after-context", 1),
        ("before-context", 1),
        ("devices", 1),
        ("directories", 1),
        ("binary-files", 1),
        ("label", 1),
        ("group-separator", 1),
        ("exclude-from", 1),
        ("include-dir", 1),
        ("include", 1),
    ],
    optional_long: &["color", "colour"],
    pattern_long: &["regexp", "file"],
    expr_long: &["regexp"],
    name_long: &["exclude", "exclude-dir"],
    negated_long: &[],
    digits: true,
};

const RG: SearchSpec = SearchSpec {
    no_short: "iSsnNlcowxvuUFHIPzabqp0.",
    value_short: "mABCjMrtTEd",
    pattern_short: "ef",
    expr_short: "e",
    // `-g` selects files unless its glob starts with `!`
    name_short: "g",
    no_long: &[
        "ignore-case",
        "case-sensitive",
        "smart-case",
        "line-number",
        "no-line-number",
        "files-with-matches",
        "files-without-match",
        "count",
        "only-matching",
        "word-regexp",
        "line-regexp",
        "invert-match",
        "fixed-strings",
        "hidden",
        "no-ignore",
        "unrestricted",
        "text",
        "binary",
        "multiline",
        "heading",
        "no-heading",
        "with-filename",
        "no-filename",
        "column",
        "json",
        "no-messages",
        "quiet",
        "stats",
        "vimgrep",
        "null",
        "follow",
        "pcre2",
        "pretty",
        "trim",
        "help",
        "version",
        "no-config",
    ],
    value_long: &[
        ("max-count", 1),
        ("after-context", 1),
        ("before-context", 1),
        ("context", 1),
        ("threads", 1),
        ("max-columns", 1),
        ("replace", 1),
        ("type", 1),
        ("type-not", 1),
        ("encoding", 1),
        ("max-depth", 1),
        ("sort", 1),
        ("sortr", 1),
        ("colors", 1),
        ("path-separator", 1),
        ("ignore-file", 1),
        ("pre", 1),
    ],
    optional_long: &["color"],
    pattern_long: &["regexp", "file"],
    expr_long: &["regexp"],
    name_long: &[],
    negated_long: &["glob", "iglob"],
    digits: false,
};

const JQ: SearchSpec = SearchSpec {
    no_short: "nrjascCMSeRhV",
    value_short: "L",
    pattern_short: "f",
    expr_short: "",
    name_short: "",
    no_long: &[
        "null-input",
        "raw-input",
        "slurp",
        "compact-output",
        "raw-output",
        "join-output",
        "ascii-output",
        "color-output",
        "monochrome-output",
        "sort-keys",
        "tab",
        "exit-status",
        "seq",
        "stream",
        "stream-errors",
        "unbuffered",
        "binary",
        "args",
        "jsonargs",
        "help",
        "version",
        "raw-output0",
    ],
    // `--slurpfile` and `--rawfile` read the file their second word names, which stays a read
    value_long: &[
        ("indent", 1),
        ("library-path", 1),
        ("arg", 2),
        ("argjson", 2),
        ("slurpfile", 2),
        ("rawfile", 2),
    ],
    optional_long: &[],
    pattern_long: &["from-file"],
    expr_long: &[],
    name_long: &[],
    negated_long: &[],
    digits: false,
};

fn search_spec(base: &str) -> Option<&'static SearchSpec> {
    match base {
        "grep" | "egrep" | "fgrep" => Some(&GREP),
        "rg" => Some(&RG),
        "jq" => Some(&JQ),
        _ => None,
    }
}

/// The operands of a search command that are its pattern or program (the first positional when no option supplied
/// one) or an exclusion value; none when an option is outside `spec` or runs off the end of the words.
fn search_operands(spec: &SearchSpec, operands: &[&Token]) -> Vec<usize> {
    let mut exempt = Vec::new();
    let mut pattern_supplied = false;
    let mut first_positional = None;
    let mut end_of_options = false;
    let mut k = 0;
    while k < operands.len() {
        let t = operands[k].text.as_str();
        if end_of_options || !t.starts_with('-') || t == "-" {
            first_positional.get_or_insert(k);
        } else if t == "--" {
            end_of_options = true;
        } else if let Some(long) = t.strip_prefix("--") {
            let (name, value) = long
                .split_once('=')
                .map_or((long, None), |(n, v)| (n, Some(v)));
            if spec.name_long.contains(&name) {
                exempt.push(k);
                if value.is_none() {
                    k += 1;
                    if k >= operands.len() {
                        return Vec::new();
                    }
                    exempt.push(k);
                }
            } else if spec.negated_long.contains(&name) {
                if let Some(v) = value {
                    if v.starts_with('!') {
                        exempt.push(k);
                    }
                } else {
                    k += 1;
                    if k >= operands.len() {
                        return Vec::new();
                    }
                    if operands[k].text.starts_with('!') {
                        exempt.push(k);
                    }
                }
            } else if spec.pattern_long.contains(&name) {
                pattern_supplied = true;
                k += usize::from(value.is_none());
                if spec.expr_long.contains(&name) {
                    exempt.push(k);
                }
            } else if let Some((_, words)) = spec.value_long.iter().find(|(o, _)| *o == name) {
                if value.is_none() {
                    k += words;
                }
            } else if !(spec.optional_long.contains(&name)
                || (value.is_none() && spec.no_long.contains(&name)))
            {
                return Vec::new();
            }
        } else {
            for (i, ch) in t.char_indices().skip(1) {
                if spec.no_short.contains(ch) || (spec.digits && ch.is_ascii_digit()) {
                    continue;
                }
                if !(spec.value_short.contains(ch)
                    || spec.pattern_short.contains(ch)
                    || spec.name_short.contains(ch))
                {
                    return Vec::new();
                }
                pattern_supplied |= spec.pattern_short.contains(ch);
                let rest = &t[i + ch.len_utf8()..];
                if spec.name_short.contains(ch) {
                    if !rest.is_empty() {
                        if rest.starts_with('!') {
                            exempt.push(k);
                        }
                    } else {
                        k += 1;
                        if k >= operands.len() {
                            return Vec::new();
                        }
                        if operands[k].text.starts_with('!') {
                            exempt.push(k);
                        }
                    }
                } else if rest.is_empty() {
                    k += 1;
                }
                if spec.expr_short.contains(ch) {
                    exempt.push(k);
                }
                break;
            }
        }
        // an option ran off the end of the words
        if k >= operands.len() {
            return Vec::new();
        }
        k += 1;
    }
    if !pattern_supplied && let Some(first) = first_positional {
        exempt.push(first);
    }
    exempt
}

/// The search carve-out of xargs's sub-command, at xargs's own operand indices. Only a search command: the words xargs
/// appends from its input follow the sub-command's own, so they never turn the pattern into a file, whereas
/// `xargs cp src .env` would make `.env` a source.
fn xargs_search_operands(operands: &[&Token]) -> Vec<usize> {
    let Some(sub) = xargs_args(operands).sub else {
        return Vec::new();
    };
    let Some(spec) = search_spec(&last_segment(&operands[sub].text).to_lowercase()) else {
        return Vec::new();
    };
    search_operands(spec, &operands[sub + 1..])
        .into_iter()
        .map(|k| k + sub + 1)
        .collect()
}
