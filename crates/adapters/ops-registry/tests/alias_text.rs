//! A registry's alias, `specforge.json`'s text, in every sentence the adapter writes and every search hit it names:
//! masked on its raw text, then escaped (D-19), so a key right after a space, a letter wider than a byte or `/` is
//! masked. (An alias holding a control or bidirectional character is no registry's: E067 refuses the entry.) Every
//! registry is on 127.0.0.1, and every call goes to the in-memory client: nothing is sent.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_ops::registry::Registry;
use specforge_ops::registry::testing::declaration;
use specforge_ops_registry::{ConfiguredRegistry, TokenSource, User};
use specforge_package::{DeclaredPackage, PackageName};
use specforge_project::testing::TestProject;
use specforge_registry_client::testing::{CallKind, MemoryClient, package};
use specforge_registry_client::{RegistryConfig, RegistryError};
use specforge_registry_wire::RegistryRoot;
use specforge_test_macros::test as specforge_test;

/// A DeepSeek-shaped key, and a run of it no masked text keeps.
const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
const MARK: &str = "10302d99b29fac9c";

/// The aliases a key sits in, right after a space, a wide letter and `/`.
fn aliases() -> Vec<String> {
    [" ", "\u{e9}", "/"]
        .iter()
        .map(|before| format!("a{before}{KEY}"))
        .collect()
}

/// `text` holds no run of the key and no raw control or bidirectional character, and something in it was masked.
fn masked(text: &str, what: &str) {
    assert!(
        !text.contains(MARK) && text.contains("‹masked›"),
        "{what}: {text}"
    );
    assert!(
        !text
            .chars()
            .any(|c| c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c)),
        "{what}: {text:?}"
    );
}

/// The one registry `alias` of a project, at 127.0.0.1, serving `@acme` alone (none is the default); read with no
/// token in the environment, so the user's store is read, and it holds nothing.
struct World {
    project: TestProject,
    client: MemoryClient,
    config: RegistryConfig,
}

impl World {
    fn of(alias: &str) -> Self {
        let url = "http://127.0.0.1:1";
        let project = TestProject::new().config(|c| {
            c["name"] = "p".into();
            c["registries"] = serde_json::json!([
                { "alias": alias, "url": url, "scope_filter": "@acme" }
            ]);
        });
        let config = RegistryConfig {
            alias: alias.to_string(),
            url: RegistryRoot::parse(url).unwrap(),
            scope_filter: None,
            default_registry: false,
        };
        World {
            project,
            client: MemoryClient::new(),
            config,
        }
    }

    fn registry(&self, operation: &str) -> ConfiguredRegistry {
        ConfiguredRegistry::for_project(&self.project.project_root(), operation, &crate::ports())
            .as_user(User::at(self.project.home(), None))
            .with_client(self.client.clone())
    }
}

/// R001 (a publish with no credential) names the alias, and its `specforge login` remedy quotes it masked.
#[specforge_test(requirement = "FEATURE-030")]
fn a_publish_with_no_credential_names_the_alias_masked() {
    for alias in aliases() {
        let world = World::of(&alias);
        let declaration = declaration("@acme/x", "1.0.0", &[]);
        let error = world
            .registry("publish")
            .publish(&DeclaredPackage::of(&declaration).unwrap(), b"\0asm")
            .unwrap_err();
        assert_eq!(error.code, "R001", "{error:?}");
        masked(&error.message, "R001");
        masked(
            &error.suggestion.clone().unwrap_or_default(),
            "R001's remedy",
        );
        assert!(world.client.calls().is_empty());
    }
}

/// E063 (no registry by the alias asked for) and R-OPS-001 (no registry for a name) name the configured aliases and
/// the one asked for masked.
#[specforge_test(requirement = "FEATURE-110")]
fn a_refusal_listing_the_aliases_names_each_masked() {
    for alias in aliases() {
        let world = World::of(&alias);
        let asked = format!("x {KEY}");
        let error = world
            .registry("login")
            .log_in(Some(&asked), TokenSource::Given("t".into()))
            .unwrap_err();
        masked(&error.message, "E063");
        let error = world
            .registry("add")
            .versions(&PackageName::parse("@other/x").unwrap())
            .unwrap_err();
        assert_eq!(error.code, "R-OPS-001", "{error:?}");
        masked(&error.message, "R-OPS-001");
    }
}

/// R-RES-001 (no such package), a search's failure on the registry and a search hit name the alias masked.
#[specforge_test(requirement = "FEATURE-030")]
fn a_read_and_a_search_name_the_alias_masked() {
    for alias in aliases() {
        let world = World::of(&alias);
        let error = world
            .registry("add")
            .versions(&PackageName::parse("@acme/none").unwrap())
            .unwrap_err();
        assert_eq!(error.code, "R-RES-001", "{error:?}");
        masked(&error.message, "R-RES-001");

        world.client.fail_next(
            CallKind::Search,
            None,
            RegistryError::NetworkError {
                message: "refused".into(),
            },
        );
        let searched = world.registry("search").search("x", None).unwrap();
        assert_eq!(searched.failures.len(), 1, "{:?}", searched.failures);
        masked(&searched.failures[0].message, "a search's failure");

        world.client.store_as(
            &world.config,
            "@acme/x",
            "1.0.0",
            package("@acme/x", "1.0.0", b"\0asm", "{}", None),
            b"\0asm".to_vec(),
        );
        let searched = world.registry("search").search("x", None).unwrap();
        assert_eq!(searched.found.len(), 1, "{:?}", searched.found);
        masked(&searched.found[0].registry, "a search hit");
    }
}
