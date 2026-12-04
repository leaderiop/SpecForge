//! What the commit fact reads past before a command: the reserved words, the assignments and the wrappers, each wrapper
//! with its option grammar. The grammar is the secret guard's own (`facts::table` and `facts::grammar`), so the commit
//! fact and the guard step over the same words.

use super::grammar::{RESERVED, assignment};
use super::table::{self, WRAPPERS, ZSH_MODIFIERS};

/// The options under which a wrapper runs no command and only tells of one: `command -v` and `-V` print how a name
/// resolves; sudo's `-l` lists whether it may run, `-e` edits the files it names (sudoedit), and `-v`, `-K`, `-V` and
/// `-h` run nothing. Short letters, then long options. sudo's `-k` with a command runs it.
const RUNS_NOTHING: [(&str, &str, &[&str]); 2] = [
    ("command", "vV", &[]),
    (
        "sudo",
        "levKVh",
        &[
            "--list",
            "--edit",
            "--validate",
            "--remove-timestamp",
            "--version",
            "--help",
        ],
    ),
];

/// What a command's words run, past what stands before the command.
#[derive(Debug, PartialEq)]
pub(super) enum Runs {
    /// The command word is `words[at]`.
    Command(usize),
    /// A shell runs the words from `at` on as its options and operands: `flock FILE -c CMD` runs `$SHELL -c CMD`.
    Shell(usize),
    /// The words env runs from a split string (`env -S 'git commit …'`): those it splits, then the words after it.
    Split(Vec<String>),
    /// No command: a wrapper that only tells of one (`command -v git`, `sudo -l git`), or nothing after the wrappers.
    Nothing,
}

/// Whether `word`, an option of the wrapper `name` (`w`), makes it run nothing: a listed long option, or a listed
/// letter in a cluster before the first letter that takes a value.
fn runs_nothing(name: &str, w: &table::Wrapper, word: &str) -> bool {
    let Some((_, letters, long)) = RUNS_NOTHING.iter().find(|(n, ..)| *n == name) else {
        return false;
    };
    if word.starts_with("--") {
        return long.contains(&word);
    }
    word.chars()
        .skip(1)
        .take_while(|c| !w.short.contains(*c))
        .any(|c| letters.contains(c))
}

/// What `words` run: past the reserved words, the assignments and the wrappers, each wrapper's options (as its row of
/// the guard's table reads them), its `--`, its operands and, for env, its assignments and lone `-`.
pub(super) fn runs(words: &[String]) -> Runs {
    let text = |at: usize| words.get(at).map(String::as_str);
    let mut at = 0;
    while text(at).is_some_and(|w| RESERVED.contains(&w)) {
        at += 1;
    }
    while text(at).is_some_and(|w| assignment(w).is_some()) {
        at += 1;
    }
    // zsh's modifiers are the shell's: after a wrapper that runs a program they are that program's name
    let mut program = false;
    while let Some(word) = text(at) {
        let name = word.rsplit('/').next().unwrap_or(word).to_lowercase();
        let Some((_, w)) = WRAPPERS.iter().find(|(n, _)| *n == name) else {
            break;
        };
        let modifier = ZSH_MODIFIERS.contains(&name.as_str());
        if program && modifier {
            break;
        }
        program |= !modifier;
        at += 1 + w.leading;
        let (mut ended, mut assigned, mut option) = (false, false, false);
        while let Some(word) = text(at) {
            if w.assigns && assignment(word).is_some() {
                assigned = true;
                at += 1;
            } else if w.assigns && !ended && !assigned && word == "-" {
                // env's lone `-` is its `-i`
                at += 1;
            } else if !ended && word == "--" {
                ended = true;
                at += 1;
            } else if !ended && word.len() > 1 && word.starts_with('-') {
                option = true;
                if runs_nothing(&name, w, word) {
                    return Runs::Nothing;
                }
                if let Some(attached) = w.split_value(word) {
                    let (string, rest) = match attached {
                        Some(string) => (string, at + 1),
                        None => (text(at + 1).unwrap_or_default(), at + 2),
                    };
                    let mut split = vec![name.clone()];
                    split
                        .extend(specforge_protocol_types::shell::words(string).unwrap_or_default());
                    split.extend(words.iter().skip(rest).cloned());
                    return Runs::Split(split);
                }
                at += w.width(word);
            } else {
                break;
            }
        }
        for _ in 0..w.operands {
            let numeric =
                text(at).is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()));
            if !w.numeric || numeric {
                at += 1;
            }
        }
        // `timeout 5 -- cmd`: some getopt builds still take `--` after DURATION
        if w.operands > 0 && text(at) == Some("--") {
            at += 1;
        }
        // `runcon CONTEXT cmd`: with no option, the first word is the context
        if name == "runcon" && !option {
            at += 1;
        }
        if name == "flock" && matches!(text(at), Some("-c" | "--command")) {
            return Runs::Shell(at);
        }
    }
    if at < words.len() {
        Runs::Command(at)
    } else {
        Runs::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs_of(line: &str) -> Runs {
        runs(&specforge_protocol_types::shell::words(line).unwrap())
    }

    /// The word a line runs, as `runs` finds it.
    fn word_of(line: &str) -> Option<String> {
        let words = specforge_protocol_types::shell::words(line).unwrap();
        match runs(&words) {
            Runs::Command(at) => Some(words[at].clone()),
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn each_wrapper_is_read_with_its_own_options() {
        for (line, word) in [
            ("chroot --userspec bob:bob / git commit", "git"),
            ("chroot --groups a,b / git commit", "git"),
            ("chroot -u bob / git commit", "git"),
            ("nice -n 5 /usr/bin/git commit", "/usr/bin/git"),
            ("then A+=1 git commit", "git"),
            ("! git commit", "git"),
            ("runcon ctx git commit", "git"),
            ("runcon -t t git commit", "git"),
            ("chrt 5 git commit", "git"),
            ("chrt -b git commit", "git"),
            ("setarch x86_64 -R git commit", "git"),
            ("bwrap --bind / / --dev /dev git commit", "git"),
            ("arch -arch x86_64 git commit", "git"),
            ("env - git commit", "git"),
            ("env -u X - A=1 git commit", "git"),
            ("noglob git commit", "git"),
            ("env noglob commit", "noglob"),
            ("sudo -k git commit", "git"),
            ("command git commit", "git"),
        ] {
            assert_eq!(word_of(line).as_deref(), Some(word), "{line}");
        }
    }

    #[test]
    fn flock_c_runs_a_shell_and_env_s_splits() {
        assert_eq!(runs_of("flock /tmp/l -c 'git commit'"), Runs::Shell(2));
        assert_eq!(runs_of("flock -w 5 /tmp/l --command x"), Runs::Shell(4));
        let split = |w: &[&str]| Runs::Split(w.iter().map(ToString::to_string).collect());
        assert_eq!(
            runs_of("env -S 'git commit' -m x"),
            split(&["env", "git", "commit", "-m", "x"])
        );
        assert_eq!(
            runs_of("env -S'-i git commit'"),
            split(&["env", "-i", "git", "commit"])
        );
    }

    #[test]
    fn a_wrapper_that_only_tells_of_a_command_runs_nothing() {
        for line in [
            "command -v git commit",
            "command -V git commit",
            "sudo -l git commit",
            "sudo -nl git commit",
            "sudo --list git commit",
            "sudo -e git commit",
            "sudo -v",
            "nice",
        ] {
            assert_eq!(runs_of(line), Runs::Nothing, "{line}");
        }
    }
}
