//! A repository of its own in the worktree, as `git add` stages one.

use specforge_effects::git::{Git, Staging};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;

fn paths(repo: &Repo) -> Vec<String> {
    let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
    (index.iter())
        .map(|entry| String::from_utf8(entry.path).unwrap())
        .collect()
}

/// A repository of its own in the worktree is staged as the commit it is at, as in git; one with no commit is refused by
/// its name, and nothing is staged.
#[test]
fn a_repository_in_the_worktree_is_staged_as_the_commit_it_is_at() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "a\n").commit_all("first");
    let inner = Repo::init(&dir.path().join("sub"));
    inner.write("f.txt", "f\n");
    repo.write("new.txt", "n\n");
    let place = place(&repo);
    let every = Staging {
        add: vec!["*".into()],
        ..Staging::default()
    };
    let refused = Gix::default().stage(&place, &every).unwrap_err();
    assert!(
        refused.0.contains("sub, a repository of its own"),
        "{refused:?}"
    );
    assert_eq!(paths(&repo), ["a.txt"]);

    let at = inner.commit_all("inner");
    Gix::default().stage(&place, &every).unwrap();
    assert_eq!(paths(&repo), ["a.txt", "new.txt", "sub"]);
    let entry = |path: &str| {
        let index = git2::Index::open(&repo.git_dir().join("index")).unwrap();
        let entry = index.get_path(std::path::Path::new(path), 0).unwrap();
        (entry.mode, entry.id.to_string())
    };
    assert_eq!(entry("sub"), (0o160_000, at.to_string()));
    // Its next commit is staged over the last one, and with nothing new nothing changes.
    inner.write("f.txt", "g\n");
    let next = inner.commit_all("again");
    Gix::default().stage(&place, &every).unwrap();
    assert_eq!(entry("sub").1, next.to_string());
}
