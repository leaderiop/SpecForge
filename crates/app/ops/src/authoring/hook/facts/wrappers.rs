//! What the commit fact reads past before `git`: the command wrappers, each with its own options and operands.

/// A command that runs the command after its own words, and what those words are.
struct Wrapper {
    name: &'static str,
    /// The letters of its short options that take a value (`-n 5`, `-n5`).
    short: &'static str,
    /// Its long options that take a separate value word (`--adjustment 5`); `--opt=value` is one word.
    long: &'static [&'static str],
    /// Its long options that take none, so an exact one never reads as a longer valued one it prefixes (`--login`
    /// against `--login-class`).
    flags: &'static [&'static str],
    /// Its positional words after the options (timeout's DURATION, chroot's NEWROOT, flock's FILE).
    operands: usize,
}

const BARE: Wrapper = Wrapper {
    name: "",
    short: "",
    long: &[],
    flags: &[],
    operands: 0,
};

/// The wrappers and their options, as upstream v1.24.0's table has them (`hooks/gsd-secret-read-guard.js`, from the
/// man pages); the kernel cannot import the guest's, another workspace. env's `-S` value is skipped as a value.
const WRAPPERS: [Wrapper; 14] = [
    Wrapper {
        name: "sudo",
        short: "aCcDghpRrTtUu",
        long: &[
            "--auth-type",
            "--close-from",
            "--login-class",
            "--chdir",
            "--group",
            "--host",
            "--prompt",
            "--chroot",
            "--role",
            "--command-timeout",
            "--type",
            "--other-user",
            "--user",
        ],
        flags: &[
            "--askpass",
            "--background",
            "--bell",
            "--edit",
            "--help",
            "--list",
            "--login",
            "--non-interactive",
            "--preserve-env",
            "--preserve-groups",
            "--remove-timestamp",
            "--reset-timestamp",
            "--set-home",
            "--shell",
            "--stdin",
            "--validate",
            "--version",
        ],
        ..BARE
    },
    Wrapper {
        name: "doas",
        short: "aCu",
        ..BARE
    },
    Wrapper {
        name: "env",
        short: "uCSaP",
        long: &["--unset", "--chdir", "--split-string", "--argv0"],
        ..BARE
    },
    Wrapper {
        name: "nice",
        short: "n",
        long: &["--adjustment"],
        ..BARE
    },
    Wrapper {
        name: "nohup",
        ..BARE
    },
    Wrapper {
        name: "command",
        ..BARE
    },
    Wrapper {
        name: "time",
        short: "fo",
        long: &["--format", "--output"],
        ..BARE
    },
    Wrapper {
        name: "timeout",
        short: "sk",
        long: &["--signal", "--kill-after"],
        operands: 1,
        ..BARE
    },
    Wrapper {
        name: "stdbuf",
        short: "ioe",
        long: &["--input", "--output", "--error"],
        ..BARE
    },
    Wrapper {
        name: "setsid",
        ..BARE
    },
    Wrapper {
        name: "busybox",
        ..BARE
    },
    Wrapper {
        name: "chroot",
        operands: 1,
        ..BARE
    },
    Wrapper {
        name: "flock",
        short: "wE",
        long: &["--timeout", "--wait", "--conflict-exit-code"],
        operands: 1,
        ..BARE
    },
    Wrapper {
        name: "exec",
        short: "a",
        ..BARE
    },
];

impl Wrapper {
    /// How many words the option `word` takes: 2 when its value is the next word, else 1.
    fn option_width(&self, word: &str) -> usize {
        if word.starts_with("--") {
            // getopt_long takes an exact name over a longer one it prefixes, else any unambiguous prefix.
            let valued = !word.contains('=')
                && !self.flags.contains(&word)
                && self.long.iter().any(|long| long.starts_with(word));
            return if valued { 2 } else { 1 };
        }
        for (at, letter) in word.char_indices().skip(1) {
            if self.short.contains(letter) {
                // `-n5` carries its value.
                return if at + letter.len_utf8() == word.len() {
                    2
                } else {
                    1
                };
            }
        }
        1
    }
}

/// `NAME=value` before a command.
fn assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The index of the command word in `words`: past the assignments and the wrappers, each with its own options, a
/// `--` ending them, and its operands.
pub(super) fn skip_wrappers(words: &[String]) -> usize {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if assignment(word) {
            at += 1;
            continue;
        }
        let name = word.rsplit('/').next().unwrap_or(word).to_ascii_lowercase();
        let Some(wrapper) = WRAPPERS.iter().find(|w| w.name == name) else {
            break;
        };
        at += 1;
        while let Some(word) = words.get(at) {
            if word == "--" {
                at += 1;
                break;
            } else if assignment(word) {
                at += 1;
            } else if word.len() > 1 && word.starts_with('-') {
                at += wrapper.option_width(word);
            } else {
                break;
            }
        }
        at += wrapper.operands;
        // `timeout 5 -- cmd`: some getopt builds still take `--` after DURATION.
        if wrapper.operands > 0 && words.get(at).is_some_and(|w| w == "--") {
            at += 1;
        }
    }
    at.min(words.len())
}
