//! The commands a refusal of `specforge git` suggests with a path in them (ADR 0230): a shell reads the path back as the one
//! word it is, and the command does what the refusal says.

use super::{committed, git};
use crate::support::{Run, TestProject};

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

/// A line break in a name starts no line of its own, in the command as beside it. Such a name is shown and not read back.
#[test]
fn a_name_with_a_line_break_is_one_line_and_one_word() {
    let (project, repo, _) = committed();
    repo.write("a\nb", "one\n");
    let said = refused(git(&project, &["commit", "-m", "m", "--", "a\nb"]));
    assert!(said.ends_with(r"(specforge git add 'a\nb')"), "{said}");
    assert!(!said.contains('\n'), "{said:?}");
}
