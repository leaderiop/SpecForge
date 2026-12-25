//! Which programs are shells: a word of a command after one is code, not a name.

/// The programs that run a script from an option, a file or their input, `su` and `runuser` for `su [user] -c 'cmd'`.
/// The secret guard's own list (`@gsd/core`'s `secrets/grammar.rs`) is held to it by a test.
pub(crate) const SHELLS: [&str; 11] = [
    "bash", "sh", "zsh", "dash", "ksh", "su", "runuser", "ash", "fish", "csh", "tcsh",
];

/// The program `word` names, as upstream compares it: its last path segment, lowercased (`/usr/bin/git`, `GIT`).
pub(crate) fn program(word: &str) -> String {
    word.rsplit('/').next().unwrap_or_default().to_lowercase()
}

/// Whether `word` names a shell.
pub(crate) fn is_shell(word: &str) -> bool {
    SHELLS.contains(&program(word).as_str())
}
