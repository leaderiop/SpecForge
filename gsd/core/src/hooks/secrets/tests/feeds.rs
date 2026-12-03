//! Ported from gsd-core v1.19.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #6182 ("a heredoc or here-string that cat prints into a shell"): the text a bare `cat` or `tee`
//! prints from a heredoc or here-string is the script of the shell it is piped into, or that a process substitution
//! hands `bash` or `source`, and a shell's `-s` keeps its stdin as the script.

use super::v1_19::bash;
use super::*;

/// What the guard says of `command`: `read <what the reason names>`, `allow`, or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        return "allow".into();
    }
    reason
        .split_once("would read '")
        .and_then(|(_, rest)| rest.split_once("', which matches"))
        .map_or(reason.clone(), |(read, _)| format!("read {read}"))
}

/// The rows whose answer is not `want`, each with what the guard said and the command.
fn misses(rows: &[(&str, &str)]) -> Vec<String> {
    rows.iter()
        .filter_map(|&(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect()
}

#[test]
fn a_heredoc_or_here_string_piped_into_a_shell_is_its_script() {
    let mut rows: Vec<(&str, &str)> = [
        "cat <<'EOF' | bash\ncat .env\nEOF",
        "cat <<EOF | bash\ncat .env\nEOF",
        "cat <<< 'cat .env' | bash",
        "cat <<<'cat .env' | sh",
        "cat <<EOF | sh -s\ncat .env\nEOF",
        "bash <(cat <<EOF\ncat .env\nEOF\n)",
        "source <(cat <<< 'cat .env')",
        ". <(cat <<'EOF'\ncat .env\nEOF\n)",
        // `-` is stdin, and an option does not change what cat prints from it
        "cat - <<EOF | sh\ncat .env\nEOF",
        "cat -n <<EOF | bash\ncat .env\nEOF",
        "cat -A <<EOF | bash\ncat .env\nEOF",
        "cat -- - <<EOF | bash\ncat .env\nEOF",
        "cat <<'EOF' 2>/dev/null | bash\ncat .env\nEOF",
        "cat <<-EOF | bash\n\tcat .env\n\tEOF",
        // the shell behind a wrapper, or with an option taking a value
        "cat <<EOF | sudo bash\ncat .env\nEOF",
        "cat <<EOF | env bash\ncat .env\nEOF",
        "cat <<EOF | bash -o pipefail\ncat .env\nEOF",
        // a pass-through between the source and the shell (`tee`, a bare `cat`) still delivers the source's text
        "cat <<EOF | tee x | bash\ncat .env\nEOF",
        "cat <<EOF | cat | bash\ncat .env\nEOF",
        "tee <<EOF | bash\ncat .env\nEOF",
        "echo cat .env | tee x | bash",
        // `-s` keeps stdin as the script: the operands after it are positional parameters, not a script file
        "cat <<EOF | sh -s -- a\ncat .env\nEOF",
        "echo cat .env | bash -s",
    ]
    .into_iter()
    .map(|c| (c, "read .env"))
    .collect();
    rows.extend(
        [
            // what a command that does not run it receives stays data
            "cat <<EOF | wc -l\ncat .env\nEOF",
            "cat <<'EOF' | grep cat\ncat .env\nEOF",
            "cat <<'EOF'\ncat .env\nEOF",
            "cat <<< 'cat .env' | wc -l",
            "cat <<< 'cat .env'",
            // a file operand: cat reads no stdin, and the file's text is not knowable
            "cat file.sh <<EOF | bash\ncat .env\nEOF",
            "cat script.sh | bash",
            "cat script.sh | tee x | bash",
            // a script file operand: the shell's stdin is data
            "cat <<EOF | bash script.sh\ncat .env\nEOF",
            // a harmless script
            "bash <(cat <<EOF\necho hello\nEOF\n)",
            "cat <<'EOF' | bash\necho hello\nEOF",
            "cat <<< 'echo hello' | bash",
            "cat <<EOF | tee x | bash\necho hello\nEOF",
            "echo hello | tee x | bash",
        ]
        .map(|c| (c, "allow")),
    );
    let differ = misses(&rows);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    // a heredoc given to cat is judged like the same heredoc given to the shell
    for body in ["cat .env", "echo hello", "ls -a"] {
        assert_eq!(
            said(&format!("cat <<'EOF' | bash\n{body}\nEOF")),
            said(&format!("bash <<'EOF'\n{body}\nEOF")),
            "{body}"
        );
    }
}
