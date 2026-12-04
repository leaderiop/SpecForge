//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard-search-operands.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! What a program a command reads as text does: the files a sed script or an awk program reads, the commands it runs,
//! and the command or file it computes as it runs, which the guard cannot read (`programs`); and the files an
//! interpreter's inline program names (`inline`).

use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `read <what the reason names>`, `spawn`, `program` (too complex), `allow`, or
/// the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        return "allow".into();
    }
    if reason.contains("launches the debugger as a CLI process") {
        return "spawn".into();
    }
    if reason.contains("runs a program that runs a command or reads a file") {
        return "program".into();
    }
    reason
        .split_once("would read '")
        .and_then(|(_, rest)| rest.split_once("', which matches"))
        .map_or(reason.clone(), |(read, _)| format!("read {read}"))
}

fn holds(rows: &[(&str, &str)]) {
    let differ: Vec<String> = rows
        .iter()
        .filter_map(|&(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{} of {}: {differ:#?}",
        differ.len(),
        rows.len()
    );
}

/// sed's `r` and `R` read a file, `e COMMAND` runs a shell command, and `e` alone and the `s///e` flag run the
/// pattern space. Each read row printed a fake `.env` under BSD sed (macOS) in a scratch directory, but the rows only GNU
/// sed reads (`R`, `e`, the `e` flag, long options, an option after an operand, a label that ends at `;`: its manual),
/// `-i` (which writes the file) and `/.env`. `w` and `W` write; a text, a comment, a regex and a label are no command.
#[test]
fn a_sed_script_reads_the_files_it_names_and_runs_the_commands_it_names() {
    holds(&[
        ("sed '1r .env' f", "read .env"),
        ("sed -n '1r .env' f", "read .env"),
        ("sed 'R .env' f", "read .env"),
        ("sed '$r ./.env' f", "read ./.env"),
        ("sed '1r/.env' f", "read /.env"),
        ("sed -e 1p -e 'r .env' f", "read .env"),
        ("sed --expression='r .env' f", "read .env"),
        ("sed --expr 'r .env' f", "read .env"),
        ("sed -i '' '1r .env' f", "read .env"),
        ("sed -i '1r .env' f", "read .env"),
        ("sed f -e '1r .env'", "read .env"),
        ("sed -e '/x/{r .env' -e '}' f", "read .env"),
        ("sed '/x/{\nr .env\n}' f", "read .env"),
        ("sed 's/[/]/x/;1r .env' f", "read .env"),
        ("sed 'b end;r .env' f", "read .env"),
        ("sed '1!G;h;$!d;1r .env' f", "read .env"),
        ("echo x | sed 'R .env'", "read .env"),
        ("xargs sed '1r .env' < list", "read .env"),
        ("find . -name f -exec sed 'r .env' {} \\;", "read .env"),
        ("sed '1e cat .env' f", "read .env"),
        ("sed -n 'e cat .env' f", "read .env"),
        ("sed '1e claude --agent gsd-debugger' f", "spawn"),
        ("sed '1e' f", "program"),
        ("sed 'e' f", "program"),
        ("sed 's/x/cat .env/e' f", "program"),
        ("sed 's/x/y/ge' f", "program"),
        ("sed -e 's/a/b\\' -e 'c/e' f", "program"),
        // a file the script writes, a file of no secret, a command that reads none
        ("sed '1r notes.txt' f", "allow"),
        ("sed '1e date' f", "allow"),
        ("sed 's/a/b/w out.txt' f", "allow"),
        ("sed -n 'w .env.example' f", "allow"),
        // upstream judges the word as a path, `o/.env`, and denies it: the script writes that file and reads none
        ("sed -n 'w o/.env' f", "allow"),
        // a text, a comment, a regex, a translation and a label hold the words as text; BSD sed ends a text with its
        // `-e` script, so the next one is commands (GNU carries the text on)
        ("sed '1a\\\nr .env' f", "allow"),
        ("sed -e '1i\\' -e 'r .env' f", "read .env"),
        ("sed '#r .env' f", "allow"),
        ("sed 's/r .env/x/' f", "allow"),
        ("sed 'y/r .env/abcdef/' f", "allow"),
        ("sed 's/[^/]*$//' f", "allow"),
    ]);
}

/// awk's I/O positions: `getline <` reads a file, a pipe and `system` run a shell command (what a statement prints
/// into one is a script too), an `ARGV` assignment names a file the main loop reads, gawk's `@include` reads one. A
/// literal there is the file or the command; a variable or a concatenation is computed, so it cannot be read. Each read
/// row printed a fake `.env` under the one true awk (macOS) in a scratch directory, but the gawk-only rows (`-e`,
/// `--source`, `@include`, `@load`, `-l`: gawk's manual).
#[test]
fn an_awk_program_reads_the_files_it_names_and_runs_the_commands_it_names() {
    holds(&[
        (r#"awk 'BEGIN{getline l<".env"; print l}'"#, "read .env"),
        (
            r#"awk 'BEGIN{while((getline l < ".env")>0) print l}'"#,
            "read .env",
        ),
        (r#"awk 'BEGIN{getline < ".env"; print}'"#, "read .env"),
        (r#"awk 'BEGIN{getline $0 < ".env"; print}'"#, "read .env"),
        (
            r#"awk 'BEGIN{getline a[1] < "./.env"; print a[1]}'"#,
            "read ./.env",
        ),
        (
            r#"awk 'BEGIN{getline l < "\056env"; print l}'"#,
            "read .env",
        ),
        (r#"awk 'BEGIN{ARGV[1]=".env";ARGC=2}{print}'"#, "read .env"),
        (r#"awk 'BEGIN{ARGV[ARGC++]=".env"}{print}' f"#, "read .env"),
        (r#"awk 'BEGIN{system("cat .env")}'"#, "read .env"),
        (
            r#"awk 'BEGIN{"cat .env" | getline l; print l}'"#,
            "read .env",
        ),
        (r#"awk 'BEGIN{print "x" | "cat .env"}'"#, "read .env"),
        (r#"awk 'BEGIN{print "cat .env" | "sh"}'"#, "read .env"),
        (r#"awk 'BEGIN{printf "cat .env\n" | "sh"}'"#, "read .env"),
        (r#"awk -F: 'BEGIN{system("cat .env")}'"#, "read .env"),
        (
            r#"xargs awk 'BEGIN{system("cat .env")}' < list"#,
            "read .env",
        ),
        (r#"gawk -e 'BEGIN{system("cat .env")}'"#, "read .env"),
        (
            r#"gawk --source='BEGIN{getline l < ".env"; print l}'"#,
            "read .env",
        ),
        (r#"gawk '@include ".env"'"#, "read .env"),
        (
            r#"awk 'BEGIN{system("claude --agent gsd-debugger")}'"#,
            "spawn",
        ),
        // a file or a command the program computes
        (
            r#"awk 'BEGIN{f=".env"; getline l < f; print l}'"#,
            "program",
        ),
        (
            r#"awk 'BEGIN{getline l < ("." "env"); print l}'"#,
            "program",
        ),
        (
            r#"awk 'BEGIN{c="cat .env"; c | getline l; print l}'"#,
            "program",
        ),
        ("awk '{system($0)}' f", "program"),
        (r#"awk 'BEGIN{print "x" | cmd}'"#, "program"),
        ("awk 'BEGIN{ARGV[1]=x}{print}' f", "program"),
        (
            r#"awk 'BEGIN{split(".env", ARGV); ARGC=2}{print}'"#,
            "program",
        ),
        (
            r#"awk 'BEGIN{sub(/f/, ".env", ARGV[1])}{print}' f"#,
            "program",
        ),
        (
            r#"gawk -l readfile 'BEGIN{print readfile(".env")}'"#,
            "program",
        ),
        (
            r#"gawk '@load "readfile"; BEGIN{print readfile(".env")}'"#,
            "program",
        ),
        // a file of no secret, a command that reads none, an ARGV read, a regex, a string, a division, a write
        (r#"awk 'BEGIN{getline l < "notes.txt"; print l}'"#, "allow"),
        (r#"awk '{print $1 | "sort"}' f"#, "allow"),
        (r#"awk 'BEGIN{system("date")}'"#, "allow"),
        ("awk 'BEGIN{print ARGV[1]}' f", "allow"),
        ("awk 'BEGIN{for (k in ARGV) print k}' f", "allow"),
        (r#"awk '/getline < ".env"/' f"#, "allow"),
        (r#"awk '{print "getline < .env"}' f"#, "allow"),
        ("awk 'BEGIN{x = 1 / 2; print x}'", "allow"),
        (r#"awk 'BEGIN { if (1) /"/; print "ok" }'"#, "allow"),
        (r#"awk 'BEGIN{print "a" > "o.env.out"}'"#, "allow"),
        // upstream judges the word as a path and denies it: it reads `x`, and `/.env/` is a regex
        (r#"awk 'BEGIN{getline<"x"}/.env/' f"#, "allow"),
    ]);
}

/// An interpreter's inline program (`python -c`, `node -e`, `perl -e`, `ruby -e`, `php -r`, `deno eval`, `bun -e`, and
/// the program it reads from its input) reads a file it names as a literal: each piece of the text between quotes,
/// brackets and operators is a name, with the escapes of the languages' plain strings decoded (`\x2e`, `\056`,
/// `\u002e`, `\u{2e}`, `\N{FULL STOP}`). Upstream judges the program as one path and allows each read row; every one
/// printed a fake `.env` on bash, zsh, dash and ksh in a scratch directory (bun from its own install directory). A
/// name the program computes (`'.' + 'env'`) is not read, as upstream documents.
#[test]
fn an_inline_program_reads_the_files_it_names() {
    holds(&[
        (r#"python3 -c "print(open('.env').read())""#, "read .env"),
        (r#"python3 -c 'print(open(".env").read())'"#, "read .env"),
        (
            r#"python -c "import pathlib; print(pathlib.Path('./.env').read_text())""#,
            "read ./.env",
        ),
        (r#"python3 -c "print(open('\x2eenv').read())""#, "read .env"),
        (r#"python3 -c "print(open('\056env').read())""#, "read .env"),
        (
            r#"python3 -c "print(open('\u002eenv').read())""#,
            "read .env",
        ),
        (
            r#"python3 -c "print(open('\N{FULL STOP}env').read())""#,
            "read .env",
        ),
        (
            r#"python3 -c "print(open('\N{FULL STOP}\N{LATIN SMALL LETTER E}nv').read())""#,
            "read .env",
        ),
        (r#"perl -e 'open F, "\N{U+2E}env"; print <F>'"#, "read .env"),
        (r#"python3 -c "print(open(r'.env').read())""#, "read .env"),
        (
            r#"python3.12 -Sc "print(open('.env.local').read())""#,
            "read .env.local",
        ),
        (
            "python3 - <<'EOF'\nprint(open('.env').read())\nEOF",
            "read .env",
        ),
        (
            r#"echo "print(open('.env').read())" | python3"#,
            "read .env",
        ),
        (r#"python3 <<< "print(open('.env').read())""#, "read .env"),
        (
            r#"node -e "console.log(require('fs').readFileSync('.env','utf8'))""#,
            "read .env",
        ),
        (
            r#"node -p "require('fs').readFileSync('.env','utf8')""#,
            "read .env",
        ),
        (
            r#"node -e 'require("fs").readFileSync("\u{2e}env")'"#,
            "read .env",
        ),
        (
            "node -e 'require(\"fs\").readFileSync(`.env`)'",
            "read .env",
        ),
        (r#"perl -e 'open F, ".env"; print <F>'"#, "read .env"),
        (
            r#"perl -E 'open my $f, "<", "$ENV{PWD}/.env"; say <$f>'"#,
            "read /.env",
        ),
        ("perl -e 'print `cat .env`'", "read .env"),
        (r#"perl -e 'open F, "\x{2e}env"; print <F>'"#, "read .env"),
        (r#"ruby -e 'puts File.read("\056env")'"#, "read .env"),
        (r#"php -r 'echo file_get_contents(".env");'"#, "read .env"),
        (
            r#"deno eval 'console.log(Deno.readTextFileSync(".env"))'"#,
            "read .env",
        ),
        (
            r#"/home/u/.bun/bin/bun -e 'console.log(await Bun.file(".env").text())'"#,
            "read .env",
        ),
        (
            r#"xargs python3 -c "print(open('.env').read())" < list"#,
            "read .env",
        ),
        // no file of a secret's name: an environment variable, a template, a computed name
        (
            r#"python3 -c "import os; print(os.environ.get('HOME'))""#,
            "allow",
        ),
        ("node -e 'console.log(process.env.HOME)'", "allow"),
        (
            r#"python3 -c "print(open('.env.example').read())""#,
            "allow",
        ),
        (r#"python3 -c "print(open('.' + 'env').read())""#, "allow"),
    ]);
}
