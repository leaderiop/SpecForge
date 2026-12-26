//! A commit's author and message, in the encoding its header names. What a new commit takes of them is written in UTF-8,
//! as git writes it; what is no text of that encoding is refused there, and shown byte by byte (`\xE9`) where a person
//! reads it. No letter is ever put in the place of one that could not be read.

use std::borrow::Cow;

use gix::bstr::{BStr, ByteSlice as _};
use gix::filter::plumbing::encoding::Encoding;
use specforge_effects::git::GitError;

use crate::failed;

/// Names `iconv`, which git reads with, knows and the Encoding Standard does not.
const ALSO: [(&[u8], &[u8]); 8] = [
    (b"cp932", b"shift_jis"),
    (b"cp936", b"gbk"),
    (b"euccn", b"gbk"),
    (b"cp949", b"euc-kr"),
    (b"uhc", b"euc-kr"),
    (b"euckr", b"euc-kr"),
    (b"cp950", b"big5"),
    (b"eucjp", b"euc-jp"),
];

/// How the text of a commit, or another text of this repository, is read.
#[derive(Clone, Copy)]
pub(crate) enum Letters {
    Utf8,
    /// An encoding no commit can be in: only what is ASCII is read.
    Never,
    By(&'static Encoding),
    /// ISO-8859's and their like, which the Encoding Standard reads as the Windows page of the same letters.
    Page(&'static Encoding),
}

impl Letters {
    /// The encoding `named`; none for a name nobody knows, and for one that says only that a text is ASCII or is no text.
    fn known(named: &BStr) -> Option<Self> {
        let label = named.trim().to_ascii_lowercase();
        let also = ALSO.iter().find(|(name, _)| *name == label);
        let label = also.map_or(&label[..], |(_, standard)| standard);
        if [&b"ascii"[..], b"us-ascii", b"ansi_x3.4-1968"].contains(&label) {
            return None;
        }
        let encoding = Encoding::for_label(label)?;
        let windows = [&b"125"[..], b"874"]
            .iter()
            .any(|page| label.contains_str(page));
        Some(match encoding.name() {
            "UTF-8" => Letters::Utf8,
            // what the Standard has for a page that must not be read, and for bytes without letters
            "replacement" | "x-user-defined" => return None,
            name if name.starts_with("UTF-16") => Letters::Never,
            name if name.starts_with("windows-") && !windows => Letters::Page(encoding),
            _ => Letters::By(encoding),
        })
    }

    /// Those of `commit`, its bytes from the first one: what every part of it is read in. Its header only claims an encoding:
    /// as git, it is the commit's when the whole of it is a text of it, and else the bytes are UTF-8 when they are good
    /// UTF-8. Where they are neither, what the header names tells which part cannot be read.
    pub(crate) fn of(commit: &[u8]) -> Self {
        let Some(named) = encoding(commit).and_then(Self::known) else {
            return Letters::Utf8;
        };
        let good = |letters: Self| letters.read(commit).is_some();
        match !matches!(named, Letters::Never) && !good(named) && good(Letters::Utf8) {
            true => Letters::Utf8,
            false => named,
        }
    }

    /// `bytes` as a text; none where they are none in this encoding.
    fn read<'a>(self, bytes: &'a [u8]) -> Option<Cow<'a, str>> {
        let encoding = match self {
            Letters::Utf8 => return bytes.to_str().ok().map(Cow::Borrowed),
            Letters::Never => {
                return (bytes.to_str().ok())
                    .filter(|text| text.is_ascii())
                    .map(Cow::Borrowed);
            }
            Letters::By(encoding) => {
                return encoding.decode_without_bom_handling_and_without_replacement(bytes);
            }
            Letters::Page(encoding) => encoding,
        };
        // the two differ in 32 controls
        let control = |byte: &u8| (0x80..=0x9f).contains(byte);
        bytes
            .chunk_by(|a, b| control(a) == control(b))
            .map(|run| match control(&run[0]) {
                true => Some(run.iter().map(|byte| char::from(*byte)).collect()),
                false => encoding.decode_without_bom_handling_and_without_replacement(run),
            })
            .collect::<Option<String>>()
            .map(Cow::Owned)
    }

    /// `bytes` for a person to read: a byte that is no text of this encoding is written `\xE9`.
    pub(crate) fn shown<'a>(self, bytes: &'a [u8]) -> Cow<'a, str> {
        self.read(bytes).unwrap_or_else(|| {
            let mut out = String::new();
            for chunk in bytes.utf8_chunks() {
                out.push_str(chunk.valid());
                out.extend(chunk.invalid().iter().map(|byte| format!("\\x{byte:02X}")));
            }
            Cow::Owned(out)
        })
    }
}

/// What the line `name` of a commit's header says, `commit` its bytes from the first one.
fn line<'a>(commit: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let header = commit.lines().take_while(|line| !line.is_empty());
    let mut said = header.filter_map(|line| line.strip_prefix(name)?.strip_prefix(b" "));
    said.next()
}

/// The encoding a commit names, `commit` its bytes from the first one.
fn encoding(commit: &[u8]) -> Option<&BStr> {
    line(commit, b"encoding").map(BStr::new)
}

/// Who `commit` says wrote it, as its header has it: libgit2 takes signs off the ends of a name, a part of a letter in
/// some encodings.
pub(crate) fn author<'a>(commit: &'a git2::Commit<'_>) -> &'a [u8] {
    line(commit.raw_header_bytes(), b"author").unwrap_or_default()
}

/// The name and the address of a line that says who.
pub(crate) fn who(line: &str) -> (&str, &str) {
    let (name, rest) = line.split_once('<').unwrap_or((line, ""));
    let (address, _) = rest.split_once('>').unwrap_or((rest, ""));
    (name.trim(), address.trim())
}

/// The bytes of `commit`, whole.
fn whole(commit: &git2::Commit<'_>) -> Vec<u8> {
    [commit.raw_header_bytes(), b"\n", commit.message_raw_bytes()].concat()
}

/// `bytes` of `commit`, for a new commit to take.
pub(crate) fn taken(commit: &git2::Commit<'_>, bytes: &[u8]) -> Result<String, GitError> {
    let text = Letters::of(&whole(commit)).read(bytes);
    text.map(Cow::into_owned).ok_or_else(|| {
        let name = encoding(commit.raw_header_bytes());
        GitError(format!(
            "the author or the message of {} is not text in {}, {}: a commit that takes it over would not be what it says. \
             Take its changes alone, with specforge git cherry-pick --no-commit or specforge git revert --no-commit, and \
             commit them with a message of your own",
            &commit.id().to_string()[..7],
            name.map_or("UTF-8".into(), |name| shown(name)),
            match name {
                Some(_) => "the encoding it names",
                None => "and it names no other encoding",
            },
        ))
    })
}

/// `bytes` of `commit`, for a person to read.
pub(crate) fn told(commit: &git2::Commit<'_>, bytes: &[u8]) -> String {
    Letters::of(&whole(commit)).shown(bytes).into_owned()
}

/// `bytes` that name no encoding, for a person to read.
pub(crate) fn shown(bytes: &[u8]) -> Cow<'_, str> {
    Letters::Utf8.shown(bytes)
}

/// `bytes` of this repository's own (`what`: a name of the configuration, a message git left): UTF-8, or the encoding
/// git writes this repository's commits in.
pub(crate) fn own(repo: &gix::Repository, bytes: &[u8], what: &str) -> Result<String, GitError> {
    let config = repo.config_snapshot();
    let coded = config.string("i18n.commitEncoding");
    let coded = coded.as_deref().and_then(Letters::known);
    let text = (Letters::Utf8.read(bytes)).or_else(|| coded?.read(bytes));
    text.map(Cow::into_owned).ok_or_else(|| {
        failed(
            &format!("read {what}"),
            &"it is not UTF-8 text, nor text in the encoding i18n.commitEncoding names",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{Letters, shown};

    /// A commit that says `text`, and names an encoding.
    fn commit(named: Option<&str>, text: &[u8]) -> Vec<u8> {
        let named = named.map_or(String::new(), |name| format!("encoding {name}\n"));
        let header = format!("tree 0\nauthor a <a@x> 0 +0000\n{named}\n");
        [header.as_bytes(), text].concat()
    }

    #[test]
    fn a_text_is_read_in_the_encoding_it_names() {
        for (name, bytes, text) in [
            (None, "Résumé".as_bytes(), Some("Résumé")),
            (None, b"R\xe9sum\xe9", None),
            (Some("UTF-8"), b"R\xe9sum\xe9", None),
            (Some("ISO-8859-1"), b"R\xe9sum\xe9", Some("Résumé")),
            (Some(" latin1 "), b"R\xe9sum\xe9", Some("Résumé")),
            // a control of Latin-1 is a quotation mark on Windows
            (Some("ISO-8859-1"), b"\x93\xe9", Some("\u{93}é")),
            (
                Some("windows-1252"),
                b"\x93\xe9\x94",
                Some("\u{201c}é\u{201d}"),
            ),
            (Some("CP1252"), b"\x80", Some("€")),
            (Some("ISO-8859-15"), b"\xa4", Some("€")),
            (Some("Shift_JIS"), b"\x93\xfa\x96{", Some("日本")),
            (Some("CP932"), b"\x93\xfa\x96{", Some("日本")),
            (Some("eucJP"), b"\xc6\xfc\xcb\xdc", Some("日本")),
            (Some("ISO-2022-JP"), b"\x1b$BF|K\\\x1b(B", Some("日本")),
            (Some("Shift_JIS"), b"R\xe9", None),
            (Some("US-ASCII"), b"R\xe9", None),
            (Some("x-nobody"), b"R\xe9", None),
            (Some("x-nobody"), b"Re", Some("Re")),
            (Some("KOI8-R"), b"\xf2\xd5\xd3\xd8", Some("Русь")),
            (Some("GB18030"), b"\xc8\xd5\xb1\xbe", Some("日本")),
            (Some("macintosh"), b"R\x8esum\x8e", Some("Résumé")),
            // a UTF-16 commit is no text of UTF-8's
            (Some("UTF-16"), "Résumé".as_bytes(), None),
        ] {
            let read = Letters::of(&commit(name, bytes)).read(bytes);
            assert_eq!(read.as_deref(), text, "{name:?} {bytes:?}");
        }
    }

    /// RR24-04: a name nobody knows, one that is of no letters, and one the text is not in, over good UTF-8.
    #[test]
    fn a_name_is_a_claim_and_good_utf_8_is_taken() {
        for name in [
            "x-nobody",
            "",
            "US-ASCII",
            "646",
            "UTF-7",
            "UTF-32",
            "x-user-defined",
            "ISO-2022-KR",
            "HZ-GB-2312",
            "ISO-2022-CN",
            "ISO-2022-JP",
            "Shift_JIS",
            "EUC-JP",
            "EUC-KR",
            "Big5",
            "GBK",
            "GB18030",
            "windows-1253",
        ] {
            for text in ["日本語", "plain"] {
                let read = Letters::of(&commit(Some(name), text.as_bytes())).read(text.as_bytes());
                assert_eq!(read.as_deref(), Some(text), "{name}");
            }
        }
    }

    /// Settled on the whole commit, so no two parts of it are read in two encodings; one that is in none is not refused whole.
    #[test]
    fn every_part_of_a_commit_is_read_in_one_encoding() {
        // a text of Shift_JIS by itself, beside one that is not
        let utf_8 = commit(Some("Shift_JIS"), "日本語 Résumé".as_bytes());
        let read = Letters::of(&utf_8).read("Résumé".as_bytes());
        assert_eq!(read.as_deref(), Some("Résumé"));
        let neither = commit(Some("Shift_JIS"), b"\x93\xfa\x96{ R\xe9");
        assert_eq!(
            Letters::of(&neither).read(b"\x93\xfa\x96{").as_deref(),
            Some("日本")
        );
        assert_eq!(Letters::of(&neither).read(b"R\xe9"), None);
    }

    #[test]
    fn what_cannot_be_read_is_shown_byte_by_byte() {
        assert_eq!(shown(b"R\xe9sum\xc3\xa9"), "R\\xE9sumé");
        let commit = commit(Some("latin1"), b"R\xe9sum\xe9");
        assert_eq!(Letters::of(&commit).shown(b"R\xe9sum\xe9"), "Résumé");
    }
}
