//! The lexer's slot reader against the grammar over text a user could type mid-edit (ADR 0283).

use proptest::test_runner::TestRunner;
use specforge_parser::lex::{form_starts, lex, runs_into_text};
use specforge_parser::testing::{edited_corpus, property_config};
use specforge_test_macros::test as specforge_test;
use tree_sitter_specforge::kind;

#[specforge_test(requirement = "FEATURE-123")]
fn the_lexer_agrees_with_the_grammar_on_every_edited_form() {
    let checked = std::cell::Cell::new(0usize);
    // The edited files parsed, and those where at least one leaf was checked.
    let cases = std::cell::Cell::new(0usize);
    let reached = std::cell::Cell::new(0usize);
    let mut runner = TestRunner::new(property_config());
    let result = runner.run(&edited_corpus(), |case| {
        let text = &case.edited;
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_specforge::LANGUAGE.into())
            .unwrap();
        let Some(tree) = parser.parse(text, None) else {
            return Ok(());
        };
        let lexemes = lex(text);
        let by_start: std::collections::HashMap<usize, _> =
            lexemes.iter().map(|l| (l.start, l)).collect();
        let starts: std::collections::HashSet<usize> = form_starts(text, &lexemes)
            .into_iter()
            .map(|i| lexemes[i].start)
            .collect();
        cases.set(cases.get() + 1);
        let before = checked.get();
        let mut cursor = tree.root_node().walk();
        for form in tree.root_node().children(&mut cursor) {
            // A form with an ERROR or MISSING node is the recovery's, not the grammar's reading, and what
            // follows it may pair strings differently: the lexer's string pairing after a broken form is not
            // what this test holds it to.
            // Recovery leaves stray tokens among the forms: anything that is no top-level form ends the walk.
            let is_form = matches!(
                form.kind(),
                kind::COMMENT
                    | kind::USE_IMPORT
                    | kind::PUB_USE_IMPORT
                    | kind::SPEC_BLOCK
                    | kind::REF_INLINE
                    | kind::REF_FULL
                    | kind::DEFINE_BLOCK
                    | kind::UNION_BLOCK
                    | kind::ENTITY_BLOCK
            );
            if !is_form || form.is_error() || form.has_error() || form.is_missing() {
                break;
            }
            // The lexer reads a form's header only where its one rule starts a form (ADR 0038 D6): the first
            // lexeme of a line that reads a whole header. An edit that joins `}decision D-01 "T" {` onto one line,
            // or moves the `{` to the next, leaves a form the grammar reads and that rule does not, whose name is
            // then `D`, `-`, `01`. Not what this test holds them to; the body and the next form resync both.
            if form.kind() != kind::COMMENT && !starts.contains(&form.start_byte()) {
                continue;
            }
            let mut leaves = Vec::new();
            crate::lex::grammar_leaves(form, text, &mut leaves);
            // A string running across lines whose closing quote runs straight into text (`"""medium`) is where the
            // lexer deliberately reads half-typed text its own way, the pairing an unclosed quote shifts
            // (`runs_into_text`): neither it nor what follows it in its form is held to this test. Any other
            // string spanning lines, a closed `"""…"""` text most of all, the lexer closes where the grammar does.
            if leaves.iter().any(|(start, end, kind)| {
                kind.is_str() && text[*start..*end].contains('\n') && runs_into_text(text, *end)
            }) {
                continue;
            }
            // A non-ASCII byte beside a word is no part of the grammar's word and all of the lexer's (ADR 0038):
            // not what this test holds them to.
            let bytes = text.as_bytes();
            let ascii_around = |start: usize, end: usize| {
                bytes.get(end).is_none_or(u8::is_ascii)
                    && (start == 0 || bytes[start - 1].is_ascii())
            };
            for (start, end, kind) in leaves
                .into_iter()
                .filter(|(start, end, kind)| !kind.is_str() && ascii_around(*start, *end))
            {
                checked.set(checked.get() + 1);
                let found = by_start.get(&start).map(|l| (l.end, l.kind));
                proptest::prop_assert_eq!(
                    found,
                    Some((end, kind)),
                    "{:?} at {} lexed differently, in {:?}",
                    &text[start..end],
                    start,
                    &text[text.floor_char_boundary(start.saturating_sub(100))
                        ..text.ceil_char_boundary((end + 40).min(text.len()))]
                );
            }
        }
        if checked.get() > before {
            reached.set(reached.get() + 1);
        }
        Ok(())
    });
    if let Err(failure) = result {
        panic!("{failure}");
    }
    // A ratio, not a count: the fixed seed draws other files as the corpus grows, but most edited files must still
    // hold an intact form whose leaves are checked, or the walk checks nothing. 220 of 256 (85.9%) since a closed
    // `"""…"""` text no longer skips its form; 189 of 256 when it did, as most `@gsd/core` forms hold one.
    assert!(
        reached.get() * 10 >= cases.get() * 8,
        "only {} of {} edited files had a leaf checked ({} leaves)",
        reached.get(),
        cases.get(),
        checked.get()
    );
}
