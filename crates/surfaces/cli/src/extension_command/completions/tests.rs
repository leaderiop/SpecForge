//! The scripts of a project whose extension declares allowed values and names a shell would read as code: every shell
//! this machine has loads its script and completes with it, and the others' texts are read.

use clap_complete::Shell;
use serde_json::{Value, json};
use specforge_extension_sdk::DeclaredCategory;
use specforge_extension_sdk::prelude::{ContributionsBuilder, ExtensionMeta};
use specforge_project::SharedRuntime;
use specforge_project::testing::TestProject;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const HOSTILE: &str = "@t/hostile";
/// Its short name is a command substitution: E030 says so, and nothing of it is routed.
const MISNAMED: &str = "@t/misnamed";

/// The allowed values: code to one shell or another, and what an unquoted word loses.
const VALUES: [&str; 23] = [
    "fast",
    // zsh ends an action at a bare `:`, and what follows is a command: `touch RAN`.
    "host:80:",
    "touch",
    "RAN",
    "host:443",
    "k=v:1",
    "=ls",
    "~root",
    "a b",
    "a\\:b",
    "$(touch RAN)",
    "`touch RAN`",
    "' ; touch RAN ; '",
    "\" ; touch RAN ; \"",
    "\u{2019} ; touch RAN ; \u{2019}",
    "x) touch RAN ;; (",
    "[a]*?{b,c}",
    "#a!b&c|d<e>f^g",
    "",
    "one\ntwo",
    "one\ttwo",
    "caf\u{e9}",
    "\u{202e}flip",
];

fn misnamed() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("x$(touch${IFS}RANshort)".into()),
        ..ExtensionMeta::new(MISNAMED, "1.0.0")
    });
    let say = json!([{"commands": [{"id": "say", "title": "Say", "description": "Say", "export": "cmd__say", "args": []}]}]);
    c.raw_category(DeclaredCategory::Surfaces, say);
    c
}

/// [`VALUES`] on an option and on a positional whose help is code, a command and an argument named as code, and one
/// with a `=` that ends a zsh function's name, beside plain ones.
fn hostile() -> ContributionsBuilder {
    let runs = |file: &str| format!("x$(touch${{IFS}}RAN{file})");
    let command = |id: &str, args: Value| json!({"id": id, "title": id, "description": "Send", "export": "cmd__send", "args": args});
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("h".into()),
        ..ExtensionMeta::new(HOSTILE, "1.0.0")
    });
    let values = json!({"enum": {"values": VALUES}});
    c.raw_category(
        DeclaredCategory::Surfaces,
        json!([{
            "commands": [
                command("send", json!([
                    {"name": "how", "default_value": "`touch RAN`", "description": "It\u{2019}s $(touch RANhelp)",
                     "arg_type": values},
                ])),
                command("go", json!([
                    {"name": "where", "positional": true, "required": true, "description": "To\\: touch RAN;:touch RAN",
                     "arg_type": "string"},
                ])),
                command(&runs("command"), json!([])),
                command("named", json!([{"name": runs("option"), "arg_type": "string"}])),
                command("a=b", json!([])),
                command("help", json!([])),
            ],
            "prompts": [{"id": runs("prompt"), "title": "Say", "description": "Say it", "export": "prompt__say", "args": []}],
        }]),
    );
    c
}

fn script(shell: Shell) -> String {
    let runtime = InProcessRuntime::new()
        .with_handler(hostile, |_, _| None)
        .with_handler(misnamed, |_, _| None);
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[HOSTILE, MISNAMED])
        .installing_enabled();
    let env = project.environment_in(Arc::new(runtime) as SharedRuntime);
    let built_in = clap::Command::new("specforge").subcommand(clap::Command::new("check"));
    let mut cli = super::super::with_commands_of(built_in, &env, shell);
    let mut out = Vec::new();
    clap_complete::generate(shell, &mut cli, "specforge", &mut out);
    String::from_utf8(out).unwrap()
}

/// A folder to complete in, which a command that ran would leave a file in, and a file beside it for the script.
struct Folder {
    _dir: tempfile::TempDir,
    work: PathBuf,
    file: PathBuf,
}

impl Folder {
    fn new(name: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir(&work).unwrap();
        let file = dir.path().join(name);
        Folder {
            _dir: dir,
            work,
            file,
        }
    }

    fn assert_nothing_ran(&self) {
        let left: Vec<_> = std::fs::read_dir(&self.work).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

#[specforge_test(requirement = "FEATURE-125")]
fn a_completion_script_names_only_what_the_registry_routes() {
    for shell in [
        Shell::Bash,
        Shell::Zsh,
        Shell::Fish,
        Shell::Elvish,
        Shell::PowerShell,
    ] {
        let script = script(shell);
        for file in ["option", "command", "prompt", "short"] {
            assert!(
                !script.to_lowercase().contains(&format!("ran{file}")),
                "{shell}: {file}: {script}"
            );
        }
        assert!(!script.contains("a=b"), "{shell}: {script}");
        assert!(script.contains("how"), "{shell}: {script}");
        assert!(
            !script.contains(|c: char| c.is_control() && !"\n\t".contains(c) || c == '\u{202e}'),
            "{shell}: {script}"
        );
    }
}

/// The scripts of the shells a test machine seldom has, by their text.
#[specforge_test(requirement = "FEATURE-125")]
fn fish_elvish_and_powershell_read_each_value_and_help_as_a_word() {
    let powershell = script(Shell::PowerShell);
    assert!(
        powershell.contains("'It''s $(touch RANhelp) [also: "),
        "{powershell}"
    );
    for shell in [Shell::PowerShell, Shell::Elvish] {
        let script = script(shell);
        assert!(!script.contains("host:80"), "{shell}: {script}");
        assert!(!script.contains('\u{2019}'), "{shell}: {script}");
        // Every quote opens or ends a string: nothing an extension declares stands outside one.
        for line in script.lines().filter(|l| l.contains("RAN")) {
            assert_eq!(line.matches('\'').count() % 2, 0, "{shell}: {line}");
        }
    }
    let fish = script(Shell::Fish);
    let values: Vec<&str> = fish
        .split_once("-l how ")
        .and_then(|(_, rest)| rest.split_once("-a \""))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(values, _)| values.split('\n').collect())
        .unwrap_or_default();
    // What fish makes of a double-quoted text, then of the words it evaluates: only `\` is left to read.
    let read = |word: &str| {
        let word = word
            .strip_suffix("\\t''")
            .expect("a word and no description");
        assert!(!word.contains(['$', '(', '\'', ';', ' ']), "{word}");
        let word = word.replace("\\\\", "\\").replace("\\,", ",");
        let mut parts = word.split('\\');
        let mut text = parts.next().unwrap().to_string();
        for part in parts {
            let digits = if part.starts_with('x') { 3 } else { 9 };
            let code = u32::from_str_radix(&part[1..digits], 16).unwrap();
            text.push(char::from_u32(code).unwrap());
            text.push_str(&part[digits..]);
        }
        text
    };
    let held: Vec<&str> = VALUES
        .into_iter()
        .filter(|v| !v.is_empty() && !v.contains('\t'))
        .collect();
    assert_eq!(values.into_iter().map(read).collect::<Vec<_>>(), held);
}

/// The script sourced and completed with by each bash of this machine.
#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-125")]
fn bash_completes_with_the_script_and_runs_nothing_an_extension_declares() {
    let complete = r#"
for words in "specforge h send --how" "specforge h send" "specforge h"; do
  COMP_WORDS=($words ""); COMP_CWORD=$((${#COMP_WORDS[@]} - 1)); COMPREPLY=()
  _specforge specforge "" "${COMP_WORDS[COMP_CWORD-1]}"
  echo "${COMPREPLY[*]}"
done
"#;
    for bash in ["bash", "/bin/bash"] {
        let folder = Folder::new("complete.bash");
        std::fs::write(&folder.file, script(Shell::Bash) + complete).unwrap();
        let ran = Command::new(bash)
            .args(["--noprofile", "--norc"])
            .arg(&folder.file)
            .current_dir(&folder.work)
            .output()
            .expect("bash runs");
        let out = String::from_utf8(ran.stdout).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(ran.stderr, b"", "{bash}");
        // bash puts a word on the line as it is, so a value that needs quotes is left out.
        assert_eq!(
            lines[0], "fast host:80: touch RAN host:443 k=v:1 caf\u{e9}",
            "{bash}: {out}"
        );
        assert!(lines[1].contains("--how"), "{bash}: {out}");
        assert!(lines[2].contains("send"), "{bash}: {out}");
        folder.assert_nothing_ran();
    }
}

/// What zsh, on a terminal of its own, offers for each line, and the last word of the line it leaves. A completion
/// needs zsh's line editor, so a `zsh/zpty` runs one: ^G completes and writes what was offered to a file.
#[cfg(unix)]
fn zsh_completes(folder: &Folder, lines: &[&str]) -> Vec<(Vec<String>, String)> {
    let functions = folder.file.with_extension("d");
    std::fs::create_dir(&functions).unwrap();
    std::fs::write(functions.join("_specforge"), script(Shell::Zsh)).unwrap();
    let inner = r#"
PS1= ; setopt nobeep ; LISTMAX=100000
fpath=($1 $fpath) ; out=$2
autoload -Uz compinit ; compinit -u -D
compadd() {
  if [[ ${@[1,(i)(-|--)]} != *-[AOD]* ]] ; then
    local -a offered ; builtin compadd -O offered "$@"
    (( $#offered )) && print -rN -- "$offered[@]" >> $out
  fi
  builtin compadd "$@"
}
completed() {
  zle complete-word
  print -rN -- END "${(Q)${(z)BUFFER}[-1]}" >> $out
  BUFFER= ; zle redisplay
}
zle -N completed ; bindkey '^G' completed
print -rN -- READY >> $out
"#;
    let outer = r#"
zmodload zsh/zpty
zpty -b inner zsh -f -i
zpty -w inner "source ${(q)1} ${(q)2} ${(q)3}"
said() {
  local -a words ; local read
  repeat 1200 ; do
    [[ -e $1 ]] && words=("${(0@)$(<$1)}")
    words=("${(@M)words:#$2}")
    (( $#words == $3 )) && return 0
    zpty -r inner read
    sleep 0.05
  done
  print -ru2 "no $2 $3" ; exit 1
}
out=$3 ; said $out READY 1
integer at=0
for line in "${@[4,-1]}" ; do
  zpty -w -n inner "$line"$'\a'
  said $out END $(( ++at ))
done
zpty -d inner
"#;
    let (source, driver) = (functions.join("inner.zsh"), functions.join("outer.zsh"));
    std::fs::write(&source, inner).unwrap();
    std::fs::write(&driver, outer).unwrap();
    let out = functions.join("out");
    let ran = Command::new("/bin/zsh")
        .arg("-f")
        .args([&driver, &source, &functions, &out])
        .args(lines)
        .env("HOME", &functions)
        .env("ZDOTDIR", &functions)
        .env("TERM", "dumb")
        .env("LC_ALL", "en_US.UTF-8")
        .current_dir(&folder.work)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{ran:?}");
    let said = std::fs::read(&out).unwrap();
    let said = String::from_utf8(said).unwrap();
    let mut words = said.split('\0').map(str::to_string);
    assert_eq!(words.next().as_deref(), Some("READY"));
    let mut completed = Vec::new();
    for _ in lines {
        let offered: Vec<String> = words.by_ref().take_while(|w| w != "END").collect();
        completed.push((offered, words.next().unwrap()));
    }
    completed
}

/// The script loaded and completed with by a real zsh: it offers every value as declared, and runs none.
#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-125")]
fn zsh_completes_with_the_script_and_runs_nothing_an_extension_declares() {
    if !Path::new("/bin/zsh").exists() {
        return;
    }
    let folder = Folder::new("complete.zsh");
    std::fs::write(&folder.file, script(Shell::Zsh)).unwrap();
    let checked = Command::new("/bin/zsh")
        .args(["-f", "-n"])
        .arg(&folder.file)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(checked.stderr).unwrap(), "");
    let lines = [
        "specforge h send --how ",
        "specforge h send --how host:80: ",
        "specforge h send --how \\$",
        "specforge h send --how one$'\\n'",
        "specforge h go ",
        "specforge che",
        "specforge h ",
    ];
    let completed = zsh_completes(&folder, &lines);
    folder.assert_nothing_ran();
    let mut offered = completed[0].0.clone();
    let mut declared = VALUES.map(String::from).to_vec();
    offered.sort();
    offered.dedup();
    declared.sort();
    assert_eq!(offered, declared);
    // The word it leaves on the line reads as the value.
    assert_eq!(completed[2].1, "$(touch RAN)", "{completed:?}");
    assert_eq!(completed[3].1, "one\ntwo", "{completed:?}");
    assert_eq!(completed[5].1, "check", "{completed:?}");
    assert!(
        completed[6].0.iter().any(|w| w == "send"),
        "{:?}",
        completed[6]
    );
}
