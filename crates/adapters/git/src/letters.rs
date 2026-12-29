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

/// Names of ISO-2022-JP, and of those that add letters to it: a text without these is one of ISO-2022-JP.
const JAPANESE: [&[u8]; 3] = [b"iso-2022-jp", b"iso2022-jp", b"cp5022"];

/// How the text of a commit, or another text of this repository, is read.
#[derive(Clone, Copy)]
pub(crate) enum Letters {
    Utf8,
    /// An encoding no commit can be in: only what is ASCII is read.
    Never,
    By(&'static Encoding),
    /// An encoding nobody here can read, where ASCII bytes may be letters: what has none, as this tells, is read as it is.
    Apart(fn(&[u8]) -> bool),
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
        let japanese = JAPANESE.iter().any(|name| label.starts_with(name));
        let encoding = Encoding::for_label(if japanese { JAPANESE[0] } else { label })?;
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
        encoding(commit).map_or(Letters::Utf8, |named| Self::claimed(named, commit))
    }

    /// Those of `text`, which is said to be in the encoding `named`.
    fn claimed(named: &BStr, text: &[u8]) -> Self {
        let good = |letters: &Self| letters.read(text).is_some();
        match Self::known(named) {
            Some(Letters::Never) => Letters::Never,
            Some(known) if good(&known) => known,
            // ASCII is good UTF-8 whatever its bytes say
            _ if text.is_ascii() => Letters::Apart(apart(named)),
            Some(known) if !good(&Letters::Utf8) => known,
            _ => Letters::Utf8,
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
            Letters::Apart(other) => {
                return bytes
                    .to_str()
                    .ok()
                    .filter(|_| !other(bytes))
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

/// Whether ASCII bytes hold a letter that is not the one they look like, in the encoding `named`. A name nobody knows is asked
/// for the marks of ISO 2022, which no plain text has.
fn apart(named: &BStr) -> fn(&[u8]) -> bool {
    let label = named.trim().to_ascii_lowercase();
    match &label[..] {
        [b'h', b'z', ..] => in_hz,
        b"c99" | b"java" => |text| {
            let hex =
                |text: &[u8], n| text.len() >= n && text[..n].iter().all(u8::is_ascii_hexdigit);
            (text.find_iter(b"\\u").any(|at| hex(&text[at + 2..], 4)))
                || text.find_iter(b"\\U").any(|at| hex(&text[at + 2..], 8))
        },
        b"ascii" | b"us-ascii" | b"ansi_x3.4-1968" => |_| false,
        b"din_66003" => national(b"de"),
        name => name.strip_prefix(b"iso646-").map_or(shifted, national),
    }
}

/// Whether a text has one of the signs of ASCII that a `set` of ISO 646 has a letter of its country for, and in doubt the sets
/// like it. `@` is one in many, but every address has it.
fn national(set: &[u8]) -> fn(&[u8]) -> bool {
    match set {
        b"us" => |_| false,
        b"gb" => |text| text.find_byteset(b"#~").is_some(),
        b"cn" | b"irv:1983" => |text| text.find_byteset(b"$~").is_some(),
        b"jp" | b"kr" => |text| text.find_byteset(b"\\~").is_some(),
        b"de" | b"dk" | b"no" | b"pt" | b"pt2" => |text| text.find_byteset(b"[\\]{|}~").is_some(),
        b"ca" | b"ca2" | b"es2" | b"jp-ocr-b" | b"yu" => {
            |text| text.find_byteset(b"[\\]^`{|}~").is_some()
        }
        b"es" | b"fr" | b"fr1" | b"it" | b"no2" => {
            |text| text.find_byteset(b"#[\\]^`{|}~").is_some()
        }
        b"cu" | b"hu" | b"se2" => |text| text.find_byteset(b"$[\\]^`{|}~").is_some(),
        _ => |text| text.find_byteset(b"#$[\\]^`{|}~").is_some(),
    }
}

/// Whether `text` goes over to other letters as ISO 2022 does: `ESC` and `$`, `.` or `(`, but for `ESC ( B`, the way back to
/// ASCII, or a shift. A terminal's colours, `ESC [`, are none.
fn shifted(text: &[u8]) -> bool {
    text.contains(&0x0e)
        || (text.split_str(b"\x1b").skip(1)).any(|after| {
            matches!(after, [b'$' | b'.', ..]) || matches!(after, [b'(', to, ..] if *to != b'B')
        })
}

/// Whether `text` is one of HZ and says something else than its bytes: letters of GB 2312 between `~{` and `~}`, or a `~~`.
fn in_hz(text: &[u8]) -> bool {
    let (mut rest, mut other) = (text, false);
    while let Some(at) = rest.find_byte(b'~') {
        other = true;
        rest = match &rest[at + 1..] {
            [b'~' | b'\n', after @ ..] => after,
            [b'{', after @ ..] => {
                let letters = |pair: &&[u8]| matches!(pair, [0x21..=0x77, 0x21..=0x7e]);
                let end = 2 * after.chunks(2).take_while(letters).count();
                match after[end..].strip_prefix(b"~}") {
                    Some(after) => after,
                    None => return false,
                }
            }
            _ => return false,
        };
    }
    other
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
    let letters = Letters::of(&whole(commit));
    let text = letters.read(bytes);
    text.map(Cow::into_owned).ok_or_else(|| {
        let name = encoding(commit.raw_header_bytes());
        let name = name.map(|name| shown(name));
        let why = match (name, letters) {
            (Some(name), Letters::Apart(_)) => {
                format!("is in {name}, the encoding it names, which cannot be read here")
            }
            (Some(name), _) => format!("is not text in {name}, the encoding it names"),
            (None, _) => "is not text in UTF-8, and it names no other encoding".into(),
        };
        GitError(format!(
            "the author or the message of {} {why}: a commit that takes it over would not be what it says. Take its changes \
             alone, with specforge git cherry-pick --no-commit or specforge git revert --no-commit, and commit them with a \
             message of your own",
            &commit.id().to_string()[..7],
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
    let named = config.string("i18n.commitEncoding");
    let named = named.as_deref();
    let text = match named {
        // letters may be written in ASCII bytes
        Some(named) if bytes.is_ascii() => Letters::claimed(named, bytes).read(bytes),
        _ => (Letters::Utf8.read(bytes)).or_else(|| Letters::known(named?)?.read(bytes)),
    };
    text.map(Cow::into_owned).ok_or_else(|| {
        failed(
            &format!("read {what}"),
            &"it is not UTF-8 text, nor text that can be read here in the encoding i18n.commitEncoding names",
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

    /// RR25-02: an encoding may write its letters in ASCII bytes, so a text that is good UTF-8 is not always what it says. What
    /// has such a letter is read or refused, by every name of the class; what has none is what it looks like.
    #[test]
    fn letters_written_in_ascii_bytes_are_read_or_refused() {
        const KR: &[u8] = b"\x1b$)C\x0eGQ19>n\x0f";
        const CN: &[u8] = b"\x1b$)A\x0eVPND\x0f";
        const JP: &[u8] = b"\x1b$BF|K\\\x1b(B";
        const JP_2: &[u8] = b"R\x1b.A\x1bNisum\x1bNi";
        const HZ: &[u8] = b"~{VPND~}";
        let read = |name: &str, bytes: &[u8]| {
            let commit = commit(Some(name), bytes);
            let letters = Letters::of(&commit);
            assert_eq!(letters.read(b"a <a@x>").as_deref(), Some("a <a@x>"));
            letters.read(bytes).map(std::borrow::Cow::into_owned)
        };
        const JPS: [&str; 7] = [
            "ISO-2022-JP",
            "csISO2022JP",
            "ISO2022-JP",
            "ISO-2022-JP-1",
            "ISO-2022-JP-2",
            "ISO-2022-JP-2004",
            "CP50221",
        ];
        for name in JPS {
            assert_eq!(read(name, JP).as_deref(), Some("日本"), "{name}");
            assert_eq!(read(name, JP_2), None, "{name}");
            assert_eq!(read(name, b"\x1b$(OF|K\\\x1b(B"), None, "{name}");
        }
        let mut taken = JPS.to_vec();
        for (names, bytes) in [
            (&["ISO-2022-KR", "csISO2022KR", "ISO2022-KR"][..], KR),
            (&["ISO-2022-CN", "ISO-2022-CN-EXT", "iso2022-cn"], CN),
            (&["CTEXT", "x-nobody"], KR),
            (&["HZ", "HZ-GB-2312", "hz-gb2312", "HZ8"], HZ),
            (&["HZ"], b"a~~b"),
            (&["C99", "JAVA"], b"R\\u00e9"),
            (&["C99"], b"\\U000000e9"),
            (&["ISO646-DE", "DIN_66003"], b"[rger"),
            (&["ISO646-FR"], b"{t{"),
        ] {
            for name in names {
                assert_eq!(read(name, bytes), None, "{name}");
            }
            taken.extend(names);
        }
        for name in taken {
            for text in [
                "plain",
                "a + b",
                "c++ +-",
                "R+AOk-",
                "中 ~{VPND~}",
                "é \\u00e9",
                "é [\x1b[31m",
            ] {
                let taken = read(name, text.as_bytes());
                assert_eq!(taken.as_deref(), Some(text), "{name}");
            }
            // signs that begin no letter of an encoding with shifts
            for text in [
                "HEAD~1 a~b ~{x",
                "~{abc~}",
                "\\n #1",
                "\x1b[31mred\x1b(B\x1b[m",
            ] {
                if !name.starts_with("ISO646") && name != "DIN_66003" {
                    let taken = read(name, text.as_bytes());
                    assert_eq!(taken.as_deref(), Some(text), "{name}");
                }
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
