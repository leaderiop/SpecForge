//! The Registry build: extension declarations in load order turned into kind, field and edge registries (each edge
//! type resolved once, ADR 0060), the rule set, the pass order and the graph inputs, and the checks it runs over a
//! built graph's entity records in one order (ADR 0031). It also takes the entity snapshot those checks read (ADR 0115). Callers reach it only through `build_registries` and the
//! build's methods. Not the package registry, which is `specforge-registry-client` and `-server`.

// Module groups
mod checks;
pub mod compilation;
mod disk;
pub mod entity;
pub mod judged;
mod registries;
pub mod rules;
pub mod snapshot;

#[cfg(test)]
mod invariants;

// --- What the checks see of the file system (ADR 0107) ---
pub use disk::{Asked, Disk, DiskLookup, FileStamp, MemoryDisk, PlainDisk, Ranged};

// --- Core registries ---
pub use registries::{
    CheckCall, CheckRegistry, ContextRecord, ContextRegistry, ContextRoute, ContextSection,
    DeclaredSetting, EdgeRegistry, EdgeRegistryEntry, EdgeWriter, ExtensionSettings, FieldProblem,
    FieldRegistry, FieldRegistryEntry, KindRegistry, KindRegistryEntry, NotInferred, Parent,
    QualifiedChecker, ResolvedCheck, Route, RouteAnnotation, RouteRegistry, RouteStep,
    SettingsRegistry, Skipped, SkippedSection, UnknownFieldType,
};

// --- Extension vocabulary (shared with the SDK through the protocol types) ---
pub use specforge_protocol_types::{CheckKind, ConstraintKind, FieldType, FieldWriter, ProofRole};
// --- What a registry entry embeds: the descriptor its extension declared ---
pub use specforge_protocol_types::{EdgeTypeDescriptor, EntityKindDescriptor, FieldDescriptor};

// --- What an extension declares, as the registry build reads it (ADR 0012) ---
pub use specforge_protocol_types::PeerDependency;

// --- The surfaces registry ---
pub use surface::{
    CommandArgType, CommandRoute, CommandRoutes, Contributed, Judge, PromptRoute, Refused,
    ShadowedRoute, claim_host_names, refuse_host_contributions, refuse_malformed_tool_schemas,
    refuse_prompts, refuse_slash_commands, register_surface_contributions, slash_name,
};

// --- What the checks after the graph build read about an entity (ADR 0019) ---
pub use entity::{
    Direction, EdgeCounts, EdgeRecord, EntityRecord, Exemption, FieldRecord, Linked, MethodRecord,
    Origin, ParamRecord, RuleInput, UnknownMember,
};

// --- E014: the shortest and longest entity IDs ---
pub use checks::{ID_LENGTH, IdRefusal, refused_id};

// --- The entity snapshot: every entity of one built graph as the checks read it (ADR 0019, ADR 0115) ---
pub use snapshot::{EntitySnapshot, Standing};

// --- Registry compilation: one build, and the graph checks ---
pub use compilation::{
    BuildPart, CHECK_PHASE, COMPUTE_PHASE, CandidateVocabulary, DeclaredPass, Offered,
    RegistryBuild, build_registries, build_registries_with, extension_codes, reports,
};
pub use inputs::{CallKind, read_problem, served};
pub use rules::paths_named;

// Module paths external code names directly (`specforge_registry::surface::`).
pub mod collectors;
pub mod inputs;
pub mod surface;
