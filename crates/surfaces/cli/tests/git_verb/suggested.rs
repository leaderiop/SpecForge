//! The commands a refusal of `specforge git` suggests with a path in them (ADR 0230): a shell reads the path back as the one
//! word it is, and the command does what the refusal says.

use super::{committed, git};
use crate::support::{Cli, Run, TestProject};
use specforge_git::testing::Repo;

/// Names a shell would read as something else, and one it reads as it is.
const NAMES: [&str; 9] = [
    "plain.txt",
    "a b",
    "$(x)",
    "`x`",
    "it's",
    "a\\b",
    "a;x",
    "-x",
    "é",
];

/// What `run` refused with.
fn refused(run: Run) -> String {
    let error = run.exits(1).json();
    (error["error"].as_str().unwrap_or_else(|| panic!("{error}"))).to_string()
}

/// The words a shell reads the command of `message` between `before` and `after` as, `specforge` left out.
fn words(message: &str, before: &str, after: &str) -> Vec<String> {
    let (_, rest) = (message.split_once(before)).unwrap_or_else(|| panic!("{before}: {message}"));
    let (command, _) = (rest.rsplit_once(after)).unwrap_or_else(|| panic!("{after}: {message}"));
    let args = command.strip_prefix("specforge ").unwrap();
    let read = std::process::Command::new("sh")
        .args(["-c", &format!("printf '%s\\n' {args}")])
        .output()
        .unwrap();
    let read = String::from_utf8(read.stdout).unwrap();
    read.lines().map(str::to_string).collect()
}

/// `specforge <words>` in `project`, which does what it says.
fn taken(project: &TestProject, words: &[String]) {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    assert_eq!(words[0], "git", "{words:?}");
    git(project, &words[1..]).exits(0);
}

#[test]
fn a_changed_file_is_removed_by_the_command_its_refusal_names() {
    for name in NAMES {
        let (project, repo, _) = committed();
        repo.write(name, "one\n");
        repo.commit_all("named");
        repo.write(name, "two\n");
        let said = refused(git(&project, &["rm", "--", name]));
        let forced = words(&said, "remove it with ", ", or keep");
        assert_eq!(forced, ["git", "rm", "-f", "--", name], "{said}");
        let kept = words(&format!("{said}\n"), "keep the file with ", "\n");
        assert_eq!(kept, ["git", "rm", "--cached", "--", name], "{said}");
        taken(&project, &forced);
        assert!(!repo.dir().join(name).exists(), "{name}");
        if name == "plain.txt" {
            assert!(
                said.ends_with(
                    "remove it with specforge git rm -f -- plain.txt, or keep the file with \
                     specforge git rm --cached -- plain.txt"
                ),
                "{said}"
            );
        }
    }
}

#[test]
fn a_new_file_is_staged_by_the_command_a_commit_of_it_names() {
    for name in NAMES {
        let (project, repo, _) = committed();
        repo.write(name, "one\n");
        let said = refused(git(&project, &["commit", "-m", "m", "--", name]));
        let add = words(&said, "stage a new one first (", ")");
        let file = if name == "-x" { "./-x" } else { name };
        assert_eq!(add, ["git", "add", file], "{said}");
        taken(&project, &add);
        git(&project, &["commit", "-m", "m", "--", name]).exits(0);
        if name == "plain.txt" {
            assert!(said.ends_with("(specforge git add plain.txt)"), "{said}");
        }
    }
}

#[test]
fn a_file_of_two_names_is_left_out_by_the_command_its_refusal_names() {
    for name in NAMES {
        let (project, repo, _) = committed();
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::write(elsewhere.path().join("other"), "one\n").unwrap();
        std::fs::hard_link(elsewhere.path().join("other"), repo.dir().join(name)).unwrap();
        repo.write("b.txt", "b\n");
        let said = refused(git(&project, &["add", "--", name]));
        let add = words(&said, "leave it out with ", ", then run this again");
        let file = if name == "-x" { "./-x" } else { name };
        assert_eq!(add, ["git", "add", "--all", "--except", file], "{said}");
        taken(&project, &add);
        let staged = git(&project, &["status", "--pick", ".tracked[]"]).exits(0);
        assert!(staged.stdout.contains("b.txt"), "{}", staged.stdout);
        assert!(!staged.stdout.contains(name), "{}", staged.stdout);
    }
}

/// Where a person types a verb.
struct Typed {
    /// The folder of the shell.
    folder: &'static str,
    /// The `--in` typed.
    within: Option<&'static str>,
    /// The folder, from there, of the file that is typed.
    path: &'static str,
    /// The repository that file is in, and its folder from the top.
    repo: &'static str,
    named: &'static str,
}

const fn typed(folder: &'static str, path: &'static str, named: &'static str) -> Typed {
    Typed {
        folder,
        within: None,
        path,
        repo: "",
        named,
    }
}

const PLACES: [Typed; 10] = [
    typed("", "", ""),
    typed("", "sub/", "sub/"),
    typed("sub", "../", ""),
    typed("sub", "", "sub/"),
    typed("sub", "../other/", "other/"),
    // the project is a folder of the repository
    typed("app", "", "app/"),
    Typed {
        within: Some("sub"),
        ..typed("", "", "sub/")
    },
    Typed {
        within: Some("../sub"),
        ..typed("other", "../", "")
    },
    // a repository of its own in the project, whose files the one around it does not hold
    Typed {
        within: Some("nest"),
        repo: "nest",
        ..typed("", "", "")
    },
    Typed {
        repo: "nest",
        ..typed("nest/sub", "../", "")
    },
];

/// A name as it is, one that is an option bare, one zsh reads as a program bare, and one that holds each other kind of
/// character a shell reads.
const HELD: [&str; 4] = ["x", "-x", "=x", "$(a) 'é"];

/// Each folder of a repository that holds a file of the name.
const FOLDERS: [&str; 4] = ["", "sub/", "other/", "app/"];

impl Typed {
    /// A project, and in it the repository the file is in, with a file `name` in each folder when `held`, each of them
    /// edited since.
    fn project(&self, name: &str, held: bool) -> (TestProject, Repo) {
        let (project, around, _) = committed();
        around.write("app/specforge.json", r#"{"name":"app","version":"0.1.0"}"#);
        around.write(".gitignore", ".specforge/\nnest/\n");
        let nested = (!self.repo.is_empty()).then(|| Repo::init(&project.root().join(self.repo)));
        for repo in std::iter::once(&around).chain(&nested) {
            for folder in FOLDERS.iter().filter(|_| held) {
                repo.write(&format!("{folder}{name}"), "one\n");
            }
            repo.write("sub/held", "")
                .write("other/held", "")
                .commit_all("named");
            for folder in FOLDERS {
                repo.write(&format!("{folder}{name}"), "edit\n");
            }
        }
        (project, nested.unwrap_or(around))
    }

    /// `specforge git <verb> -- <the file>`, refused, as it is typed.
    fn refused(&self, project: &TestProject, verb: &[&str], name: &str) -> String {
        let path = format!("{}{name}", self.path);
        let within: Vec<&str> = self.within.map_or(vec![], |dir| vec!["--in", dir]);
        let words = [&["git"], &within[..], verb, &["--", &path]].concat();
        let shell = Cli::on(project).in_dir(project.root().join(self.folder));
        refused(shell.bare(&words))
    }

    /// `command`, run by a shell in the same folder.
    fn run(&self, project: &TestProject, command: &str) -> Run {
        let shell = Cli::on(project).in_dir(project.root().join(self.folder));
        shell.line(command)
    }
}

/// The files of `repo` the index has another entry of than `HEAD`, or none.
fn staged(project: &TestProject, repo: &Repo) -> Vec<String> {
    let shell = Cli::on(project).in_dir(repo.dir());
    let status = shell.bare(&["git", "status"]).exits(0).answer();
    let entries = status["entries"].as_array().unwrap().iter();
    entries
        .filter(|entry| !entry["index"].is_null())
        .map(|entry| entry["path"].as_str().unwrap().to_string())
        .collect()
}

/// What stands in `message` between `before` and `after`.
fn between<'a>(message: &'a str, before: &str, after: &str) -> &'a str {
    let (_, rest) = message
        .split_once(before)
        .unwrap_or_else(|| panic!("{message}"));
    rest.rsplit_once(after)
        .unwrap_or_else(|| panic!("{message}"))
        .0
}

/// A command a refusal names, run as printed where the refused verb was typed, acts on the file its message names: another
/// of the same name keeps the edit no commit holds.
#[test]
fn a_command_acts_on_the_file_its_refusal_names_from_any_folder() {
    let mut wrong = Vec::new();
    // each name where the path is as it is, where it goes up, and behind an `--in`
    let every = |place: &Typed| place.named.is_empty();
    let held = |place| HELD.map(|name| (place, name));
    for (place, name) in
        (PLACES.iter().flat_map(held)).filter(|(place, name)| *name == "x" || every(place))
    {
        let named = format!("{}{name}", place.named);
        let mut judge = |command: &str, run: &Run, now: Vec<String>, expected: &[String]| {
            if run.code != 0 || now != expected {
                let (at, within) = (place.folder, place.within);
                wrong.push(format!(
                    "in {at:?} --in {within:?}, {named}: `{command}` exits {} and changes {now:?}, not {expected:?}",
                    run.code
                ));
            }
        };
        for cached in [false, true] {
            let (project, repo) = place.project(name, true);
            let said = format!("{}\n", place.refused(&project, &["rm"], name));
            assert!(said.starts_with(&format!("{named} has ")), "{said}");
            let command = match cached {
                false => between(&said, "remove it with ", ", or keep"),
                true => between(&said, "keep the file with ", "\n"),
            };
            let run = place.run(&project, command);
            let kept = |folder: &&str| repo.dir().join(format!("{folder}{name}")).exists();
            let gone = FOLDERS.iter().filter(|folder| !kept(folder));
            let gone: Vec<String> = gone.map(|folder| format!("{folder}{name}")).collect();
            let expected = [named.clone()];
            judge(command, &run, gone, &expected[usize::from(cached)..]);
            judge(command, &run, staged(&project, &repo), &expected);
        }

        let (project, repo) = place.project(name, false);
        let said = place.refused(&project, &["commit", "-m", "m"], name);
        let command = between(&said, "stage a new one first (", ")");
        let run = place.run(&project, command);
        judge(
            command,
            &run,
            staged(&project, &repo),
            std::slice::from_ref(&named),
        );

        let (project, repo) = place.project(name, false);
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::hard_link(repo.dir().join(&named), elsewhere.path().join("other")).unwrap();
        let said = place.refused(&project, &["add"], name);
        let command = between(&said, "leave it out with ", ", then run this again");
        let run = place.run(&project, command);
        let mut others: Vec<String> = FOLDERS.iter().map(|at| format!("{at}{name}")).collect();
        others.retain(|other| *other != named);
        others.sort();
        judge(command, &run, staged(&project, &repo), &others);
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The line a refused `--in` prints, run by a shell where it was typed, does in that folder what was typed: the folder and
/// each argument are one word.
#[test]
fn a_refused_in_prints_the_line_that_does_it_from_that_folder() {
    let mut wrong = Vec::new();
    let files = ["$(touch made)", "c d", "x"];
    let names = NAMES
        .iter()
        .chain(&["other", "a b; $(touch made)", "&&", "~"]);
    // the folder beside the project, and a link to it in the project, whose roots do not hold where it leads
    for (name, linked) in names.flat_map(|name| [(name, false), (name, true)]) {
        let around = tempfile::tempdir().unwrap();
        let there = around.path().join(name);
        let repo = Repo::init(&there);
        repo.write("specforge.json", r#"{"name":"there","version":"0.1.0"}"#);
        repo.write(".gitignore", ".specforge/\n").commit_all("one");
        for file in files {
            repo.write(file, "one\n");
        }
        let here = around.path().join("here");
        let (project, _, _) = committed();
        std::fs::create_dir(&here).unwrap();
        std::fs::copy(there.join("specforge.json"), here.join("specforge.json")).unwrap();
        let dir = match linked {
            true => name.to_string(),
            false => format!("../{name}"),
        };
        if linked {
            std::os::unix::fs::symlink(&there, here.join(name)).unwrap();
        }
        let shell = Cli::on(&project).in_dir(&here);
        let within = format!("--in={dir}");
        let typed = ["git", &within, "add", "--"];
        let said = shell.bare(&[&typed, &files[..]].concat()).exits(1).stderr;
        let line = said
            .lines()
            .find_map(|line| line.split_once("own project: "));
        let (_, line) = line.unwrap_or_else(|| panic!("{said}"));
        let run = shell.line(line);
        let now = staged(&project, &repo);
        let ran = here.join("made").exists() || there.join("made").exists();
        if run.code != 0 || now != files || ran {
            let code = run.code;
            wrong.push(format!(
                "`{line}` exits {code}, stages {now:?}, runs a name: {ran}"
            ));
        }
        if *name == "other" {
            let said = shell.bare(&["git", &within, "add", "x"]).exits(1).stderr;
            let plain = format!("own project: cd {dir} && specforge git add x\n");
            assert!(said.contains(&plain), "{said}");
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A line break in a name starts no line of its own, in the command as beside it. Such a name is shown and not read back.
#[test]
fn a_name_with_a_line_break_is_one_line_and_one_word() {
    let (project, repo, _) = committed();
    repo.write("a\nb", "one\n");
    let said = refused(git(&project, &["commit", "-m", "m", "--", "a\nb"]));
    assert!(said.ends_with(r"(specforge git add 'a\nb')"), "{said}");
    assert!(!said.contains('\n'), "{said:?}");
}
