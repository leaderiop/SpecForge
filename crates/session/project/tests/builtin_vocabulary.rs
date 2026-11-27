//! The builtins' candidate vocabulary is generated beside them (ADR 0122).

use specforge_component::builtins::{BUILTIN_VOCABULARY, BUILTINS, Family};
use specforge_component::committed::{key_of, pinned_builtin_declarations};
use specforge_protocol_types::ExtensionDeclaration;
use specforge_registry::CandidateVocabulary;

/// The builtins the declaration rules below hold for (ADR 0373 D7): the surviving builtins other than the two that
/// scope kinds or declare settings by design, `@gsd/core` (ADR 0370: settings, members and baselines) and
/// `@gsd/import`. The rules' own floors guard against the set collapsing.
fn shared_names() -> &'static [&'static str] {
    static NAMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        Family::Gsd
            .names()
            .iter()
            .copied()
            .filter(|name| !["@gsd/core", "@gsd/import"].contains(name))
            .collect()
    })
}

/// The pinned declarations of the shared builtins.
fn shared_declarations() -> Vec<ExtensionDeclaration> {
    let names = shared_names();
    let mut declarations = pinned_builtin_declarations().unwrap();
    declarations.retain(|d| names.contains(&d.name()));
    assert_eq!(declarations.len(), names.len());
    declarations
}

/// Whether a snapshot directory is a builtin's outside the shared builtins (ADR 0373 D7, ADR 0370): the
/// rules that read every snapshot directory hold for the shared builtins and the pinned examples.
fn outside_the_shared_builtins(dir: &std::path::Path) -> bool {
    let key = dir.file_name().unwrap().to_string_lossy();
    let names = shared_names();
    BUILTINS
        .iter()
        .any(|b| !names.contains(&b.name) && key_of(b.name) == key)
}

#[specforge_test_macros::test(requirement = "FEATURE-140")]
#[specforge_test_macros::test(requirement = "FEATURE-141")]
fn the_builtin_vocabulary_is_what_the_builtins_declare() {
    let declarations = pinned_builtin_declarations().unwrap();
    let expected = CandidateVocabulary::of(&declarations).unwrap().to_json();
    assert_eq!(
        BUILTIN_VOCABULARY, expected,
        "the builtin vocabulary is stale: re-vendor with cargo run -p xtask --bin revendor"
    );
    assert!(!CandidateVocabulary::from_json(BUILTIN_VOCABULARY).is_empty());
}

#[specforge_test_macros::test(requirement = "FEATURE-109")]
fn no_builtin_reference_field_declares_a_default() {
    let declarations = pinned_builtin_declarations().unwrap();
    let mut checked = 0;
    for field in declarations
        .iter()
        .flat_map(|d| &d.entities)
        .flat_map(|kind| &kind.fields)
        .filter(|f| matches!(f.field_type.as_str(), "reference" | "reference_list"))
    {
        assert_eq!(field.default_value, None, "{}", field.name);
        checked += 1;
    }
    assert!(checked > 40, "only {checked} reference fields were found");
}

#[specforge_test_macros::test(requirement = "FEATURE-109")]
fn no_builtin_kind_is_scoped() {
    // The shared builtins only: @gsd/core scopes, sets and pins by design (ADR 0373 D7, ADR 0370).
    let declarations = shared_declarations();
    let text = serde_json::to_string(&declarations).unwrap();
    assert!(
        !text.contains("scoped_by"),
        "a builtin kind declares a scope"
    );
}

/// Every JSON object key and string value under `value`.
fn keys_and_types(value: &serde_json::Value, found: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, inner) in map {
                found.push(key.clone());
                if key == "field_type" {
                    found.extend(inner.as_str().map(str::to_string));
                }
                keys_and_types(inner, found);
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|i| keys_and_types(i, found)),
        _ => {}
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-018")]
fn no_builtin_field_declares_a_k3_attribute() {
    let mut files = 0;
    for dir in std::fs::read_dir(specforge_component::committed::snapshots()).unwrap() {
        let dir = dir.unwrap().path();
        // The shared builtins and the pinned examples only (ADR 0373 D7, ADR 0370).
        if outside_the_shared_builtins(&dir) {
            continue;
        }
        for file in std::fs::read_dir(&dir).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            // Fields are declared by entities, shared fields and enhancements; a surface's command
            // arguments have a `minimum` of their own.
            let fields = ["entities", "shared_fields", "enhancements"];
            if !fields.iter().any(|f| name == format!("describe_{f}.json")) {
                continue;
            }
            let value: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let mut found = Vec::new();
            for item in value["items"].as_array().into_iter().flatten() {
                let mut words = Vec::new();
                keys_and_types(item, &mut words);
                // A collected kind's values are a collector's, never written in a file: `@code/core`'s `item.kind`
                // is a list of words (ADR 0347). Every other attribute stays pinned on it.
                if item["writer"] == "collector" {
                    words.retain(|word| word != "enum_list");
                }
                found.extend(words);
            }
            for word in [
                "members",
                "target_kinds",
                "minimum",
                "maximum",
                "enum_list",
                "block_list",
            ] {
                assert!(
                    !found.iter().any(|f| f == word),
                    "{} declares '{word}'",
                    path.display()
                );
            }
            files += 1;
        }
    }
    assert!(files > 20, "only {files} declaration files were found");
}

#[specforge_test_macros::test(requirement = "FEATURE-124")]
fn no_builtin_declares_a_writer_or_history_flag() {
    let mut files = 0;
    for dir in std::fs::read_dir(specforge_component::committed::snapshots()).unwrap() {
        let dir = dir.unwrap().path();
        // The shared builtins and the pinned examples only (ADR 0373 D7, ADR 0370).
        if outside_the_shared_builtins(&dir) {
            continue;
        }
        for file in std::fs::read_dir(&dir).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let declared = ["entities", "shared_fields", "enhancements", "passes"];
            if !declared
                .iter()
                .any(|f| name == format!("describe_{f}.json"))
            {
                continue;
            }
            let mut value: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            // A collected kind's `writer: "collector"` is ADR 0327's (`@code/core`'s facts), not a field's history.
            for item in value["items"].as_array_mut().into_iter().flatten() {
                if item["writer"] == "collector" {
                    item.as_object_mut().map(|kind| kind.remove("writer"));
                }
            }
            let mut found = Vec::new();
            keys_and_types(&value, &mut found);
            for word in ["writer", "immutable", "append_only", "baseline", "computes"] {
                assert!(
                    !found.iter().any(|f| f == word),
                    "{} declares '{word}'",
                    path.display()
                );
            }
            files += 1;
        }
    }
    assert!(files > 20, "only {files} declaration files were found");
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn only_checks_and_cargo_declare_settings() {
    // The shared builtins only: @gsd/core scopes, sets and pins by design (ADR 0373 D7, ADR 0370).
    let declarations = shared_declarations();
    for declaration in &declarations {
        assert!(
            declaration.feature_flags.is_empty(),
            "{}",
            declaration.name()
        );
        let text = serde_json::to_string(declaration).unwrap();
        let names = || -> Vec<String> {
            serde_json::from_str::<serde_json::Value>(&text).unwrap()["settings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["name"].as_str().unwrap_or_default().to_string())
                .collect()
        };
        if declaration.name() == "@specforge/checks" {
            let names = names();
            assert!(
                !names.is_empty() && names.iter().all(|n| n.starts_with("families.")),
                "{names:?}"
            );
        } else if declaration.name() == "@rust/cargo" {
            // The fixture and example directories a project leaves out of its packages (ADR 0393 D7).
            assert_eq!(names(), ["exclude"]);
        } else {
            assert!(
                !text.contains("\"settings\""),
                "{} declares settings",
                declaration.name()
            );
        }
    }
    assert!(declarations.len() > 5);
}
