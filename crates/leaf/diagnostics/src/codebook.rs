//! The code book: the static catalog plus the loaded extensions' own
//! catalogs (their `codes` category). Every surface that titles, explains or
//! links a code reads it (ADR 0286).

use crate::extension::CodeMisuse;
use crate::namespace::{CodeRef, FIRST_PARTY, code_namespace, is_local_code};
use crate::{Level, lookup, retired};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// One code an extension catalogs. `local` is the code without its
/// namespace (`E101`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionCode {
    pub local: String,
    pub title: String,
    pub explanation: String,
    /// An absolute `http(s)` URL, when the extension documents the code.
    pub docs: Option<String>,
    /// This machine decides a finding of it, not the project (`CodeDescriptor.machine`, ADR 0337 D7).
    pub machine: bool,
    /// The owner state a finding of it speaks in, `complete` or `pending` (`CodeDescriptor.reported_while`, ADR
    /// 0363), as the registry admitted it; `None` in either state.
    pub reported_while: Option<String>,
    /// A later step of the authoring settles a finding of it (`CodeDescriptor.settled_later`, ADR 0385).
    pub settled_later: bool,
    /// The collected fact kinds it judges (`CodeDescriptor.facts`, ADR 0389): empty for a code about authored entities.
    pub facts: Vec<String>,
}

/// Two loaded extensions share one code namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedNamespace {
    pub namespace: String,
    /// The extension that owns the namespace (the first added).
    pub owner: String,
    /// The extension that was refused.
    pub other: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Owned {
    extension: String,
    codes: BTreeMap<String, ExtensionCode>,
}

/// Every code the host can describe. `Codebook::default()` reads the static
/// catalog only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Codebook {
    namespaces: BTreeMap<String, Owned>,
}

/// What a code book says about one code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described<'a> {
    /// The code as it prints.
    pub code: Cow<'a, str>,
    pub title: &'a str,
    /// `"core"`, a `@specforge/*` builtin, or the extension that owns the
    /// namespace.
    pub owner: &'a str,
    pub level: Level,
    pub explanation: &'a str,
    /// The page that documents the code: the `docs/diagnostics.md` anchor of
    /// a static code, the declared URL of an extension's, else none.
    pub docs: Option<Cow<'a, str>>,
}

/// The level a local code's letter states.
pub fn letter_level(local: &str) -> Option<Level> {
    match local.as_bytes().first()? {
        b'E' => Some(Level::Error),
        b'W' => Some(Level::Warning),
        b'I' => Some(Level::Info),
        _ => None,
    }
}

impl Codebook {
    /// Add `extension`'s catalog. A first-party extension has no namespace
    /// and adds nothing (its codes are in the static catalog). The first
    /// extension of a namespace owns it.
    pub fn add(
        &mut self,
        extension: &str,
        codes: Vec<ExtensionCode>,
    ) -> Result<(), SharedNamespace> {
        let Some(namespace) = code_namespace(extension) else {
            return Ok(());
        };
        let owned = self.namespaces.entry(namespace.clone()).or_default();
        if owned.extension.is_empty() {
            owned.extension = extension.to_string();
        } else if owned.extension != extension {
            return Err(SharedNamespace {
                namespace,
                owner: owned.extension.clone(),
                other: extension.to_string(),
            });
        }
        for code in codes {
            owned.codes.insert(code.local.to_uppercase(), code);
        }
        Ok(())
    }

    fn owned_by(&self, extension: &str) -> Option<&Owned> {
        let owned = self.namespaces.get(&code_namespace(extension)?)?;
        (owned.extension == extension).then_some(owned)
    }

    /// The entry that describes a diagnostic of `code` (any case) reported by
    /// `origin` (the extension that reported it; `None` when the host asks,
    /// as `explain` does): a static entry for the host or its owner, an
    /// extension's own entry for the owner of the code's namespace. A code an
    /// extension squats (W150) is not described by another's entry.
    pub fn describes(&self, code: &str, origin: Option<&str>) -> Option<Described<'_>> {
        let parsed = CodeRef::parse(code);
        let Some(namespace) = parsed.namespace else {
            let entry = lookup(code)?;
            if origin.is_some_and(|extension| entry.owner != extension) {
                return None;
            }
            return Some(Described {
                code: Cow::Borrowed(entry.code),
                title: entry.title,
                owner: entry.owner,
                level: entry.level,
                explanation: entry.explanation,
                docs: Some(Cow::Owned(entry.docs_href())),
            });
        };
        let namespace = namespace.to_lowercase();
        let owned = self.namespaces.get(&namespace)?;
        if origin.is_some_and(|extension| owned.extension != extension) {
            return None;
        }
        let local = parsed.local.to_uppercase();
        let entry = owned.codes.get(&local)?;
        Some(Described {
            code: Cow::Owned(format!("{namespace}/{local}")),
            title: &entry.title,
            owner: &owned.extension,
            level: letter_level(&local)?,
            explanation: &entry.explanation,
            docs: entry.docs.as_deref().map(Cow::Borrowed),
        })
    }

    /// Whether extension `extension` may report `code` at `level`.
    ///
    /// - A first-party extension reports only the static catalog's codes it
    ///   owns, at their catalogued level (at any level for an `A###` code,
    ///   whose pass sets it); core's or another owner's code is
    ///   [`CodeMisuse::NotItsCode`], a retired one [`CodeMisuse::Retired`], a
    ///   code the catalog lacks [`CodeMisuse::Uncatalogued`].
    /// - Any other extension reports a local code (`[EWI]` and three digits,
    ///   no `/`; [`CodeMisuse::NotALocalCode`]) its own catalog lists
    ///   ([`CodeMisuse::Uncatalogued`]), at the level its letter states
    ///   ([`CodeMisuse::PrefixContradictsLevel`]). Its code never reaches
    ///   core's or another extension's: the host prints it under its
    ///   namespace.
    pub fn check(&self, extension: &str, code: &str, level: Level) -> Result<(), CodeMisuse> {
        if extension.starts_with(FIRST_PARTY) {
            return first_party(extension, code, level);
        }
        if !is_local_code(code) {
            return Err(CodeMisuse::NotALocalCode);
        }
        if !self.catalogued(extension, code) {
            return Err(CodeMisuse::Uncatalogued);
        }
        match letter_level(code) {
            Some(letter) if letter == level => Ok(()),
            _ => Err(CodeMisuse::PrefixContradictsLevel),
        }
    }

    /// Whether a finding of `code` that `extension` reports is decided by this machine, not the project (ADR 0337
    /// D7): a first-party extension's own catalogued code's `machine` marker, another's own catalog entry's.
    pub fn machine(&self, extension: &str, code: &str) -> bool {
        if extension.starts_with(FIRST_PARTY) {
            return lookup(code).is_some_and(|entry| entry.owner == extension && entry.machine);
        }
        self.owned_by(extension)
            .and_then(|owned| owned.codes.get(&code.to_uppercase()))
            .is_some_and(|entry| entry.machine)
    }

    /// Whether a later step of the authoring settles a finding of `code` that `extension` reports (ADR 0385): its own
    /// catalog entry declares it. E080 then excuses the finding on a write that creates its subject, or under it, and
    /// alters nothing held there. A first-party extension declares no `codes`, and another extension's entry is not
    /// its own, so neither has one.
    pub fn settled_later(&self, extension: &str, code: &str) -> bool {
        self.owned_by(extension)
            .and_then(|owned| owned.codes.get(&code.to_uppercase()))
            .is_some_and(|entry| entry.settled_later)
    }

    /// Whether `code` (as it prints, `gsd.security/E101`), which `extension` reported, is a rule of `extension`'s own
    /// about authored entities (ADR 0392): `code` is in `extension`'s namespace, `extension`'s own catalog lists it,
    /// and that entry judges no collected fact kind (`ExtensionCode.facts`, ADR 0389). An importing command's plan
    /// writes such an error and refuses every other: a first-party code (bare), a code no catalog of `extension`'s
    /// lists, and one that judges a record against the facts collected from the tree, such as `code/E101` (a
    /// reference naming no collected fact).
    pub fn authored_rule(&self, extension: &str, code: &str) -> bool {
        let CodeRef {
            namespace: Some(namespace),
            local,
        } = CodeRef::parse(code)
        else {
            return false;
        };
        code_namespace(extension).is_some_and(|own| own.eq_ignore_ascii_case(namespace))
            && self
                .owned_by(extension)
                .and_then(|owned| owned.codes.get(&local.to_uppercase()))
                .is_some_and(|entry| entry.facts.is_empty())
    }

    /// Whether a finding of `code` that `extension` reports speaks on an entity whose owner is `pending` (ADR 0363):
    /// always, unless the extension's own catalog entry names the owner state its findings wait for, then only in
    /// that state. A first-party extension's code waits for none.
    pub fn speaks(&self, extension: &str, code: &str, pending: bool) -> bool {
        match self.reported_while(extension, code) {
            Some("complete") => !pending,
            Some("pending") => pending,
            _ => true,
        }
    }

    /// Whether a finding of `code` that `extension` reports waits for an owner state (ADR 0363).
    pub fn waits(&self, extension: &str, code: &str) -> bool {
        self.reported_while(extension, code).is_some()
    }

    fn reported_while(&self, extension: &str, code: &str) -> Option<&str> {
        self.owned_by(extension)?
            .codes
            .get(&code.to_uppercase())?
            .reported_while
            .as_deref()
    }

    /// Whether `extension`'s own catalog lists `local`. False for a
    /// first-party extension (it declares no `codes`) and for an extension
    /// that does not own its namespace.
    pub fn catalogued(&self, extension: &str, local: &str) -> bool {
        is_local_code(local)
            && self
                .owned_by(extension)
                .is_some_and(|owned| owned.codes.contains_key(&local.to_uppercase()))
    }

    /// Whether `code` is `extension`'s own, for a setting that gates or raises it: a first-party extension's in the
    /// static catalog, another's in its catalog.
    pub fn owns(&self, extension: &str, code: &str) -> bool {
        if extension.starts_with(FIRST_PARTY) {
            return lookup(code).is_some_and(|entry| entry.owner == extension);
        }
        self.catalogued(extension, code)
    }

    /// The qualified forms (`gsd/W304`) of a bare `local` code that loaded
    /// extensions catalog, namespace by namespace: what a bare code asked
    /// for most likely meant.
    pub fn qualified(&self, local: &str) -> Vec<String> {
        let local = local.to_uppercase();
        self.namespaces
            .iter()
            .filter(|(_, owned)| owned.codes.contains_key(&local))
            .map(|(namespace, _)| format!("{namespace}/{local}"))
            .collect()
    }

    /// The qualified codes (`code/W104`) of every namespace whose entry judges one of the collected kinds `lost` and
    /// none of the kinds `answered` (`ExtensionCode.facts`, ADR 0389), sorted and unique: the codes no finding can speak
    /// for when no collector answers `lost` and a collector still answers each of `answered`. A code that also judges a
    /// kind still answered keeps judging it, so it is not one of them.
    pub fn switched_off(&self, lost: &[String], answered: &[String]) -> Vec<String> {
        let mut off: Vec<String> = self
            .namespaces
            .iter()
            .flat_map(|(namespace, owned)| {
                owned
                    .codes
                    .iter()
                    .filter(|(_, entry)| {
                        entry.facts.iter().any(|kind| lost.contains(kind))
                            && !entry.facts.iter().any(|kind| answered.contains(kind))
                    })
                    .map(move |(local, _)| format!("{namespace}/{local}"))
            })
            .collect();
        off.sort();
        off.dedup();
        off
    }

    /// The level a diagnostic of `code` (as it prints: `gsd/W304`, `E001`)
    /// is reported at: a static entry's catalogued level (`None` for `A###`,
    /// whose pass sets it), a namespaced code's letter when its namespace's
    /// owner catalogues it, else `None`.
    pub fn letter(&self, code: &str) -> Option<Level> {
        match CodeRef::parse(code).namespace {
            None => match lookup(code)?.level {
                Level::SetByPass => None,
                level => Some(level),
            },
            Some(_) => self.describes(code, None).map(|described| described.level),
        }
    }
}

/// The static catalog's verdict on a `@specforge/*` extension reporting `code`.
fn first_party(extension: &str, code: &str, level: Level) -> Result<(), CodeMisuse> {
    if let Some(entry) = lookup(code) {
        if entry.owner != extension {
            return Err(CodeMisuse::NotItsCode {
                owner: entry.owner,
                title: entry.title,
            });
        }
        return match entry.level {
            Level::SetByPass => Ok(()),
            catalogued if catalogued == level => Ok(()),
            catalogued => Err(CodeMisuse::WrongLevel { catalogued }),
        };
    }
    match retired(code) {
        Some(replaced_by) => Err(CodeMisuse::Retired { replaced_by }),
        None => Err(CodeMisuse::Uncatalogued),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use specforge_test_macros::test as specforge_test;

    fn book(extension: &str, codes: &[&str]) -> Codebook {
        let mut book = Codebook::default();
        let entries = codes
            .iter()
            .map(|code| ExtensionCode {
                local: (*code).into(),
                title: "t".into(),
                explanation: "e".into(),
                docs: None,
                machine: false,
                reported_while: None,
                settled_later: false,
                facts: Vec::new(),
            })
            .collect();
        book.add(extension, entries).unwrap();
        book
    }

    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_core_code_is_not_a_first_party_extensions() {
        let none = Codebook::default();
        let misuse = none
            .check("@specforge/checks", "E001", Level::Error)
            .unwrap_err();
        assert_eq!(
            misuse,
            CodeMisuse::NotItsCode {
                owner: "core",
                title: "Parse error"
            }
        );
        let text = misuse.to_string();
        assert!(text.contains("core owns"), "{text}");
        assert!(text.contains("Parse error"), "{text}");
        // A first-party name that owns no code is refused another owner's.
        let other = none
            .check("@specforge/sample", "W176", Level::Warning)
            .unwrap_err();
        assert!(
            other.to_string().contains("@specforge/checks owns"),
            "{other}"
        );
    }

    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_first_party_extensions_own_code_at_its_level_is_accepted() {
        let none = Codebook::default();
        assert_eq!(
            none.check("@specforge/checks", "W176", Level::Warning),
            Ok(())
        );
        assert_eq!(
            none.check("@specforge/checks", "E016", Level::Error),
            Ok(())
        );
    }

    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_first_party_code_at_another_level_is_refused() {
        let misuse = Codebook::default()
            .check("@specforge/checks", "W176", Level::Error)
            .unwrap_err();
        assert_eq!(
            misuse,
            CodeMisuse::WrongLevel {
                catalogued: Level::Warning
            }
        );
        assert!(misuse.to_string().contains("warning"), "{misuse}");
    }

    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_graded_code_accepts_any_level() {
        // The coverage crate's A-codes are graded by its pass.
        let entry = lookup("A001").expect("A001 is catalogued");
        assert_eq!(entry.level, Level::SetByPass);
        for level in [Level::Error, Level::Warning, Level::Info] {
            assert_eq!(
                Codebook::default().check(entry.owner, "A001", level),
                Ok(()),
                "{level:?}"
            );
        }
    }

    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_retired_code_is_refused_to_a_first_party_extension() {
        let none = Codebook::default();
        assert_eq!(
            none.check("@specforge/checks", "E047", Level::Error),
            Err(CodeMisuse::Retired {
                replaced_by: Some("W139")
            })
        );
        assert_eq!(
            none.check("@specforge/checks", "W024", Level::Warning),
            Err(CodeMisuse::Retired { replaced_by: None })
        );
    }

    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_first_party_uncatalogued_code_is_refused() {
        let none = Codebook::default();
        for code in ["W500", "W950"] {
            assert_eq!(
                none.check("@specforge/checks", code, Level::Warning),
                Err(CodeMisuse::Uncatalogued),
                "{code}"
            );
        }
    }

    // Flips K10-D3: an extension owns its whole number space, `E101` and `E001` included.
    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_third_party_extension_owns_its_whole_number_space() {
        let gsd = book("@gsd/core", &["E101", "E001"]);
        assert_eq!(gsd.check("@gsd/core", "E101", Level::Error), Ok(()));
        // Its own `E001`, never core's: the host prints it `gsd/E001`.
        assert_eq!(gsd.check("@gsd/core", "E001", Level::Error), Ok(()));
        assert_eq!(
            gsd.check("@gsd/core", "E102", Level::Error),
            Err(CodeMisuse::Uncatalogued)
        );
        assert_eq!(
            gsd.check("@gsd/core", "gsd/E101", Level::Error),
            Err(CodeMisuse::NotALocalCode)
        );
        for code in ["", "A001", "e101", "E1011", "X101"] {
            assert_eq!(
                gsd.check("@gsd/core", code, Level::Error),
                Err(CodeMisuse::NotALocalCode),
                "{code:?}"
            );
        }
        // Another extension's catalog is not this one's.
        assert_eq!(
            gsd.check("@acme/x", "E101", Level::Error),
            Err(CodeMisuse::Uncatalogued)
        );
    }

    #[specforge_test(requirement = "INVARIANT-017")]
    fn a_third_party_letter_states_its_level() {
        let acme = book("@acme/x", &["W950", "E950", "I950"]);
        for (code, level) in [
            ("W950", Level::Error),
            ("E950", Level::Info),
            ("I950", Level::Warning),
        ] {
            assert_eq!(
                acme.check("@acme/x", code, level),
                Err(CodeMisuse::PrefixContradictsLevel),
                "{code}"
            );
        }
        assert_eq!(acme.check("@acme/x", "W950", Level::Warning), Ok(()));
    }

    #[test]
    fn machine_reads_the_owners_own_entry() {
        let mut book = book("@acme/links", &["W900"]);
        book.add(
            "@acme/links",
            vec![ExtensionCode {
                local: "W901".into(),
                title: "t".into(),
                explanation: "e".into(),
                docs: None,
                machine: true,
                reported_while: None,
                settled_later: false,
                facts: Vec::new(),
            }],
        )
        .unwrap();
        assert!(
            book.machine("@acme/links", "w901"),
            "its own entry marks it"
        );
        assert!(!book.machine("@acme/links", "W900"));
        assert!(
            !book.machine("@acme/other", "W901"),
            "not the owner of the namespace"
        );
        // A first-party extension reads the static catalog, and only its own entries.
        assert!(!book.machine("@specforge/checks", "I206"), "I206 is core's");
    }

    #[test]
    fn a_code_that_waits_speaks_only_in_its_owner_state() {
        let mut book = book("@acme/links", &["W900"]);
        let waiting = |local: &str, state: &str| ExtensionCode {
            local: local.into(),
            title: "t".into(),
            explanation: "e".into(),
            docs: None,
            machine: false,
            reported_while: Some(state.into()),
            settled_later: false,
            facts: Vec::new(),
        };
        book.add(
            "@acme/links",
            vec![waiting("E901", "complete"), waiting("E902", "pending")],
        )
        .unwrap();
        for pending in [false, true] {
            assert!(book.speaks("@acme/links", "W900", pending), "{pending}");
        }
        assert!(book.speaks("@acme/links", "e901", false));
        assert!(!book.speaks("@acme/links", "E901", true));
        assert!(book.speaks("@acme/links", "E902", true));
        assert!(!book.speaks("@acme/links", "E902", false));
        assert!(book.waits("@acme/links", "E901") && !book.waits("@acme/links", "W900"));
        assert!(
            !book.waits("@acme/other", "E901"),
            "another extension's entry"
        );
    }

    #[test]
    fn settled_later_reads_the_owners_own_entry() {
        let mut book = book("@acme/plans", &["W900"]);
        book.add(
            "@acme/plans",
            vec![ExtensionCode {
                local: "E901".into(),
                title: "t".into(),
                explanation: "e".into(),
                docs: None,
                machine: false,
                reported_while: None,
                settled_later: true,
                facts: Vec::new(),
            }],
        )
        .unwrap();
        assert!(book.settled_later("@acme/plans", "e901"), "its own entry");
        assert!(!book.settled_later("@acme/plans", "W900"), "not declared");
        assert!(!book.settled_later("@acme/plans", "E902"), "not catalogued");
        assert!(
            !book.settled_later("@acme/other", "E901"),
            "not the owner of the namespace"
        );
        assert!(
            !book.settled_later("@specforge/checks", "I206"),
            "a first-party extension declares none"
        );
    }

    #[test]
    fn an_authored_rule_is_the_reporters_own_catalogued_code_judging_no_fact() {
        let mut book = book("@gsd/security", &["E101"]);
        book.add(
            "@code/core",
            vec![ExtensionCode {
                local: "E101".into(),
                title: "t".into(),
                explanation: "e".into(),
                docs: None,
                machine: false,
                reported_while: None,
                settled_later: false,
                facts: vec!["test".into()],
            }],
        )
        .unwrap();
        assert!(book.authored_rule("@gsd/security", "gsd.security/E101"));
        assert!(
            !book.authored_rule("@code/core", "code/E101"),
            "it judges collected facts"
        );
        assert!(
            !book.authored_rule("@gsd/security", "gsd.security/E102"),
            "not catalogued"
        );
        assert!(
            !book.authored_rule("@gsd/security", "code/E101"),
            "another namespace's code"
        );
        assert!(
            !book.authored_rule("@gsd/security", "E101"),
            "a bare code is first party"
        );
        assert!(
            !book.authored_rule("@specforge/checks", "E016"),
            "a first-party extension's code"
        );
    }

    #[test]
    fn switched_off_lists_the_qualified_codes_about_a_lost_kind_sorted_and_unique() {
        let judging = |local: &str, facts: &[&str]| ExtensionCode {
            local: local.into(),
            title: "t".into(),
            explanation: "e".into(),
            docs: None,
            machine: false,
            reported_while: None,
            settled_later: false,
            facts: facts.iter().map(|kind| kind.to_string()).collect(),
        };
        let mut book = Codebook::default();
        book.add(
            "@code/core",
            vec![
                judging("W105", &["static_finding"]),
                judging("W104", &["coverage", "api_item"]),
                judging("E101", &[]),
            ],
        )
        .unwrap();
        book.add("@acme/cov", vec![judging("W900", &["coverage"])])
            .unwrap();
        let kinds =
            |kinds: &[&str]| -> Vec<String> { kinds.iter().map(|k| k.to_string()).collect() };
        assert_eq!(
            book.switched_off(&kinds(&["coverage"]), &[]),
            ["acme.cov/W900", "code/W104"]
        );
        assert_eq!(
            book.switched_off(&kinds(&["coverage", "api_item"]), &[]),
            ["acme.cov/W900", "code/W104"],
            "a code judging two of the kinds comes once"
        );
        assert!(
            book.switched_off(&kinds(&["vulnerability"]), &[])
                .is_empty()
        );
        assert!(book.switched_off(&[], &[]).is_empty());
        // W104 also judges api_item, which a collector still answers: it is still judged.
        assert_eq!(
            book.switched_off(&kinds(&["coverage"]), &kinds(&["api_item"])),
            ["acme.cov/W900"]
        );
        assert!(
            book.switched_off(&kinds(&["coverage"]), &kinds(&["coverage"]))
                .is_empty()
        );
    }

    #[test]
    fn a_first_party_extension_owns_only_the_static_catalogs_codes_it_is_owner_of() {
        let book = Codebook::default();
        assert!(book.owns("@specforge/checks", "W176"));
        assert!(!book.owns("@specforge/checks", "E001"));
        assert!(!book.owns("@specforge/sample", "W176"));
        assert!(!book.owns("@specforge/checks", "W999"));
    }
}
