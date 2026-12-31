//! `specforge extensions` / `specforge providers` and their MCP tools:
//! management operations over the project view (ADR 0015, "Management
//! operations"). Both read the config the compile read, from the view's
//! environment, never `specforge.json` again.

use crate::view::ProjectView;
use serde::Serialize;
use specforge_common::DiagnosticList;
use specforge_common::remedy::Data;
use specforge_common::remedy::printable;
use specforge_common::shape::Shape;
use std::collections::BTreeSet;

pub use super::Status;

/// One extension as both surfaces print it (`McpExtensionInfo`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct ExtensionInfo {
    pub name: Data<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<Data<String>>,
    /// `builtin`, the lock entry's source, `file:<path>` or `unknown`.
    pub source: Data<String>,
    pub status: Status,
    /// The entity kinds it contributes, sorted.
    pub entity_kinds: Vec<Data<String>>,
    pub entity_count: usize,
    pub validation_rules: usize,
    /// The inputs its passes, commands, prompts, hooks and collectors declare (ADR 0293, ADR 0337 D2), each with what
    /// it asks for; absent while it declares none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<super::DeclaredRead>,
    /// The capabilities it declares (ADR 0335 D2.1), each with its scope; absent while it declares none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<super::DeclaredCapability>,
    /// The checkers it declares (ADR 0336); absent while it declares none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checkers: Vec<super::DeclaredChecker>,
}

/// One entry of the project's `specforge.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Shape)]
pub struct LockedExtension {
    pub name: Data<String>,
    pub version: Data<String>,
}

/// What `specforge extensions --format json` and `specforge.extensions`
/// print (`McpExtensionsResult`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct ExtensionsDocument {
    /// Sorted by name.
    pub extensions: Vec<ExtensionInfo>,
    /// How many extensions are listed.
    pub count: usize,
    /// The lock's entries, in lock order.
    pub lock_file_entries: Vec<LockedExtension>,
    /// The kinds of the graph's entities.
    pub entity_kinds_in_graph: BTreeSet<Data<String>>,
}

/// Every extension of the project ([`super::inventory`]), sorted by name,
/// with the entity kinds each registered (from the kind registry), how many
/// of the graph's entities use them, and its rule count; the lock's
/// entries; the kinds its graph uses: the document both surfaces print. The
/// lock is the view's ([`ProjectView::lock`]): none without a root.
pub fn list(view: &ProjectView) -> ExtensionsDocument {
    let kinds = view.registries().kinds();
    let extensions: Vec<ExtensionInfo> = super::inventory(view)
        .rows()
        .iter()
        .map(|extension| {
            let mut entity_kinds: Vec<String> = kinds
                .iter()
                .filter(|(_, entry)| entry.source_extension == extension.name)
                .map(|(kind, _)| kind.clone())
                .collect();
            entity_kinds.sort();
            let entity_count = super::entities_of(view.graph(), kinds, extension.name).count();
            // What the project wrote in `extensions` is listed masked where its shape is a credential.
            ExtensionInfo {
                name: specforge_common::remedy::Data(printable(extension.name).to_string()),
                version: extension.version().map(Data),
                source: specforge_common::remedy::Data(
                    printable(&extension.origin.source()).to_string(),
                ),
                status: extension.status,
                entity_kinds: entity_kinds.into_iter().map(Data).collect(),
                entity_count,
                validation_rules: extension
                    .declaration
                    .map_or(0, |d| d.validation_rules.len()),
                inputs: extension
                    .declaration
                    .map(super::declared_inputs)
                    .unwrap_or_default(),
                capabilities: extension
                    .declaration
                    .map(super::declared_capabilities)
                    .unwrap_or_default(),
                checkers: extension
                    .declaration
                    .map(super::declared_checkers)
                    .unwrap_or_default(),
            }
        })
        .collect();

    ExtensionsDocument {
        count: extensions.len(),
        extensions,
        lock_file_entries: view
            .lock()
            .entries()
            .iter()
            .map(|e| LockedExtension {
                name: specforge_common::remedy::Data(e.name.to_string()),
                version: specforge_common::remedy::Data(e.version.to_string()),
            })
            .collect(),
        entity_kinds_in_graph: view
            .graph()
            .nodes()
            .iter()
            .map(|n| n.kind.raw.to_string())
            .map(Data)
            .collect(),
    }
}

pub use specforge_project::providers::ProviderStatus;

/// The providers listing as both surfaces answer it (`McpProvidersResult`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct ProvidersDocument {
    pub providers: Vec<ProviderRow>,
    pub count: usize,
    pub diagnostics: DiagnosticList,
}

/// One configured provider.
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct ProviderRow {
    pub scheme: Data<String>,
    pub alias: Data<String>,
    pub extension: Data<String>,
    pub status: ProviderStatus,
}

/// The providers the view's environment registered when the project was
/// compiled, in declaration order (the first to declare a scheme wins it),
/// each with its status, and the diagnostics reading and registering them
/// produced (W118 for a malformed entry or an extension that is not loaded
/// or contributes no providers, E057 for a scheme declared twice): the
/// document both surfaces answer with. A provider's settings are the
/// environment's and are not listed. Never `specforge.json` again.
pub fn providers(view: &ProjectView) -> ProvidersDocument {
    let registered = view.env().providers();
    let providers: Vec<ProviderRow> = registered
        .iter()
        .map(|p| ProviderRow {
            // As specforge.json writes them, a credential's shape masked.
            scheme: specforge_common::remedy::Data(printable(&p.scheme).to_string()),
            alias: specforge_common::remedy::Data(printable(&p.alias).to_string()),
            extension: specforge_common::remedy::Data(printable(&p.extension).to_string()),
            status: p.status,
        })
        .collect();
    ProvidersDocument {
        count: providers.len(),
        providers,
        diagnostics: DiagnosticList::new(
            registered.diagnostics().cloned().collect(),
            view.registries().codes(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Viewed;
    use serde_json::json;
    use specforge_project::EnabledExtension;
    use specforge_project::testing::Assembled;
    use specforge_test_macros::test as specforge_test;

    #[specforge_test(requirement = "FEATURE-028")]
    #[specforge_test(requirement = "FEATURE-070")]
    fn the_listing_reads_the_config_from_the_view_not_from_disk() {
        let fixture = Assembled::new().config(&["@acme/missing@1.2.0"]);
        std::fs::write(
            fixture.root().join("specforge.json"),
            r#"{"extensions": ["@other/x@9.9.9"]}"#,
        )
        .unwrap();

        let listing = list(&fixture.view());

        let names: Vec<&str> = listing.extensions.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["@acme/missing"]);
        let missing = &listing.extensions[0];
        assert_eq!(missing.version.as_deref(), Some("1.2.0"));
        assert_eq!(missing.status, Status::NotLoaded);
        assert_eq!(missing.source, "unknown");
    }

    #[specforge_test(requirement = "FEATURE-028")]
    #[specforge_test(requirement = "FEATURE-070")]
    fn the_listing_reads_the_lock_the_compile_read_not_the_disk() {
        let fixture = Assembled::new().lock(&[("@acme/locked", "1.0.0", "registry")]);
        // The file changed after the compile read it.
        std::fs::remove_file(specforge_installed::lock_path(fixture.root())).unwrap();

        let listing = list(&fixture.view());

        assert_eq!(
            listing.lock_file_entries,
            [LockedExtension {
                name: "@acme/locked".into(),
                version: "1.0.0".into()
            }]
        );
    }

    #[specforge_test(requirement = "FEATURE-028")]
    fn a_file_entry_is_listed_with_its_file_origin() {
        let fixture = Assembled::new()
            .enabled(vec![EnabledExtension {
                entry: "greet.wasm".into(),
                name: "@sdk/greet".into(),
                origin: specforge_installed::Origin::File {
                    path: "greet.wasm".into(),
                },
                provenance: None,
                loaded: true,
                failure: None,
                warnings: Vec::new(),
            }])
            .declarations(vec![Assembled::declaration("@sdk/greet", "0.1.0")]);

        let listing = list(&fixture.view());

        assert_eq!(listing.extensions.len(), 1, "{listing:?}");
        let greet = &listing.extensions[0];
        assert_eq!(greet.name, "@sdk/greet");
        assert_eq!(greet.source, "file:greet.wasm");
        assert_eq!(greet.status, Status::Loaded);
        assert_eq!(greet.version.as_deref(), Some("0.1.0"));
    }

    #[test]
    fn the_listing_names_each_declared_read() {
        use specforge_protocol_types::{CompilerPassDescriptor, FileRead, Input};
        let mut declaration = Assembled::declaration("@acme/reader", "1.0.0");
        declaration.passes = vec![CompilerPassDescriptor {
            name: "scan".into(),
            inputs: vec![Input::Files(FileRead {
                name: "env".into(),
                glob: Some(".env*".into()),
                text: true,
                ..Default::default()
            })],
            ..Default::default()
        }];
        let fixture = Assembled::new().declarations(vec![
            declaration,
            Assembled::declaration("@acme/quiet", "1.0.0"),
        ]);

        let listing = list(&fixture.view());

        let reads = |name: &str| {
            let row = listing.extensions.iter().find(|e| e.name == name).unwrap();
            row.inputs.iter().map(|r| r.line()).collect::<Vec<_>>()
        };
        assert_eq!(reads("@acme/reader"), ["pass:scan env: .env* (with text)"]);
        assert!(reads("@acme/quiet").is_empty());
        let json = serde_json::to_value(&listing).unwrap();
        assert_eq!(json["extensions"][1]["inputs"][0]["glob"], ".env*");
        assert!(json["extensions"][0].get("inputs").is_none());
    }

    #[test]
    fn a_rootless_view_lists_what_it_enabled_and_loaded() {
        let fixture = Assembled::new()
            .config(&["@gsd/core"])
            .declarations(vec![Assembled::declaration("@acme/loaded", "2.0.0")])
            .lock(&[("@acme/locked", "1.0.0", "registry")]);

        let rootless = list(&fixture.rootless_view());

        let listed: Vec<(&str, Status)> = rootless
            .extensions
            .iter()
            .map(|e| (e.name.as_str(), e.status))
            .collect();
        assert_eq!(
            listed,
            [
                ("@acme/loaded", Status::NotConfigured),
                ("@gsd/core", Status::NotLoaded),
            ]
        );
        assert!(
            rootless.lock_file_entries.is_empty(),
            "no lock is read without a root"
        );

        // Rooted, the lock is read at the root.
        let rooted = list(&fixture.view());
        assert_eq!(
            rooted.lock_file_entries,
            [LockedExtension {
                name: "@acme/locked".into(),
                version: "1.0.0".into()
            }]
        );
        let locked = rooted
            .extensions
            .iter()
            .find(|e| e.name == "@acme/locked")
            .unwrap();
        assert_eq!(locked.source, "registry");
    }

    #[specforge_test(requirement = "FEATURE-107")]
    fn the_providers_listing_reads_the_registration_from_the_view() {
        let fixture = Assembled::new().config_json(json!({
            "extensions": [],
            "providers": [{"scheme": "gh", "alias": "work", "extension": "@acme/issues"}],
        }));
        // What is on disk says something else: the view's registration is read.
        std::fs::write(fixture.root().join("specforge.json"), "{}").unwrap();

        let listing = providers(&fixture.view());

        assert_eq!(listing.providers.len(), 1, "{listing:?}");
        let entry = &listing.providers[0];
        assert_eq!(
            (entry.scheme.as_str(), entry.alias.as_str()),
            ("gh", "work")
        );
        assert_eq!(entry.extension, "@acme/issues");
        assert_eq!(entry.status.as_str(), "extension_not_loaded");
        let codes: Vec<&str> = listing
            .diagnostics
            .0
            .iter()
            .map(|d| d.code.as_str())
            .collect();
        assert_eq!(codes, ["W118"], "{listing:?}");
        assert_eq!(listing.count, 1);
    }
}
