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

/// `bytes` as a text of the encoding `named`, UTF-8 where a commit names none; none where they are no text of it.
fn read<'a>(bytes: &'a [u8], named: Option<&BStr>) -> Option<Cow<'a, str>> {
    let label = named.map_or(&b"utf-8"[..], |name| name.trim());
    let label = label.to_ascii_lowercase();
    let also = ALSO.iter().find(|(name, _)| *name == label);
    let label = also.map_or(&label[..], |(_, standard)| standard);
    let ascii = [&b"ascii"[..], b"us-ascii", b"ansi_x3.4-1968"].contains(&label);
    let encoding = match Encoding::for_label(label) {
        Some(encoding) if !ascii && !encoding.name().starts_with("UTF-16") => encoding,
        // nothing else is known of an encoding nobody knows, or that no commit can be in
        _ => {
            return bytes
                .to_str()
                .ok()
                .filter(|text| text.is_ascii())
                .map(Cow::Borrowed);
        }
    };
    // the Standard reads `iso-8859-1` and its like as the Windows page of the same letters, which differs in 32 controls
    let windows = [&b"125"[..], b"874"]
        .iter()
        .any(|page| label.contains_str(page));
    if windows || !encoding.name().starts_with("windows-") {
        return encoding.decode_without_bom_handling_and_without_replacement(bytes);
    }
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

/// `bytes` for a person to read: a byte that is no text of its encoding is written `\xE9`.
pub(crate) fn shown<'a>(bytes: &'a [u8], named: Option<&BStr>) -> Cow<'a, str> {
    read(bytes, named).unwrap_or_else(|| {
        let mut out = String::new();
        for chunk in bytes.utf8_chunks() {
            out.push_str(chunk.valid());
            out.extend(chunk.invalid().iter().map(|byte| format!("\\x{byte:02X}")));
        }
        Cow::Owned(out)
    })
}

/// What the line `name` of a commit's header says, `commit` its bytes from the first one.
fn line<'a>(commit: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let header = commit.lines().take_while(|line| !line.is_empty());
    let mut said = header.filter_map(|line| line.strip_prefix(name)?.strip_prefix(b" "));
    said.next()
}

/// The encoding a commit names, `commit` its bytes from the first one.
pub(crate) fn encoding(commit: &[u8]) -> Option<&BStr> {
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

/// `bytes` of `commit`, for a new commit to take.
pub(crate) fn taken(commit: &git2::Commit<'_>, bytes: &[u8]) -> Result<String, GitError> {
    let name = encoding(commit.raw_header_bytes());
    read(bytes, name).map(Cow::into_owned).ok_or_else(|| {
        GitError(format!(
            "the author or the message of {} is not text in {}, {}: a commit that takes it over would not be what it says. \
             Take its changes alone, with specforge git cherry-pick --no-commit or specforge git revert --no-commit, and \
             commit them with a message of your own",
            &commit.id().to_string()[..7],
            name.map_or("UTF-8".into(), |name| shown(name, None)),
            match name {
                Some(_) => "the encoding it names",
                None => "and it names no other encoding",
            },
        ))
    })
}

/// `bytes` of `commit`, for a person to read.
pub(crate) fn told(commit: &git2::Commit<'_>, bytes: &[u8]) -> String {
    shown(bytes, encoding(commit.raw_header_bytes())).into_owned()
}

/// `bytes` of this repository's own (`what`: a name of the configuration, a message git left): UTF-8, or the encoding
/// git writes this repository's commits in.
pub(crate) fn own(repo: &gix::Repository, bytes: &[u8], what: &str) -> Result<String, GitError> {
    let config = repo.config_snapshot();
    let coded = config.string("i18n.commitEncoding");
    let text = read(bytes, None).or_else(|| read(bytes, Some(coded.as_deref()?)));
    text.map(Cow::into_owned).ok_or_else(|| {
        failed(
            &format!("read {what}"),
            &"it is not UTF-8 text, nor text in the encoding i18n.commitEncoding names",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{read, shown};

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
        ] {
            let read = read(bytes, name.map(Into::into));
            assert_eq!(read.as_deref(), text, "{name:?} {bytes:?}");
        }
    }

    #[test]
    fn what_cannot_be_read_is_shown_byte_by_byte() {
        assert_eq!(shown(b"R\xe9sum\xc3\xa9", None), "R\\xE9sumé");
        assert_eq!(shown(b"R\xe9sum\xe9", Some("latin1".into())), "Résumé");
    }
}
