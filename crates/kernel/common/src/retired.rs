//! The seven starter extensions v1.8 retired (ADR 0394) and the fate of each: what replaces it, if anything, and
//! why. The one host list: the load (E028), `add`, `init` and the settings command (E028), the peer rule's E027 and
//! W166 read it here, so a project that still names one is told it was retired, and never sent to install it. The
//! gate's X3 row keeps its own list of the names, and a gate test holds the two equal.

/// The scope every retired extension was published under; each name is joined to it at run time.
const SCOPE: &str = "@specforge/";

/// One retired extension: its bare name, what replaces it, and why, in the words its help says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetiredExtension {
    /// The name after the scope.
    pub name: &'static str,
    /// The extension that holds what it held now, when one does.
    pub replaced_by: Option<&'static str>,
    /// Why, as the help says it.
    pub why: &'static str,
}

/// The seven, in ADR 0394's order. Their fates: software's requirements convert to `@gsd/core` requirements (D1,
/// D4, D21); governance's invariants are `@gsd/core` requirements (D20); formal's kinds were dropped (D2); a
/// `@gsd/core` roadmap holds product's milestones and phases (D1); testing's coverage analysis retired and a test
/// runner pack needs no peer (D5, D20); cargo-test and vitest are the `@rust/test` and `@javascript/vitest` runner
/// packs (D10, D20).
pub const RETIRED_EXTENSIONS: [RetiredExtension; 7] = [
    RetiredExtension {
        name: "software",
        replaced_by: Some("@gsd/core"),
        why: "its requirements are @gsd/core requirements now",
    },
    RetiredExtension {
        name: "governance",
        replaced_by: Some("@gsd/core"),
        why: "an invariant is a @gsd/core requirement now",
    },
    RetiredExtension {
        name: "formal",
        replaced_by: None,
        why: "its five kinds were dropped, and no extension holds them",
    },
    RetiredExtension {
        name: "product",
        replaced_by: Some("@gsd/core"),
        why: "a @gsd/core roadmap holds its milestones and phases now",
    },
    RetiredExtension {
        name: "testing",
        replaced_by: None,
        why: "the coverage analysis retired with it, and a test runner pack (@rust/test, @javascript/vitest) needs no peer",
    },
    RetiredExtension {
        name: "cargo-test",
        replaced_by: Some("@rust/test"),
        why: "the Rust test runner pack",
    },
    RetiredExtension {
        name: "vitest",
        replaced_by: Some("@javascript/vitest"),
        why: "the vitest test runner pack",
    },
];

/// The retired extension `package` names (its scoped name, as specforge.json, a peer or a typed specifier writes
/// it), if it is one.
pub fn retired_extension(package: &str) -> Option<&'static RetiredExtension> {
    let name = package.strip_prefix(SCOPE)?;
    RETIRED_EXTENSIONS
        .iter()
        .find(|retired| retired.name == name)
}

impl RetiredExtension {
    /// Its scoped package name.
    pub fn package(&self) -> String {
        format!("{SCOPE}{}", self.name)
    }

    /// What every surface says of it (E028).
    pub fn message(&self) -> String {
        format!(
            "extension '{}' was retired in v1.8 (ADR 0394)",
            self.package()
        )
    }

    /// The help of the `specforge.json` entry `entry` that enables it (its name, or a `.wasm` file entry declaring
    /// it): the one edit to make. The replacement's own required peers are named by `check` after the edit (E027).
    pub fn edit(&self, entry: &str) -> String {
        match self.replaced_by {
            Some(replacement) => format!(
                "edit specforge.json: remove \"{entry}\" from \"extensions\" and add \"{replacement}\" there if it is \
                 not there yet, with the peers it requires, which check then names ({})",
                self.why
            ),
            None => format!(
                "edit specforge.json: remove \"{entry}\" from \"extensions\" ({})",
                self.why
            ),
        }
    }

    /// The help of a name typed on the command line: what to enable instead, if anything.
    pub fn instead(&self) -> String {
        match self.replaced_by {
            Some(replacement) => format!("enable \"{replacement}\" instead ({})", self.why),
            None => format!("nothing replaces it ({})", self.why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retired_name_is_read_from_its_scoped_name_only() {
        let software = RETIRED_EXTENSIONS[0];
        assert_eq!(
            retired_extension(&software.package()),
            Some(&RETIRED_EXTENSIONS[0])
        );
        assert_eq!(retired_extension(software.name), None);
        assert_eq!(retired_extension("@gsd/core"), None);
        assert_eq!(retired_extension(&format!("{}x", software.package())), None);
    }

    #[test]
    fn each_help_names_the_edit_or_the_replacement_and_never_the_add_command() {
        let add = ["specforge", "add"].join(" ");
        for retired in RETIRED_EXTENSIONS {
            let package = retired.package();
            assert_eq!(
                retired.message(),
                format!("extension '{package}' was retired in v1.8 (ADR 0394)")
            );
            assert!(
                retired
                    .edit(&package)
                    .starts_with(&format!("edit specforge.json: remove \"{package}\""))
            );
            assert!(
                retired
                    .edit("old.wasm")
                    .starts_with("edit specforge.json: remove \"old.wasm\"")
            );
            if retired.replaced_by.is_some() {
                assert!(
                    retired
                        .edit(&package)
                        .contains("with the peers it requires"),
                    "{}",
                    retired.edit(&package)
                );
            }
            for help in [retired.edit(&package), retired.instead()] {
                assert!(help.contains(retired.why), "{help}");
                assert!(!help.contains(&add), "{help}");
                if let Some(replacement) = retired.replaced_by {
                    assert!(help.contains(&format!("\"{replacement}\"")), "{help}");
                }
            }
        }
    }
}
