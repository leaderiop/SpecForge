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

/// Whose quotes a script is read by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grammar {
    Sh,
    Cmd,
    PowerShell,
}

/// The Windows shell `word` names.
fn windows(word: &str) -> Option<Grammar> {
    let name = word.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.to_lowercase();
    match name.strip_suffix(".exe").unwrap_or(&name) {
        "cmd" => Some(Grammar::Cmd),
        "powershell" | "pwsh" => Some(Grammar::PowerShell),
        _ => None,
    }
}

/// The shell that reads the word at `at` of `argv` as a script, if one does: the first word after `-c` that is no option,
/// nor the name `-o` takes (`sh -c -e 'cmd'`, `bash -ceo pipefail 'cmd'`); an option that holds its script
/// (`fish -c'cmd'`, `su --command='cmd'`); any word after a Windows shell; a word that names a shell among its own
/// (`env -S 'sh -c cmd'`).
pub(crate) fn script(argv: &[String], at: usize) -> Option<Grammar> {
    if let Some(grammar) = argv[..at].iter().find_map(|word| windows(word)) {
        return Some(grammar);
    }
    let word = argv.get(at)?;
    let has_blank = word.contains(char::is_whitespace);
    if has_blank && word.split_whitespace().any(is_shell) {
        return Some(Grammar::Sh);
    }
    let shell = argv[..at].iter().position(|word| is_shell(word))?;
    // Its own options end at its first word that is none, but for `su [user] -c 'cmd'`: the ones after are its script's.
    let last = match program(&argv[shell]).as_str() {
        "su" | "runuser" => argv.len(),
        _ => operand(argv, shell + 1),
    };
    let told = (shell + 1..last).find(|at| short(&argv[*at]) && argv[*at].contains('c'));
    let held = (short(word) && word.contains('c'))
        || (word.starts_with("--") && word.contains("command="));
    let runs = (held && at < last) || told.is_some_and(|told| operand(argv, told) == at);
    runs.then_some(Grammar::Sh)
}

/// The first word of `argv` from `from` on that is no option of a shell, nor the name or the file one takes.
fn operand(argv: &[String], from: usize) -> usize {
    let mut next = from;
    while let Some(word) = argv.get(next).filter(|word| word.starts_with(['-', '+'])) {
        let takes = short(word) && word.ends_with('o');
        next += 1 + usize::from(takes || ["--rcfile", "--init-file"].contains(&word.as_str()));
    }
    next
}

fn short(word: &str) -> bool {
    word.starts_with(['-', '+']) && !word.starts_with("--")
}

/// The shell that reads the file `slot` stands for as a script: `slot` is its script file, is named by an option or a
/// variable that has it read first (`--rcfile`, `BASH_ENV=`), or stands in a script that runs what it reads.
pub(crate) fn reads_file(argv: &[String], slot: &str) -> Option<Grammar> {
    let shell = argv.iter().position(|word| is_shell(word));
    (argv
        .iter()
        .enumerate()
        .filter(|(_, word)| word.contains(slot)))
    .find_map(|(at, word)| {
        let grammar = script(argv, at);
        let runs = match grammar {
            Some(Grammar::Sh) => word
                .split(|c: char| c.is_whitespace() || ";|&()`".contains(c))
                .any(|word| runs_text(word) || [".", "source"].contains(&word)),
            Some(_) => true,
            None => shell.is_some_and(|shell| {
                (at < shell && word.contains(&format!("ENV={slot}")))
                    || (at > shell && at <= operand(argv, shell + 1))
            }),
        };
        runs.then_some(grammar.unwrap_or(Grammar::Sh))
    })
}

/// Whether the program `word` names runs a text it is given as a script.
fn runs_text(word: &str) -> bool {
    is_shell(word) || ["eval", "trap", "ssh"].contains(&word)
}

/// What writes its words as they are, for a shell to read where it is piped to one.
const WRITES_ITS_WORDS: [&str; 4] = ["echo", "printf", "print", "<<<"];

/// The quotes around a word where a shell reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quoted {
    No,
    Double,
    Single,
}

/// What holds each `slot` of `script`. Quotes that another shell takes off before it reads the text again hold nothing
/// (`sh -c "cat '{report}'"`, `echo "{report}" | sh`), and neither does any beside a here-document, whose text is not
/// followed.
pub(crate) fn slots(script: &str, slot: &str, grammar: Grammar) -> Vec<Quoted> {
    // Each quote, substitution or group that is open, by what opened it, with what it said so far of its command.
    let mut open: Vec<(char, String)> = vec![('(', String::new())];
    let mut found = Vec::new();
    let mut again = false;
    let piped = (script.split('|').skip(1))
        .any(|piped| piped.split_whitespace().next().is_some_and(runs_text));
    let sh = grammar == Grammar::Sh;
    let mut rest = script;
    while let (Some(c), Some((kind, said))) = (rest.chars().next(), open.last_mut()) {
        let kind = *kind;
        if let Some(after) = rest.strip_prefix(slot) {
            said.push('x');
            let run = (open.iter().filter(|(kind, _)| "(`".contains(*kind)))
                .flat_map(|(_, said)| said.split_whitespace())
                .any(|word| runs_text(word) || (piped && WRITES_ITS_WORDS.contains(&word)));
            found.push(match kind {
                '"' if !again && !run => Quoted::Double,
                '\'' if !again && !run => Quoted::Single,
                _ => Quoted::No,
            });
            rest = after;
            continue;
        }
        let mut taken = c.len_utf8();
        let code = "(`".contains(kind);
        let closes = match kind {
            '(' => c == ')' && open.len() > 1,
            '$' => c == '\'',
            _ => c == kind,
        };
        let (_, said) = open.last_mut().expect("the script itself stays open");
        if closes {
            let inner = open.pop().map(|(_, said)| said).unwrap_or_default();
            if let Some((_, said)) = open.last_mut() {
                said.push_str(if code { "x" } else { &inner });
            }
        } else if kind == '\'' {
            said.push(c);
        } else if c == if sh { '\\' } else { '`' } {
            taken += rest[taken..].chars().next().map_or(0, char::len_utf8);
            said.push('x');
        } else if rest.starts_with("$(") {
            taken = 2;
            open.push(('(', String::new()));
        } else if c == '`' || (c == '"' && kind != '$') || (code && c == '(') {
            open.push((c, String::new()));
        } else if code && sh && rest.starts_with("$'") {
            taken = 2;
            open.push(('$', String::new()));
        } else if code && c == '\'' && grammar != Grammar::Cmd {
            open.push((c, String::new()));
        } else if code && sh && c == '#' && !said.ends_with(|c: char| !c.is_whitespace()) {
            taken = rest.find('\n').unwrap_or(rest.len());
        } else if code && rest.starts_with("<<<") {
            taken = 3;
            said.push_str("<<< ");
        } else if code && sh && rest.starts_with("<<") {
            again = true;
            taken = 2;
        } else if code && (";|\n".contains(c) || (c == '&' && !said.ends_with(['>', '<']))) {
            said.clear();
        } else {
            said.push(c);
        }
        rest = &rest[taken..];
    }
    found
}

/// The first character of `path` that a shell reads as code where `quoted` holds it.
pub(crate) fn code(path: &str, quoted: Quoted, grammar: Grammar) -> Option<char> {
    let plain = |c: char| c.is_alphanumeric() || " /._-+,@%=:~()[]".contains(c);
    let mut chars = path.char_indices();
    let read = |(at, c): &(usize, char)| match (quoted, grammar) {
        // A Windows path's own separator is no escape to the programs that take one.
        (Quoted::No, _) => !plain(*c) && !(cfg!(windows) && *c == '\\'),
        (Quoted::Single, _) => *c == '\'',
        (Quoted::Double, Grammar::Cmd) => *c == '"',
        (Quoted::Double, Grammar::PowerShell) => "$`\"".contains(*c),
        (Quoted::Double, Grammar::Sh) => {
            "$`\"".contains(*c)
                || (path[*at..].starts_with("\\\\") || path[*at..].starts_with("\\\n"))
        }
    };
    chars.find(read).map(|(_, c)| c)
}
