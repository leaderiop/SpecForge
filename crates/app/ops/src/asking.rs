//! Who can be asked to consent to what an operation would otherwise refuse (ADR 0110): a publisher key
//! change (add, update), an extension's capability (a collector's command among them) or a root outside the
//! project (ADR 0335 D2.4). The surface decides once per command and
//! hands the value to the operation; the operation, or the adapter it calls, puts each question to it.

/// Where the key a package is expected to be signed with comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedFrom {
    /// The user's pin in their known-keys store.
    UserPin,
    /// The key the project's `specforge.lock` records.
    Lock,
}

/// One question an operation puts to whoever can answer.
#[derive(Debug, Clone, Copy)]
pub enum Question<'q> {
    /// A signed package's publisher key is not the one expected for its name (add, update).
    KeyChange {
        /// The package's name.
        package: &'q str,
        /// The key expected for it.
        expected: &'q str,
        /// The key it is signed with.
        offered: &'q str,
        /// Where `expected` comes from.
        from: ExpectedFrom,
    },
    /// An extension's capability needs this machine's approval (ADR 0335 D2.4).
    Capability {
        /// The extension that declares it.
        extension: &'q str,
        /// Its scope name.
        scope: &'q str,
        /// What it allows, in one line (`process cargo test`, `http GET crates.io`).
        summary: &'q str,
        /// Why the extension says it needs it.
        why: &'q str,
        /// The project it is approved for.
        project: &'q str,
        /// A process capability's command, as declared (`{report}` unexpanded), with what it is given: its environment,
        /// its filter and the config file it reads (ADR 0348 D3), whose text a person approves with it.
        command: Option<&'q specforge_protocol_types::ProcessScope>,
        /// The files of the collectors that run that command (D-36(1)): what fills its placeholders, and what is replaced.
        runs: &'q [specforge_effects::CollectorRun],
    },
    /// A named root resolves outside the project and needs this machine's approval.
    Root {
        /// Its name in `specforge.json` `roots`.
        name: &'q str,
        /// Its canonical target.
        target: &'q str,
        /// The project it is approved for.
        project: &'q str,
    },
}

/// Whoever answers: the CLI's terminal, a test's script. Called only for a question nothing else settled.
pub trait Asker {
    /// Yes or no.
    fn answer(&self, question: &Question<'_>) -> bool;
}

/// Who can be asked, given once to an operation.
#[derive(Clone, Copy)]
pub enum Asking<'a> {
    /// Every question is answered yes, and nobody is asked (`--yes`, for CI).
    Yes,
    /// Nobody can answer: every question is no (MCP, `--format json`, stdin that is no terminal).
    Nobody,
    /// Each question is put to the asker.
    Ask(&'a dyn Asker),
}

impl<'a> Asking<'a> {
    /// The one rule (ADR 0101 D1): `assume_yes` wins; else the asker, when someone can answer; else nobody.
    #[must_use]
    pub fn of(assume_yes: bool, asker: Option<&'a dyn Asker>) -> Self {
        match (assume_yes, asker) {
            (true, _) => Self::Yes,
            (false, Some(asker)) => Self::Ask(asker),
            (false, None) => Self::Nobody,
        }
    }

    /// The answer to `question`: yes, no, or the asker's.
    #[must_use]
    pub fn answers(&self, question: &Question<'_>) -> bool {
        match self {
            Self::Yes => true,
            Self::Nobody => false,
            Self::Ask(asker) => asker.answer(question),
        }
    }
}

impl std::fmt::Debug for Asking<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Yes => "Yes",
            Self::Nobody => "Nobody",
            Self::Ask(_) => "Ask",
        })
    }
}

/// A scripted asker for tests.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use super::{Asker, ExpectedFrom, Question};
    use std::cell::RefCell;

    /// An asker that gives one answer to every question and records each question asked.
    pub struct Scripted {
        answer: bool,
        asked: RefCell<Vec<Asked>>,
    }

    /// A question as [`Scripted`] recorded it (owned).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Asked {
        /// A publisher key change.
        KeyChange {
            /// The package's name.
            package: String,
            /// The key expected for it.
            expected: String,
            /// The key it is signed with.
            offered: String,
            /// Where `expected` comes from.
            from: ExpectedFrom,
        },
        /// An extension's capability.
        Capability {
            /// The extension that declares it.
            extension: String,
            /// Its scope name.
            scope: String,
        },
        /// A root outside the project.
        Root {
            /// Its name.
            name: String,
            /// Its canonical target.
            target: String,
        },
    }

    impl Scripted {
        /// An asker that answers `answer` to everything.
        #[must_use]
        pub fn answering(answer: bool) -> Self {
            Self {
                answer,
                asked: RefCell::new(Vec::new()),
            }
        }

        /// Every question put so far, in order.
        #[must_use]
        pub fn asked(&self) -> Vec<Asked> {
            self.asked.borrow().clone()
        }
    }

    impl Asker for Scripted {
        fn answer(&self, question: &Question<'_>) -> bool {
            self.asked.borrow_mut().push(match *question {
                Question::KeyChange {
                    package,
                    expected,
                    offered,
                    from,
                } => Asked::KeyChange {
                    package: package.to_string(),
                    expected: expected.to_string(),
                    offered: offered.to_string(),
                    from,
                },
                Question::Capability {
                    extension, scope, ..
                } => Asked::Capability {
                    extension: extension.to_string(),
                    scope: scope.to_string(),
                },
                Question::Root { name, target, .. } => Asked::Root {
                    name: name.to_string(),
                    target: target.to_string(),
                },
            });
            self.answer
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Asked, Scripted};
    use super::*;

    fn key_change() -> Question<'static> {
        Question::KeyChange {
            package: "@x/a",
            expected: "k1",
            offered: "k2",
            from: ExpectedFrom::UserPin,
        }
    }

    #[test]
    fn asking_of_is_yes_then_the_asker_then_nobody() {
        let asker = Scripted::answering(false);

        assert_eq!(format!("{:?}", Asking::of(true, Some(&asker))), "Yes");
        assert_eq!(format!("{:?}", Asking::of(true, None)), "Yes");
        assert_eq!(format!("{:?}", Asking::of(false, Some(&asker))), "Ask");
        assert_eq!(format!("{:?}", Asking::of(false, None)), "Nobody");
    }

    #[test]
    fn yes_and_nobody_answer_without_asking() {
        let held = Scripted::answering(true);

        assert!(Asking::Yes.answers(&key_change()));
        assert!(!Asking::Nobody.answers(&key_change()));
        assert!(held.asked().is_empty());
    }

    #[test]
    fn an_asker_is_put_each_question_and_its_answer_is_the_answer() {
        let scripted = Scripted::answering(false);
        let asking = Asking::Ask(&scripted);

        assert!(!asking.answers(&key_change()));
        assert!(!asking.answers(&Question::Capability {
            extension: "@rust/test",
            scope: "tests",
            summary: "process cargo test",
            why: "run the tests",
            project: "/p",
            command: None,
            runs: &[],
        }));

        assert_eq!(
            scripted.asked(),
            vec![
                Asked::KeyChange {
                    package: "@x/a".to_string(),
                    expected: "k1".to_string(),
                    offered: "k2".to_string(),
                    from: ExpectedFrom::UserPin,
                },
                Asked::Capability {
                    extension: "@rust/test".to_string(),
                    scope: "tests".to_string(),
                },
            ]
        );
        assert!(Asking::Ask(&Scripted::answering(true)).answers(&key_change()));
    }
}
