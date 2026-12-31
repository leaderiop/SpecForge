use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specforge_common::remedy::{Data, Declared, Values};
use specforge_common::shape::Shape;
use specforge_protocol_types::FieldDescriptor;
use specforge_registry::{
    CheckCall, CheckRegistry, FieldRegistryEntry, FieldType, RegistryBuild, ResolvedCheck,
};

// ---------------------------------------------------------------------------
// Slice 1: Schema Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
pub struct SchemaVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl SchemaVersion {
    pub fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
            label: None,
        }
    }
}

impl fmt::Display for SchemaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(ref label) = self.label {
            write!(f, "-{}", label)?;
        }
        Ok(())
    }
}

impl FromStr for SchemaVersion {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (version_part, label) = if let Some(idx) = s.find('-') {
            (&s[..idx], Some(s[idx + 1..].to_string()))
        } else {
            (s, None)
        };

        let parts: Vec<&str> = version_part.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("expected MAJOR.MINOR.PATCH, got '{}'", s));
        }

        let major = parts[0]
            .parse::<u32>()
            .map_err(|e| format!("invalid major: {}", e))?;
        let minor = parts[1]
            .parse::<u32>()
            .map_err(|e| format!("invalid minor: {}", e))?;
        let patch = parts[2]
            .parse::<u32>()
            .map_err(|e| format!("invalid patch: {}", e))?;

        Ok(SchemaVersion {
            major,
            minor,
            patch,
            label,
        })
    }
}

impl Ord for SchemaVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then(self.minor.cmp(&other.minor))
            .then(self.patch.cmp(&other.patch))
            // C6-03: semver pre-release ordering — `1.0.0-beta` sorts
            // strictly BELOW `1.0.0`. Without this, cmp returned Equal for
            // a pair that Eq distinguishes, breaking Ord/PartialEq
            // consistency for sorted containers.
            .then_with(|| match (&self.label, &other.label) {
                (None, None) => Ordering::Equal,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for SchemaVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
#[shape(define)]
pub struct SchemaField {
    pub name: Data<String>,
    /// The field's type, named as its extension declares it (ADR 0034). A
    /// schema an older host wrote reads its older names (`"boolean"`).
    pub field_type: FieldType,
    pub required: bool,
    /// An enum field's declared values (present, possibly empty, exactly for
    /// enum fields).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enum_values: Option<Vec<Data<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<Data<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_kind: Option<Data<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    /// Extension that contributed this field (may differ from the entity's owning extension
    /// when the field comes from an entity enhancement).
    pub source_extension: Data<String>,
    /// A typed `block` or `block_list`'s members, each described as a field is (ADR 0285).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<SchemaField>,
    /// The kinds a reference may name when it names a union of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_kinds: Vec<Data<String>>,
    /// An integer's or a number's least and greatest value, inclusive, as declared: whole numbers for an `integer`,
    /// exact decimals for a `number` (ADR 0361).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<serde_json::Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<serde_json::Number>,
    /// The checks its values pass (ADR 0336), each resolved to `<extension>:<checker>`, declared ones first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<SchemaCheck>,
    /// When its checks run, by its holder's owner state (ADR 0350): `complete`, once the owner is complete; `pending`,
    /// only while it is pending; absent, on every value. The gate the registry kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks_while: Option<Data<String>>,
    /// Who writes the field besides its author: `computed`, `harness`, `human`, `verdict` or `context` (ADR 0287,
    /// ADR 0356).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer: Option<Data<String>>,
    /// A value set at the baseline never changes (ADR 0287).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub immutable: bool,
    /// The baseline list is a prefix of the current one (ADR 0287).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub append_only: bool,
}

/// A check as the schema lists it: one checker with its args, or a value that passes when one branch does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
#[shape(define)]
pub struct SchemaCheck {
    /// `<extension>:<checker>`; absent for an `any_of`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker: Option<Data<String>>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub args: serde_json::Map<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<SchemaCheck>,
}

impl SchemaCheck {
    fn of(check: &ResolvedCheck) -> Self {
        let call = |call: &CheckCall| SchemaCheck {
            checker: Some(Data(call.qualified().to_string())),
            args: call.args.clone(),
            any_of: Vec::new(),
        };
        match check {
            ResolvedCheck::One(one) => call(one),
            ResolvedCheck::AnyOf(calls) => SchemaCheck {
                checker: None,
                args: serde_json::Map::new(),
                any_of: calls.iter().map(call).collect(),
            },
        }
    }
}

/// A plain optional string field: tests spell only what they exercise.
impl Default for SchemaField {
    fn default() -> Self {
        Self {
            name: Data(String::new()),
            field_type: FieldType::String,
            required: false,
            enum_values: None,
            edge: None,
            target_kind: None,
            description: None,
            default_value: None,
            source_extension: Data(String::new()),
            members: Vec::new(),
            target_kinds: Vec::new(),
            minimum: None,
            maximum: None,
            checks: Vec::new(),
            checks_while: None,
            writer: None,
            immutable: false,
            append_only: false,
        }
    }
}

impl SchemaField {
    /// The field's declared type read once: what it takes, how a written
    /// value is stored and the JSON Schema of what is written for it.
    pub fn form(&self) -> specforge_graph::FieldForm {
        let mut form = specforge_graph::FieldForm::new(
            self.field_type,
            self.enum_values
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(Data::into_inner)
                .collect(),
        )
        .bounded(self.minimum.clone(), self.maximum.clone())
        .requiring(self.required);
        if !self.target_kinds.is_empty() {
            let kinds: Vec<String> = self.target_kinds.iter().map(ToString::to_string).collect();
            form = form.targeting_any(&kinds);
        }
        if !self.members.is_empty() {
            let members = self
                .members
                .iter()
                .map(|member| (member.name.to_string(), member.form()))
                .collect();
            form = form.with_members(specforge_graph::field_form::BlockMembers::new(members));
        }
        form
    }

    /// The schema's field for a registered one of `kind`: everything its declaration says, and the checks and the
    /// owner gate the registry resolved for it.
    fn of(entry: &FieldRegistryEntry, kind: &str, checks: &CheckRegistry) -> Self {
        let declared = entry.declared();
        Self::described(
            declared,
            entry.source_extension(),
            (kind, &declared.name),
            checks,
        )
    }

    /// The schema's field for a declared field or member at `path` of `kind` (`declared` is read: its type is
    /// canonical), with the checks and the owner gate `checks` keeps for that path.
    fn described(
        declared: &FieldDescriptor,
        source_extension: &str,
        (kind, path): (&str, &str),
        checks: &CheckRegistry,
    ) -> Self {
        let field_type = FieldType::parse(&declared.field_type).unwrap_or(FieldType::String);
        SchemaField {
            name: Data(declared.name.clone()),
            field_type,
            required: declared.required,
            enum_values: matches!(field_type, FieldType::Enum | FieldType::EnumList)
                .then(|| declared.allowed())
                .map(|all| all.into_iter().map(|v| Data(v.into_exact())).collect()),
            edge: declared.edge.clone().map(Data),
            target_kind: declared.target_kind.clone().map(Data),
            description: declared.description.clone(),
            default_value: declared.declared_default().map(Declared::into_exact),
            source_extension: Data(source_extension.to_string()),
            members: declared
                .members
                .iter()
                .map(|member| {
                    let path = format!("{path}.{}", member.name);
                    Self::described(member, source_extension, (kind, &path), checks)
                })
                .collect(),
            target_kinds: declared
                .target_kinds
                .clone()
                .into_iter()
                .map(Data)
                .collect(),
            minimum: declared.minimum.clone(),
            maximum: declared.maximum.clone(),
            checks: checks.on(kind, path).iter().map(SchemaCheck::of).collect(),
            checks_while: checks
                .gate(kind, path)
                .map(|gate| gate.as_str().to_string())
                .map(Data),
            writer: declared.writer.clone().map(Data),
            immutable: declared.immutable,
            append_only: declared.append_only,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
pub struct SchemaEntityKind {
    pub name: Data<String>,
    pub source_extension: Data<String>,
    pub testable: bool,
    /// Registry-declared DOT color for model renderers (C13-03). Absent when
    /// the extension declares none; renderers fall back to palette colors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dot_color: Option<String>,
    pub fields: Vec<SchemaField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
pub struct SchemaEdgeType {
    pub label: Data<String>,
    pub source_extension: Data<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_kinds: Option<Vec<Data<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_kinds: Option<Vec<Data<String>>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
pub struct SchemaExtensionInfo {
    pub name: Data<String>,
    pub version: Data<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
#[shape(define)]
pub struct GraphProtocolSchema {
    pub schema_version: SchemaVersion,
    pub extensions: Vec<SchemaExtensionInfo>,
    pub entity_kinds: Vec<SchemaEntityKind>,
    pub edge_types: Vec<SchemaEdgeType>,
}

impl GraphProtocolSchema {
    pub fn empty() -> Self {
        Self {
            schema_version: SchemaVersion::new(1, 0, 0),
            extensions: Vec::new(),
            entity_kinds: Vec::new(),
            edge_types: Vec::new(),
        }
    }
}

/// Pointer to a published Graph Protocol schema (C6-07): the same `$id` URL
/// the publisher emits plus the content hash from the schema cache, letting
/// scoped exports name their schema without embedding the whole document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Shape)]
#[shape(define)]
pub struct SchemaRefBlock {
    pub url: Data<String>,
    pub content_hash: Data<String>,
}

impl SchemaRefBlock {
    pub fn for_schema(schema: &GraphProtocolSchema) -> Self {
        Self {
            url: Data(schema_url(schema, None)),
            content_hash: Data(content_hash(schema)),
        }
    }
}

/// The identity of the published schema of `schema`: the graph document's,
/// or, for `variant` (`context`, `brief`), that format's own.
pub(crate) fn schema_url(schema: &GraphProtocolSchema, variant: Option<&str>) -> String {
    let graph = format!(
        "https://specforge.dev/schema/graph-protocol-v{}.json",
        schema.schema_version
    );
    match variant {
        None => graph,
        Some(variant) => graph.replace(".json", &format!("-{variant}.json")),
    }
}

/// How the schema travels with a V2 export: embedded document (full exports)
/// or reference (scoped exports, C6-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SchemaAttachment {
    Embedded,
    Referenced,
}

// ---------------------------------------------------------------------------
// Slice 2: Generate Schema from Registries
// ---------------------------------------------------------------------------

/// The Graph Protocol schema of `build`: its kinds with their fields, its
/// edge types with the ends the build resolved, and its extensions. The
/// schema is generated from the registry build alone (ADR 0060); nothing is
/// inferred here.
pub fn generate_schema(build: &RegistryBuild) -> GraphProtocolSchema {
    let (kinds, edges, fields) = (build.kinds(), build.edges(), build.fields());
    let ext_infos: Vec<SchemaExtensionInfo> = build
        .extension_info()
        .map(|(name, version)| SchemaExtensionInfo {
            name: Data(name.to_string()),
            version: Data(version.to_string()),
        })
        .collect();

    let mut entity_kinds: Vec<SchemaEntityKind> = kinds
        .iter()
        .map(|(_, entry)| {
            let mut kind_fields: Vec<SchemaField> = fields
                .fields_for_kind(&entry.kind_name)
                .into_iter()
                .map(|field| SchemaField::of(field, &entry.kind_name, build.checks()))
                .collect();
            kind_fields.sort_by(|a, b| a.name.cmp(&b.name));

            SchemaEntityKind {
                name: Data(entry.kind_name.clone()),
                source_extension: Data(entry.source_extension.clone()),
                testable: entry.testable,
                dot_color: entry.declared.dot_color.clone(),
                fields: kind_fields,
            }
        })
        .collect();
    entity_kinds.sort_by(|a, b| a.name.cmp(&b.name));

    // The ends the registry build resolved (ADR 0060): the declared kind on
    // a side it declares, else the kinds of the fields that write the edge
    // type; a side nothing resolves is absent.
    let mut edge_types: Vec<SchemaEdgeType> = edges
        .iter()
        .map(|entry| SchemaEdgeType {
            label: Data(entry.label().to_string()),
            source_extension: Data(entry.source_extension().to_string()),
            source_kinds: (!entry.sources().is_empty())
                .then(|| entry.sources().to_vec())
                .map(|all| all.into_iter().map(Data).collect()),
            target_kinds: (!entry.targets().is_empty())
                .then(|| entry.targets().to_vec())
                .map(|all| all.into_iter().map(Data).collect()),
        })
        .collect();

    edge_types.sort_by(|a, b| a.label.cmp(&b.label));

    GraphProtocolSchema {
        schema_version: SchemaVersion::new(1, 0, 0),
        extensions: ext_infos,
        entity_kinds,
        edge_types,
    }
}

// ---------------------------------------------------------------------------
// The content hash
// ---------------------------------------------------------------------------

/// The content hash the schema record and a scoped export's
/// `schema_ref` carry: SHA-256 of the schema's JSON.
pub fn content_hash(schema: &GraphProtocolSchema) -> String {
    let json = serde_json::to_string(schema).expect("schema serialization cannot fail");
    let mut hasher = Sha256::new();
    hasher.update(json.as_bytes());
    format!("{:x}", hasher.finalize())
}
