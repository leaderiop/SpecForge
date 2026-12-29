//! A commit's author and message in another encoding than UTF-8 (ADR 0339 D5): what a new commit takes of them is written
//! in UTF-8, or refused with nothing moved; what a person reads never has a letter in the place of one nobody could read.

use gix::objs::{Write as _, WriteTo as _};
use specforge_effects::git::{Git, LogQuery, Merging, Picking, Recording, ResetMode, Sha};
use specforge_git::Gix;
use specforge_git::testing::Repo;

use super::place;

/// (header, the author, the message, what each reads as)
type Said<'a> = (
    Option<&'a str>,
    &'a [u8],
    &'a [u8],
    Option<(&'a str, &'a str)>,
);

const SAID: [Said<'_>; 39] = [
    (
        Some("ISO-8859-1"),
        b"Ren\xe9 M\xfcller",
        b"R\xe9sum\xe9\n",
        Some(("René Müller", "Résumé")),
    ),
    (
        Some("windows-1252"),
        b"Ren\xe9",
        b"\x93R\xe9\x94 \x80\n",
        Some(("René", "\u{201c}Ré\u{201d} €")),
    ),
    (
        Some("Shift_JIS"),
        b"\x8eR\x93c",
        b"\x93\xfa\x96{\n",
        Some(("山田", "日本")),
    ),
    (
        Some("CP932"),
        b"\x8eR\x93c",
        b"\x93\xfa\x96{\n",
        Some(("山田", "日本")),
    ),
    // escapes at both ends of the name, and the `>` of an address inside a letter
    (
        Some("ISO-2022-JP"),
        b"\x1b$B>.NS\x1b(B",
        b"\x1b$BF|K\\\x1b(B\n",
        Some(("小林", "日本")),
    ),
    // libgit2 takes the last dot off
    (None, b"Martin Jr.", b"dot\n", Some(("Martin Jr.", "dot"))),
    // good UTF-8 under a header that names another, or nothing anybody knows
    (
        Some("x-nobody"),
        "René".as_bytes(),
        "Résumé\n".as_bytes(),
        Some(("René", "Résumé")),
    ),
    (
        Some(""),
        "René".as_bytes(),
        "Résumé\n".as_bytes(),
        Some(("René", "Résumé")),
    ),
    (
        Some("x-user-defined"),
        "René".as_bytes(),
        "Résumé\n".as_bytes(),
        Some(("René", "Résumé")),
    ),
    (
        Some("ISO-2022-KR"),
        "a".as_bytes(),
        "plain\n".as_bytes(),
        Some(("a", "plain")),
    ),
    (
        Some("ISO-2022-KR"),
        "René".as_bytes(),
        "Résumé\n".as_bytes(),
        Some(("René", "Résumé")),
    ),
    (
        Some("HZ-GB-2312"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("ISO-2022-CN"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("ISO-2022-JP"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("Shift_JIS"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("EUC-JP"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("EUC-KR"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("Big5"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("GBK"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("GB18030"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("windows-1253"),
        "日本語".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("日本語", "日本語")),
    ),
    (
        Some("Shift_JIS"),
        "日本語".as_bytes(),
        "Résumé\n".as_bytes(),
        Some(("日本語", "Résumé")),
    ),
    (
        Some("Shift_JIS"),
        "Résumé".as_bytes(),
        "日本語\n".as_bytes(),
        Some(("Résumé", "日本語")),
    ),
    // letters written in ASCII bytes, and signs that are none
    (
        Some("ISO-2022-KR"),
        b"\x1b$)C\x0eGQ19>n\x0f",
        b"\x1b$)C\x0eGQ19>n\x0f\n",
        None,
    ),
    (
        Some("ISO-2022-CN"),
        b"\x1b$)A\x0eVPND\x0f",
        b"\x1b$)A\x0eVPND\x0f\n",
        None,
    ),
    (Some("HZ-GB-2312"), b"~{VPND~}", b"~{VPND~}\n", None),
    (Some("HZ"), b"~{VPND~}", b"~{VPND~}\n", None),
    (Some("HZ"), b"a", b"fix HEAD~1\n", Some(("a", "fix HEAD~1"))),
    (
        Some("ISO2022-JP"),
        b"\x1b$B>.NS\x1b(B",
        b"\x1b$BF|K\\\x1b(B\n",
        Some(("小林", "日本")),
    ),
    (
        Some("ISO-2022-JP"),
        b"\x1b$(DF|K\\\x1b(B",
        b"\x1b$(DF|K\\\x1b(B\n",
        None,
    ),
    (Some("C99"), b"Ren\\u00e9", b"R\\u00e9sum\\u00e9\n", None),
    // and what is what its header says
    (
        Some("KOI8-R"),
        b"\xf2\xd5\xd3\xd8",
        b"\xf2\xd5\xd3\xd8\n",
        Some(("Русь", "Русь")),
    ),
    (
        Some("GB18030"),
        b"\xc8\xd5\xb1\xbe",
        b"\xc8\xd5\xb1\xbe\n",
        Some(("日本", "日本")),
    ),
    (
        Some("macintosh"),
        b"Ren\x8e",
        b"R\x8esum\x8e\n",
        Some(("René", "Résumé")),
    ),
    (Some("US-ASCII"), b"Ren\xe9", b"R\xe9sum\xe9\n", None),
    // a header that lies, and none at all
    (Some("UTF-8"), b"Ren\xe9", b"R\xe9sum\xe9\n", None),
    (
        Some("Shift_JIS"),
        b"Ren\xe9 M\xfcller",
        b"R\xe9sum\xe9\n",
        None,
    ),
    (None, b"Ren\xe9", b"R\xe9sum\xe9\n", None),
    (Some("x-nobody"), b"Ren\xe9", b"R\xe9sum\xe9\n", None),
];

/// `bytes` of a commit nobody can read, as a person is shown them.
fn shown(bytes: &[u8]) -> String {
    let byte = |byte: &u8| match byte.is_ascii() {
        true => char::from(*byte).to_string(),
        false => format!("\\x{byte:02X}"),
    };
    bytes.trim_ascii_end().iter().map(byte).collect()
}

/// `main` one commit past `side`'s parent, and `side`, a commit that says `said` in bytes of its own.
fn sided(said: &Said<'_>) -> (tempfile::TempDir, Repo, Sha) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "one\n");
    let first = repo.commit_all("first");
    repo.write("a.txt", "two\n");
    let changed = repo.commit_all("changed");
    let open = repo.open();
    let changed = open.find_commit(changed.parse::<gix::ObjectId>().unwrap());
    let changed = changed.unwrap();
    let mut commit: gix::objs::Commit = changed.decode().unwrap().try_into().unwrap();
    commit.author.name = "NAME".into();
    commit.encoding = said.0.map(|_| "CODE".into());
    commit.message = said.2.into();
    // gix writes no name with the sign of an address in it, which a letter may hold, and no empty encoding
    let mut bytes = Vec::new();
    commit.write_to(&mut bytes).unwrap();
    let mut put = |word: &[u8], text: &[u8]| {
        let at = bytes.windows(4).position(|at| at == word).unwrap();
        bytes.splice(at..at + 4, text.iter().copied());
    };
    put(b"NAME", said.1);
    if let Some(name) = said.0 {
        put(b"CODE", name.as_bytes());
    }
    let side = open.objects.write_buf(gix::objs::Kind::Commit, &bytes);
    let side = side.unwrap().to_string();
    repo.branch("side", &side);
    repo.set_ref("refs/heads/main", &first);
    Gix::default()
        .reset(
            &place(&repo),
            &Sha::new(first.as_str()),
            "main",
            ResetMode::Hard,
        )
        .unwrap();
    repo.write("b.txt", "b\n");
    repo.stage(&["b.txt"]);
    repo.commit("main work");
    (dir, repo, Sha::new(side))
}

/// The author, the encoding and the message of `HEAD`, as the object has them.
fn head(repo: &Repo) -> (String, Option<String>, String) {
    let open = repo.open();
    let commit = open.head_commit().unwrap();
    let commit = commit.decode().unwrap();
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    (
        text(commit.author().unwrap().name),
        commit.encoding.map(|name| text(name)),
        text(commit.message),
    )
}

#[test]
fn a_pick_takes_the_letters_or_nothing_moves() {
    for said in &SAID {
        let (_dir, repo, side) = sided(said);
        let place = place(&repo);
        let before = (repo.sha("HEAD"), Gix::default().status(&place).unwrap());
        let picked = Gix::default().pick(&place, &side, false, Picking::Recorded);
        match said.3 {
            Some((who, subject)) => {
                assert!(picked.unwrap().sha.is_some());
                assert_eq!(head(&repo), (who.into(), None, format!("{subject}\n")));
                // and the draft of one that records nothing
                let (_dir, repo, side) = sided(said);
                let staged =
                    Gix::default().pick(&super::place(&repo), &side, false, Picking::Staged);
                staged.unwrap();
                let draft = std::fs::read_to_string(repo.git_dir().join("MERGE_MSG")).unwrap();
                assert_eq!(draft, format!("{subject}\n"));
            }
            None => {
                let refused = picked.unwrap_err().0;
                let why = ["is not text in", "which cannot be read here"];
                assert!(why.iter().any(|why| refused.contains(why)), "{refused}");
                assert!(!refused.contains('\u{fffd}'), "{refused}");
                let after = (repo.sha("HEAD"), Gix::default().status(&place).unwrap());
                assert_eq!(after, before, "nothing moved");
                assert!(!repo.git_dir().join("CHERRY_PICK_HEAD").exists());
                // the way out it names: the changes alone, a draft of the message beside them
                let staged = Gix::default().pick(&place, &side, false, Picking::Staged);
                staged.unwrap();
                let draft = std::fs::read_to_string(repo.git_dir().join("MERGE_MSG")).unwrap();
                assert_eq!(draft, shown(said.2) + "\n");
            }
        }
    }
}

#[test]
fn a_revert_and_a_reused_message_take_the_letters_or_are_refused() {
    for said in &SAID {
        let (_dir, repo, side) = sided(said);
        let place = place(&repo);
        let git = Gix::default();
        let message = git.message(&place, &side);
        let author = git.hold_index(&place).unwrap().planned(&Recording {
            allow_empty: true,
            author_of: Some(side.clone()),
        });
        match said.3 {
            Some((who, subject)) => {
                assert_eq!(message.unwrap(), format!("{subject}\n"));
                assert_eq!(author.unwrap().author.name, who);
            }
            None => assert!(message.is_err() && author.is_err()),
        }
        repo.set_ref("refs/heads/main", side.as_str());
        git.reset(&place, &side, "side", ResetMode::Hard).unwrap();
        let reverted = git.pick(&place, &side, true, Picking::Recorded);
        match said.3 {
            Some((_, subject)) => {
                assert!(reverted.unwrap().sha.is_some());
                let made = head(&repo).2;
                assert!(
                    made.starts_with(&format!("Revert \"{subject}\"\n")),
                    "{made}"
                );
            }
            None => {
                assert!(reverted.is_err());
                assert_eq!(repo.sha("HEAD"), side.as_str(), "nothing is recorded");
                assert!(
                    git.status(&place).unwrap().entries.is_empty(),
                    "nothing moved"
                );
            }
        }
    }
}

/// The sets of ISO 646, and the signs of ASCII each has another letter for, `@` not asked: as git's iconv reads them.
const SETS: [(&str, &str); 29] = [
    ("ISO646-BASIC:1983", "#$[\\]^`{|}~"),
    ("ISO646-CA", "[\\]^`{|}~"),
    ("ISO646-CA2", "[\\]^`{|}~"),
    ("ISO646-CN", "$~"),
    ("ISO646-CU", "$[\\^{|}~"),
    ("ISO646-DE", "[\\]{|}~"),
    ("DIN_66003", "[\\]{|}~"),
    ("ISO646-DK", "[\\]{|}"),
    ("ISO646-ES", "#[\\]{|}"),
    ("ISO646-ES2", "[\\]^{|}~"),
    ("ISO646-FR", "#[\\]`{|}~"),
    ("ISO646-FR1", "#[\\]{|}~"),
    ("ISO646-GB", "#~"),
    ("ISO646-HU", "$[\\]`{|}~"),
    ("ISO646-IRV:1983", "$~"),
    ("ISO646-IT", "#[\\]`{|}~"),
    ("ISO646-JP", "\\~"),
    ("ISO646-JP-OCR-B", "[\\]`~"),
    ("ISO646-KR", "\\"),
    ("ISO646-NO", "[\\]{|}~"),
    ("ISO646-NO2", "#[\\]{|}~"),
    ("ISO646-PT", "[\\]{|}~"),
    ("ISO646-PT2", "[\\]{|}~"),
    ("ISO646-SE2", "$[\\]^`{|}~"),
    ("ISO646-YU", "[\\]^`{|}~"),
    // ASCII by its names
    ("ISO646-US", ""),
    ("US-ASCII", ""),
    ("ascii", ""),
    ("ANSI_X3.4-1968", ""),
];

/// A sign that a set has another letter for is refused, and `#` and `$`, which half of them leave, are taken where they are left. A
/// mark of ISO 2022 is no letter of ASCII: the bytes are what git records.
#[test]
fn a_sign_is_refused_where_its_set_has_another_letter_for_it() {
    let (_dir, repo, side) = sided(&(Some("NAMED"), b"a", b"a? b\n", None));
    let objects = git2::Repository::open(repo.git_dir()).unwrap();
    let odb = objects.odb().unwrap();
    let commit = odb.read(side.as_str().parse().unwrap()).unwrap();
    let commit = String::from_utf8(commit.data().to_vec()).unwrap();
    let mut wrong = Vec::new();
    for (named, other) in SETS {
        let signs = "#$[\\]^`{|}~".chars().map(String::from);
        let marks = ["\u{1b}(0qq", "\u{1b}$BF", "\u{e}"].map(String::from);
        for text in signs.chain(marks) {
            let bytes = commit.replace("NAMED", named).replace("a? b", &text);
            let sha = odb.write(git2::ObjectType::Commit, bytes.as_bytes());
            let read = Gix::default().message(&place(&repo), &Sha::new(sha.unwrap().to_string()));
            let settled = ["#", "$"].contains(&&text[..]) || other.is_empty();
            let refused = text.chars().any(|sign| other.contains(sign));
            if refused && read.is_ok() || settled && !refused && read != Ok(format!("{text}\n")) {
                wrong.push(format!("{named} {text:?}: {}", read.is_ok()));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Only the message is taken by a revert: an author nobody can read does not refuse it.
#[test]
fn a_revert_needs_the_message_alone() {
    let said = |header| (header, &b"Ren\xe9"[..], &b"plain\n"[..], None);
    for header in [None, Some("x-nobody"), Some("Shift_JIS")] {
        let (_dir, repo, side) = sided(&said(header));
        let (git, at) = (Gix::default(), place(&repo));
        repo.set_ref("refs/heads/main", side.as_str());
        git.reset(&at, &side, "side", ResetMode::Hard).unwrap();
        git.pick(&at, &side, true, Picking::Recorded).unwrap();
        assert!(head(&repo).2.starts_with("Revert \"plain\"\n"));
    }
}

#[test]
fn a_log_a_stash_and_a_squash_say_the_letters() {
    for said in &SAID {
        let (_dir, repo, side) = sided(said);
        let place = place(&repo);
        let git = Gix::default();
        let bytes = (shown(said.1), shown(said.2));
        let (who, subject) = said.3.unwrap_or((&bytes.0, &bytes.1));
        let query = |grep: Option<&str>| LogQuery {
            tips: vec![side.clone()],
            max: Some(1),
            grep: grep.map(Into::into),
            ..LogQuery::default()
        };
        let log = git.log(&place, &query(None)).unwrap();
        let found = &log.commits[0];
        assert_eq!(
            (found.author.name.as_str(), found.subject.as_str()),
            (who, subject)
        );
        // what a person greps for is what the log says
        let sign = |c: char| match c.is_ascii_punctuation() && !"<>".contains(c) {
            true => format!("\\{c}"),
            false => c.to_string(),
        };
        let grep: String = subject.chars().map(sign).collect();
        assert_eq!(
            git.log(&place, &query(Some(&grep))).unwrap().commits.len(),
            1,
            "{grep:?}"
        );
        let merging = Merging {
            name: "side".into(),
            message: "x".into(),
            squash: true,
            ..Merging::default()
        };
        git.merge(&place, &side, &merging).unwrap();
        let squash = std::fs::read_to_string(repo.git_dir().join("SQUASH_MSG")).unwrap();
        assert!(squash.contains(&format!("Author: {who} <")), "{squash}");
        assert!(squash.contains(&format!("    {subject}\n")), "{squash}");
        repo.set_ref("refs/heads/main", side.as_str());
        git.reset(&place, &side, "side", ResetMode::Hard).unwrap();
        repo.write("a.txt", "mine\n");
        git.stash_push(&place, None, false).unwrap().unwrap();
        let label = &git.stashes(&place).unwrap()[0].message;
        assert!(label.ends_with(&format!(" {subject}")), "{label}");
    }
}

/// git labels a stash with the bytes of its commit's subject: the list, a pop and a drop of one read them.
#[test]
fn a_stash_labelled_in_bytes_that_are_no_text_is_listed_and_popped() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "one\n");
    repo.commit_all("first");
    let place = place(&repo);
    let git = Gix::default();
    repo.write("a.txt", "mine\n");
    git.stash_push(&place, Some("LABEL"), false)
        .unwrap()
        .unwrap();
    let log = repo.git_dir().join("logs/refs/stash");
    let text = std::fs::read(&log).unwrap();
    let at = text.windows(5).position(|word| word == b"LABEL").unwrap();
    let text = [&text[..at], b"R\xe9sum\xe9", &text[at + 5..]].concat();
    std::fs::write(&log, text).unwrap();
    let label = &git.stashes(&place).unwrap()[0].message;
    assert_eq!(label, "On main: R\\xE9sum\\xE9");
    git.stash_pop(&place, 0).unwrap();
    let back = std::fs::read_to_string(repo.dir().join("a.txt")).unwrap();
    assert_eq!(back, "mine\n");
}

/// A name of the configuration that is no UTF-8 is read in the encoding git writes this repository's commits in; with
/// none, no commit says it was made by somebody else.
#[test]
fn who_commits_is_read_in_the_encoding_of_the_repository_or_refused() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::init(dir.path());
    repo.write("a.txt", "one\n");
    repo.commit_all("first");
    let place = place(&repo);
    let git = Gix::default();
    let config = repo.git_dir().join("config");
    let plain = std::fs::read(&config).unwrap();
    let says = |name: &[u8], more: &[u8]| {
        let who = [b"\n[user]\n\temail = r@x\n\tname = ", name, b"\n"].concat();
        std::fs::write(&config, [&plain, &who[..], more].concat()).unwrap();
    };
    let named = |more: &[u8]| says(b"Ren\xe9", more);
    let recording = Recording {
        allow_empty: true,
        author_of: None,
    };
    named(b"");
    let refused = git.hold_index(&place).unwrap().planned(&recording);
    let refused = refused.unwrap_err().0;
    assert!(refused.contains("i18n.commitEncoding"), "{refused}");
    repo.write("a.txt", "mine\n");
    assert!(git.stash_push(&place, None, false).is_err());
    let left = std::fs::read_to_string(repo.dir().join("a.txt")).unwrap();
    assert_eq!(left, "mine\n", "the changes stand");
    named(b"[i18n]\n\tcommitEncoding = ISO-8859-1\n");
    let held = git.hold_index(&place).unwrap();
    let planned = held.planned(&recording).unwrap();
    assert_eq!(planned.author.name, "René");
    held.commit("x", &planned).unwrap();
    assert_eq!(head(&repo).0, "René");
    git.stash_push(&place, None, false).unwrap().unwrap();
    // letters in ASCII bytes are not what they look like
    let planned = || git.hold_index(&place).unwrap().planned(&recording);
    says(
        b"\x1b$B>.NS\x1b(B",
        b"[i18n]\n\tcommitEncoding = ISO-2022-JP\n",
    );
    assert_eq!(planned().unwrap().author.name, "小林");
    says(b"\"~{VPND~}\"", b"[i18n]\n\tcommitEncoding = HZ\n");
    assert!(planned().unwrap_err().0.contains("i18n.commitEncoding"));
    says(b"\"a~b\"", b"[i18n]\n\tcommitEncoding = HZ\n");
    assert_eq!(planned().unwrap().author.name, "a~b");
}
