//! A count a doc states, read as a test holds it (WR-D01's rule: a number in prose comes from a source a test checks,
//! or it leaves the prose). A statement is matched with its whitespace flattened, so a line break does not hide it; a
//! count is written in digits or, up to twenty, in words, as the doc writes it.

#![allow(dead_code, reason = "each test binary uses some of it")]

/// The English words for the counts a doc states in words, by value.
#[rustfmt::skip]
const WORDS: [&str; 21] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty",
];

pub fn word(n: usize) -> &'static str {
    WORDS
        .get(n)
        .copied()
        .unwrap_or_else(|| panic!("no word for {n}"))
}

/// `word(n)` with its first letter upper case, as a sentence starts it.
pub fn capital(n: usize) -> String {
    let w = word(n);
    w[..1].to_uppercase() + &w[1..]
}

/// `n` with a comma between each group of three digits, as the docs write a large count (`4,339`).
pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `text` with every run of whitespace one space, so a statement reads the same wherever its lines break.
pub fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Each `(doc, text, statements)`: every statement stands in the text, flattened. Fails naming each one that does not.
pub fn assert_stated(places: &[(&str, &str, Vec<String>)]) {
    let mut missing = Vec::new();
    for (doc, text, statements) in places {
        let text = flat(text);
        missing.extend(
            statements
                .iter()
                .filter(|s| !text.contains(s.as_str()))
                .map(|s| format!("{doc}: \"{s}\"")),
        );
    }
    assert!(
        missing.is_empty(),
        "stated nowhere:\n{}",
        missing.join("\n")
    );
}
