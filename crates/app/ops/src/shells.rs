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

/// Whether a shell in `argv` runs the word at `at` as its script: the first word after `-c` that is no option, nor the
/// name `-o` takes (`sh -c -e 'cmd'`, `bash -ceo pipefail 'cmd'`), or any word after a Windows shell.
pub(crate) fn is_script(argv: &[String], at: usize) -> bool {
    let windows = |word: &String| {
        let name = word.rsplit(['/', '\\']).next().unwrap_or_default();
        let name = name.to_lowercase();
        ["cmd", "powershell", "pwsh"].contains(&name.strip_suffix(".exe").unwrap_or(&name))
    };
    if argv[..at].iter().any(windows) {
        return true;
    }
    let short = |word: &String| word.starts_with(['-', '+']) && !word.starts_with("--");
    let Some(shell) = argv.iter().position(|word| is_shell(word)) else {
        return false;
    };
    let after = |from: usize| argv.iter().enumerate().skip(from);
    let Some((mut next, _)) = after(shell + 1).find(|(_, word)| short(word) && word.contains('c'))
    else {
        return false;
    };
    while let Some(word) = argv.get(next).filter(|word| word.starts_with(['-', '+'])) {
        next += 1 + usize::from(short(word) && word.ends_with('o'));
    }
    next == at
}
