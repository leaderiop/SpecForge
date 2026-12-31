//! One registry build: the loaded declarations in, everything the
//! compiler derives from them out (ADR 0012).
//!
//! [`build_registries`] owns the order: it puts the declarations in load
//! order (ADR 0041), checks them (identity and shape, consistency, peers,
//! pass order), then populates the registries, builds the rule set (the declared rules,
//! checked and resolved, plus the host's E006 rules; ADR 0020) and
//! registers the surfaces. Callers read [`RegistryBuild`].
//! It is pure: no I/O, no runtime.

use std::collections::HashSet;

use specforge_common::Diagnostic;
use specforge_diagnostics::Codebook;
use specforge_graph::{FieldForms, GraphBuild, GraphConfig, GraphInputs, SpecFile};
use specforge_protocol_types::{CompilerPassDescriptor, ExtensionDeclaration, GUARD_PHASE};

use super::candidates::CandidateVocabulary;
use super::codes;
use super::declaration::{consistency, order_passes, shape, short_name, unroute_invalid_short};
use super::graph_inputs;
use super::peers;
use super::populate::populate;
use super::sides;
use super::validate::validate_extension_testability;
use crate::rules::{CustomVerdicts, Registries, Rules};
use crate::{
    CheckRegistry, CommandRoutes, ContextRegistry, EdgeRegistry, FieldRegistry, KindRegistry,
    Refused, RouteRegistry, SettingsRegistry, refuse_malformed_tool_schemas,
    register_surface_contributions,
};

/// The phase a pass declares to run with every compile instead of under
/// `specforge analyze`: the compiled project runs it after the graph
/// checks, and its diagnostics are the compile's.
pub const CHECK_PHASE: &str = "check";

/// The phase a pass declares to give computed field values (ADR 0287): the compiled project runs it before the
/// rules, and the values it answers join the entity snapshot beside the graph.
pub const COMPUTE_PHASE: &str = "compute";

/// What a diagnostic of the registry build is about (CONTEXT "Setup part").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuildPart {
    /// One declaration on its own: its identity and shape (E030), its
    /// consistency with the loaded declarations (W021), the order of its
    /// passes (W145).
    Declaration,
    /// A peer requirement among the loaded declarations: E073, E027, a
    /// cycle's E027 (ADR 0041).
    Peers,
    /// What the kind, field and edge registries hold: an unknown field type
    /// (W019), a field declaration that cannot be used as declared (W021), an
    /// enhancement of an unknown kind (I004), a testable kind that cannot
    /// declare obligations (W017), a relation declared from both of its ends (W162).
    Registries,
    /// A declared rule: a code its extension may not use (W150), a property
    /// its check does not read (W147), a rule that cannot work or whose
    /// custom function does not answer its probe (W112).
    Rules,
    /// An extension's surfaces: an MCP tool whose schema is not an object
    /// (E055).
    Surfaces,
    /// Two contributions claim one name and the first registration wins: a
    /// kind keyword (E026), an edge label (W018), a code namespace, a
    /// command, MCP tool or resource name (E039).
    Collision,
}

/// One diagnostic of the build and what it is about.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reported {
    pub(crate) part: BuildPart,
    pub(crate) diagnostic: Diagnostic,
}

impl Reported {
    pub(crate) fn new(part: BuildPart, diagnostic: Diagnostic) -> Self {
        Self { part, diagnostic }
    }

    fn tagged(&self) -> (BuildPart, &Diagnostic) {
        (self.part, &self.diagnostic)
    }
}

/// `diagnostic`s tagged with `part`.
fn about(
    part: BuildPart,
    diagnostics: impl IntoIterator<Item = Diagnostic>,
) -> impl Iterator<Item = Reported> {
    diagnostics.into_iter().map(move |d| Reported::new(part, d))
}

/// One pass an extension declares, with that extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredPass {
    pub extension: String,
    pub pass: CompilerPassDescriptor,
}

impl DeclaredPass {
    /// Whether the pass runs with every compile ([`CHECK_PHASE`]) rather
    /// than under `specforge analyze`.
    pub fn is_check_phase(&self) -> bool {
        self.pass.phase.as_deref() == Some(CHECK_PHASE)
    }

    /// Whether the pass runs only when a write is judged ([`GUARD_PHASE`]).
    pub fn is_guard_phase(&self) -> bool {
        self.pass.phase.as_deref() == Some(GUARD_PHASE)
    }

    /// Whether the pass runs before the rules and gives computed values ([`COMPUTE_PHASE`]).
    pub fn is_compute_phase(&self) -> bool {
        self.pass.phase.as_deref() == Some(COMPUTE_PHASE)
    }

    /// The computed fields the pass answers (`kind.field` or `kind.field.member`).
    pub fn computes(&self) -> &[String] {
        &self.pass.computes
    }

    /// The local codes the pass declares it can report (a guard pass; ADR 0291).
    pub fn reports(&self) -> &[String] {
        &self.pass.reports
    }

    /// The kinds whose baseline entities the pass receives as `previous`.
    pub fn baseline(&self) -> &[String] {
        &self.pass.baseline
    }

    /// What the pass declares the host serves it (ADR 0337 D2): its file reads (ADR 0293; a malformed read is W021 at
    /// the declaration check) and the recorded test report (a check, compute or guard pass).
    pub fn inputs(&self) -> specforge_protocol_types::Inputs<'_> {
        specforge_protocol_types::Inputs(&self.pass.inputs)
    }

    /// `<extension>:<pass>`, the name `specforge analyze` runs it by.
    pub fn full_name(&self) -> String {
        format!("{}:{}", self.extension, self.pass.name)
    }
}

/// Everything the compiler derives from the loaded declarations, before
/// any `.spec` file is read. Callers read it through its methods: the
/// registries, the rule set and passes, the graph inputs, and its
/// diagnostics in one order.
#[derive(Debug, Default)]
pub struct RegistryBuild {
    /// The declarations the build was made from, in load order; MCP tools
    /// refused for a malformed schema (E055) are left out of their surfaces.
    declarations: Vec<ExtensionDeclaration>,
    pub(crate) kinds: KindRegistry,
    pub(crate) fields: FieldRegistry,
    /// Every field's form and the kinds that take any field, derived once.
    field_forms: FieldForms,
    /// What every graph built in this build reads of its declarations (ADR 0032, ADR 0123),
    /// naming the owners the build's vocabulary knows.
    graph_inputs: GraphInputs,
    pub(crate) edges: EdgeRegistry,
    /// The rule set: the extensions' rules (checked and resolved against
    /// the registries) plus the host-generated E006 rules for required
    /// fields, each with its origin (ADR 0020).
    pub(crate) rules: Rules,
    /// Every code the loaded extensions catalog, under their namespaces
    /// (ADR 0286); read beside the static catalog by the `Codebook`'s readers.
    codes: Codebook,
    /// What the extensions declare as settings, presets and secrets, checked (ADR 0288).
    settings: SettingsRegistry,
    /// The routes `specforge trace` follows, checked against the registries and the judged rules (ADR 0330).
    routes: RouteRegistry,
    /// The context routes a role reads, checked against the registries, the agents and the settings (ADR 0356).
    contexts: ContextRegistry,
    /// Every field's value checks, resolved, and the checkers the registry kept (ADR 0336).
    checks: CheckRegistry,
    /// The extensions' commands as the CLI and MCP route them; a shadowed
    /// one is E039 (ADR 0097).
    pub(crate) commands: CommandRoutes,
    /// Every declared pass with its extension: extension by extension in
    /// load order, each extension's in its after/before order.
    pub(crate) passes: Vec<DeclaredPass>,
    /// E030 identity and shape, W021 self-consistency, the peers' E073 and
    /// E027 (a cycle's after the declarations'), W145 pass cycles — in that
    /// order, extension by extension within each.
    declaration_diagnostics: Vec<Reported>,
    /// Populate (E026, W018, W019, W021, I004, then the edge types' W021),
    /// W017, the rule set's (W150, W147 or W112 per declared rule), then the routes' E118 and W195, the context
    /// routes' E123 and E124, then
    /// E039 for a shared code namespace, then the settings' W019 and W021, then the value checks' W019 and W189 — in
    /// that order.
    registry_diagnostics: Vec<Reported>,
    /// The custom rules' probes (W112), set by [`Self::probe`]; empty until then.
    probe_diagnostics: Vec<Diagnostic>,
    /// Refused MCP tools (E055) and surface conflicts (E039).
    surface_diagnostics: Vec<Reported>,
    /// The short names and the contributions to a host that were refused ([`Self::refused_hook`]).
    pub(super) refused: Vec<Refused>,
    /// The extensions the host could enable (ADR 0122), as [`build_registries_with`] was handed
    /// them: the checks' suggestions, and which kinds are an unloaded optional peer's.
    pub(crate) candidates: CandidateVocabulary,
}

impl RegistryBuild {
    /// Drop from each collected kind (ADR 0327) a scheme a configured provider registers (`gh`, `jira`): a fact id
    /// in it would read as that provider's `ref`. Each is W021, and a kind left with no scheme is W021 too.
    pub fn refuse_provider_schemes(&mut self, providers: &HashSet<String>) {
        let mut kinds: Vec<&mut crate::KindRegistryEntry> = self
            .kinds
            .iter_mut()
            .filter(|entry| entry.is_collected())
            .collect();
        kinds.sort_by(|a, b| a.kind_name.cmp(&b.kind_name));
        for entry in kinds {
            let refuse = |what: String| {
                Reported::new(
                    BuildPart::Registries,
                    Diagnostic::new(
                        specforge_common::codes::W021,
                        format!(
                            "extension '{}': kind '{}' {what}",
                            entry.source_extension, entry.kind_name
                        ),
                    ),
                )
            };
            let mut refused = Vec::new();
            entry.declared.schemes.retain(|scheme| {
                let theirs = providers.contains(scheme);
                if theirs {
                    refused.push(refuse(format!(
                        "declares the scheme '{scheme}', which a configured provider registers: its facts would \
                         read as that provider's references"
                    )));
                }
                !theirs
            });
            if !refused.is_empty() && entry.declared.schemes.is_empty() {
                refused.push(refuse(crate::registries::no_scheme()));
            }
            self.registry_diagnostics.extend(refused);
        }
        // The graph reads the schemes kept.
        self.graph_inputs = self.derived_graph_inputs();
    }

    /// Add the checks `specforge.json` `checks` attaches after each field's declared ones (ADR 0336), and report what it
    /// names wrongly (W019, W189) at the key `at` locates.
    pub fn attach_checks(
        &mut self,
        config: &specforge_common::ChecksConfig,
        at: &dyn Fn(&[&str]) -> Option<specforge_common::SourceSpan>,
    ) {
        let (checks, diagnostics) = crate::registries::checks::attach(
            std::mem::take(&mut self.checks),
            config,
            &self.declarations,
            &self.fields,
            &self.kinds,
            &self.candidates,
            at,
        );
        self.checks = checks;
        self.registry_diagnostics
            .extend(about(BuildPart::Registries, diagnostics));
    }

    /// The kinds the declarations register, each under its keyword (first
    /// in load order wins, E026).
    pub fn kinds(&self) -> &KindRegistry {
        &self.kinds
    }

    /// The fields registered on each kind: its own, its extension's shared
    /// fields and enhancements.
    pub fn fields(&self) -> &FieldRegistry {
        &self.fields
    }

    /// How every field reads (ADR 0093): its declared form, a member of an
    /// open-fields kind, or undeclared. What each reader asks what a written
    /// value is and references.
    pub fn field_forms(&self) -> &FieldForms {
        &self.field_forms
    }

    /// The edge types, each resolved once (ADR 0060): declared, and every
    /// label a field maps to without declaring it, with every field that
    /// writes it, its ends, and the edge type each field writes.
    pub fn edges(&self) -> &EdgeRegistry {
        &self.edges
    }

    /// The rule set (ADR 0020).
    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// The judged rules (ADR 0290), in execution order.
    pub fn judged_rules(&self) -> impl Iterator<Item = &crate::judged::JudgedRule> {
        self.rules.judged()
    }

    /// The judged rule with the qualified `code`.
    pub fn judged_rule(&self, code: &str) -> Option<&crate::judged::JudgedRule> {
        self.rules.judged().find(|rule| rule.code == code)
    }

    /// The code book: the static catalog and the loaded extensions' own
    /// catalogs (ADR 0286).
    pub fn codes(&self) -> &Codebook {
        &self.codes
    }

    /// The settings, presets and secrets the loaded extensions declare (ADR 0288).
    pub fn settings(&self) -> &SettingsRegistry {
        &self.settings
    }

    /// The routes `specforge trace` follows, and the one followed from each kind (ADR 0330).
    pub fn routes(&self) -> &RouteRegistry {
        &self.routes
    }

    /// The context routes a role reads one entity through, and the route each agent is bound to (ADR 0356).
    pub fn contexts(&self) -> &ContextRegistry {
        &self.contexts
    }

    /// Every declared pass with its extension, in order (both phases).
    pub fn passes(&self) -> &[DeclaredPass] {
        &self.passes
    }

    /// Every field's value checks, resolved, and the checkers the registry kept (ADR 0336).
    pub fn checks(&self) -> &CheckRegistry {
        &self.checks
    }

    /// The extensions' commands as the CLI and MCP route them, each under
    /// `(short name, CLI name)`: the first in load order runs, a later one
    /// of that name is shadowed and E039 (ADR 0097).
    pub fn commands(&self) -> &CommandRoutes {
        &self.commands
    }

    /// The prompts the extensions contribute, each under the name a command of its extension would take: served
    /// in load then declaration order, a later claimant of a name is E039 (ADR 0291).
    pub fn prompts(&self) -> &[crate::PromptRoute] {
        self.commands.prompts()
    }

    /// What the graph build reads of these declarations: every extension
    /// that declares each absent target kind (from the candidate vocabulary
    /// the build holds now, ADR 0369), inverse pairs, value coercions and
    /// derived references (ADR 0032, amended).
    pub fn graph_inputs(&self) -> &GraphInputs {
        &self.graph_inputs
    }

    /// The graph build of `files` in this build (ADR 0123): its own graph inputs, and `schemes`,
    /// the provider schemes a `ref`'s scheme is checked against (empty: no I005). Files are taken
    /// in path order; a later file with an earlier one's path replaces it; no files is the empty
    /// build a session's updates fill. The one way to make a graph this build's entity snapshot
    /// reads.
    pub fn graph_of(
        &self,
        files: impl IntoIterator<Item = SpecFile>,
        schemes: HashSet<String>,
    ) -> GraphBuild {
        GraphBuild::of(
            files,
            GraphConfig {
                known_provider_schemes: schemes,
                inputs: self.graph_inputs.clone(),
            },
        )
    }

    /// The graph inputs of these declarations and the vocabulary held now.
    fn derived_graph_inputs(&self) -> GraphInputs {
        graph_inputs::derive(
            &self.kinds,
            &self.fields,
            &self.field_forms,
            &self.candidates,
        )
    }

    /// What the checks' suggestions read: the extensions the host could enable, by kind keyword
    /// and enhancement field.
    pub fn candidates(&self) -> &CandidateVocabulary {
        &self.candidates
    }

    /// Ask `verdicts` once for each `custom` rule's function, on an entity
    /// of its target kind that declares nothing (ADR 0020): a function that
    /// cannot answer is W112, reported after the registries' diagnostics; the
    /// rule stays registered. Probing again replaces the earlier result.
    /// `Environment::assemble` probes when its extensions loaded in a runtime;
    /// `NoVerdicts` answers nothing, so probing with it reports nothing.
    pub fn probe(&mut self, verdicts: &dyn CustomVerdicts) {
        self.probe_diagnostics = self.rules.probe(verdicts);
    }

    /// Every diagnostic the build reports with what it is about, in its one
    /// order: the declarations' own (E030, W021, E073 and E027, W145), the
    /// registries' (E026, W018, W019, W021, I004, the edge types' W021; W017;
    /// W150, W147 or W112 per rule; E039 for a shared code namespace; the settings' W019 and W021), the custom rules' probes (W112), then the surfaces'
    /// (E055, E039); each group extension by extension in load order.
    /// `specforge check` reports them right after the environment's own,
    /// before any source (ADR 0012 D11, amended).
    pub fn reported(&self) -> impl Iterator<Item = (BuildPart, &Diagnostic)> {
        self.declaration_diagnostics
            .iter()
            .map(Reported::tagged)
            .chain(self.registry_diagnostics.iter().map(Reported::tagged))
            .chain(self.probe_diagnostics.iter().map(|d| (BuildPart::Rules, d)))
            .chain(self.surface_diagnostics.iter().map(Reported::tagged))
    }

    /// [`Self::reported`] without the parts.
    pub fn diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.reported().map(|(_, diagnostic)| diagnostic)
    }

    /// The declarations the build was made from, in load order.
    pub fn declarations(&self) -> &[ExtensionDeclaration] {
        &self.declarations
    }

    /// The declaration of the extension named `name`, when it is loaded.
    pub fn declaration(&self, name: &str) -> Option<&ExtensionDeclaration> {
        self.declarations.iter().find(|d| d.name() == name)
    }

    /// The short name of the loaded extension `extension` (its declared
    /// `ext_short`, else its name's last segment), which names its commands
    /// on the CLI and its tools over MCP.
    pub fn short(&self, extension: &str) -> Option<std::borrow::Cow<'_, str>> {
        self.declaration(extension).map(ExtensionDeclaration::short)
    }

    /// The passes every compile runs (`phase: "check"`), in order.
    pub fn check_passes(&self) -> impl Iterator<Item = &DeclaredPass> {
        self.passes.iter().filter(|p| p.is_check_phase())
    }

    /// The passes that give computed values (`phase: "compute"`), in order: they run before the rules.
    pub fn compute_passes(&self) -> impl Iterator<Item = &DeclaredPass> {
        self.passes.iter().filter(|p| p.is_compute_phase())
    }

    /// The passes that run only when a write is judged (`phase: "guard"`, ADR 0289), in order.
    pub fn guard_passes(&self) -> impl Iterator<Item = &DeclaredPass> {
        self.passes.iter().filter(|p| p.is_guard_phase())
    }

    /// How many check, compute or guard passes declare the `tests` input: the compile then reads the recorded report once
    /// (and says I205 or E045 when it cannot).
    pub fn passes_reading_tests(&self) -> usize {
        let compile_or_write =
            |p: &&DeclaredPass| p.is_check_phase() || p.is_compute_phase() || p.is_guard_phase();
        self.passes
            .iter()
            .filter(compile_or_write)
            .filter(|p| p.inputs().tests())
            .count()
    }

    /// How many passes of any phase declare the `delta` input (ADR 0376 D6): a check takes the delta once, and only
    /// then (an analyze pass reads the delta of the compile it analyzes).
    pub fn passes_reading_delta(&self) -> usize {
        self.passes
            .iter()
            .filter(|p| p.inputs().delta().is_some())
            .count()
    }

    /// The passes `specforge analyze` runs, in order.
    pub fn analyze_passes(&self) -> impl Iterator<Item = &DeclaredPass> {
        self.passes
            .iter()
            .filter(|p| !p.is_check_phase() && !p.is_compute_phase() && !p.is_guard_phase())
    }

    /// (name, version) of each loaded extension, in load order.
    pub fn extension_info(&self) -> impl Iterator<Item = (&str, &str)> {
        self.declarations.iter().map(|d| (d.name(), d.version()))
    }
}

/// Build every registry and derived input from the loaded declarations, given in entry order:
/// the build puts them in load order first (ADR 0041), and everything after reads that order.
/// It knows no candidate vocabulary: its suggestions say `specforge extensions search`, and no kind is an
/// unloaded optional peer's ([`build_registries_with`]).
pub fn build_registries(declarations: Vec<ExtensionDeclaration>) -> RegistryBuild {
    build_registries_with(declarations, CandidateVocabulary::default())
}

/// [`build_registries`], knowing what extensions the host could enable (ADR 0122): the checks
/// suggest every extension that declares an absent kind, the graph inputs name each, and a judged
/// chain or a route part that reaches a kind of an unloaded optional peer is inert (ADR 0331 D7).
/// The session hands the builtins' vocabulary.
pub fn build_registries_with(
    declarations: Vec<ExtensionDeclaration>,
    candidates: CandidateVocabulary,
) -> RegistryBuild {
    let mut declarations = peers::in_load_order(declarations);
    // The declarations themselves: E030, W021, the peers' E073 and E027, then W145.
    let mut declaration_diagnostics: Vec<Reported> =
        about(BuildPart::Declaration, declarations.iter().flat_map(shape)).collect();
    for declaration in &declarations {
        declaration_diagnostics.extend(about(
            BuildPart::Declaration,
            consistency(declaration, &declarations, &candidates),
        ));
    }
    declaration_diagnostics.extend(about(BuildPart::Peers, peers::check(&declarations)));
    // E119: collectors whose facts inputs and answers form a cycle (ADR 0345 D3).
    declaration_diagnostics.extend(about(
        BuildPart::Declaration,
        crate::collectors::check(&declarations),
    ));
    let mut passes = Vec::new();
    for declaration in &declarations {
        let (ordered, cycle) = order_passes(declaration.name(), &declaration.passes);
        declaration_diagnostics.extend(about(BuildPart::Declaration, cycle));
        passes.extend(ordered.into_iter().map(|pass| DeclaredPass {
            extension: declaration.name().to_string(),
            pass,
        }));
    }

    // A tool whose schema is not an object is refused before anything
    // registers or lists it (E055).
    let mut surface_diagnostics = Vec::new();
    let mut refused: Vec<Refused> = Vec::new();
    for declaration in &mut declarations {
        refused.extend(short_name(declaration).map(|why| Refused {
            extension: declaration.name().to_string(),
            id: None,
            why,
        }));
        unroute_invalid_short(declaration);
        let name = declaration.name().to_string();
        surface_diagnostics.extend(about(
            BuildPart::Surfaces,
            refuse_malformed_tool_schemas(&name, &mut declaration.surfaces),
        ));
    }

    let (kinds, fields, edges, mut registry_diagnostics) = populate(&declarations);
    // W017: a testable kind that can't declare obligations.
    registry_diagnostics.extend(about(
        BuildPart::Registries,
        validate_extension_testability(&kinds),
    ));
    // W162: a relation declared from both of its ends.
    registry_diagnostics.extend(about(BuildPart::Registries, sides::both_sides(&fields)));

    // The rule set: W150, W147 or W112 per declared rule, then E039 for an
    // extension whose code namespace an earlier one owns; E006 rules for
    // required fields come after the declared rules.
    let (codes, namespace_diagnostics) = codes::build(&declarations);
    // The settings, presets and secrets: W019 and W021 (they read the code book). Built before the rules, which
    // read the agents the host contributions leave; their diagnostics are reported after the rules'.
    let (settings, settings_diagnostics) = crate::registries::build_settings(&declarations, &codes);
    // An agent, skill or hook the registry refuses is dropped before a rule or a prompt names it (W021).
    let (diagnostics, dropped) = crate::refuse_host_contributions(&mut declarations, &settings);
    surface_diagnostics.extend(about(BuildPart::Surfaces, diagnostics));
    refused.extend(dropped);
    // A prompt or a gate the registry refuses is dropped (W021) before a rule names the prompt as its judge.
    let judge = crate::Judge {
        codes: &codes,
        settings: &settings,
        kinds: &kinds,
    };
    surface_diagnostics.extend(about(
        BuildPart::Surfaces,
        crate::refuse_prompts(&mut declarations, &judge),
    ));
    let registries = Registries {
        kinds: &kinds,
        fields: &fields,
        edges: &edges,
    };
    let (rules, rule_diagnostics) = Rules::build(&declarations, registries, &codes, &candidates);
    registry_diagnostics.extend(about(BuildPart::Rules, rule_diagnostics));
    // The routes read the judged rules their judgements name: E118, W195.
    let (routes, route_diagnostics) =
        crate::registries::build_routes(&declarations, registries, &rules, &candidates);
    registry_diagnostics.extend(about(BuildPart::Registries, route_diagnostics));
    // The context routes read the agents the host contributions leave and the settings: E123, E124.
    let (contexts, context_diagnostics) = crate::registries::build_contexts(
        &declarations,
        registries,
        &settings,
        &codes,
        &candidates,
    );
    registry_diagnostics.extend(about(BuildPart::Registries, context_diagnostics));
    registry_diagnostics.extend(about(BuildPart::Collision, namespace_diagnostics));
    registry_diagnostics.extend(about(BuildPart::Registries, settings_diagnostics));
    // The value checks: W019 and W189.
    let (checks, check_diagnostics) =
        crate::registries::checks::build(&declarations, &fields, &kinds, &codes, &candidates);
    registry_diagnostics.extend(about(BuildPart::Registries, check_diagnostics));

    // A slash command names a prompt or command the registry kept; then the host's names are claimed (E039).
    surface_diagnostics.extend(about(
        BuildPart::Surfaces,
        crate::refuse_slash_commands(&mut declarations, &settings),
    ));
    let (commands, mut duplicates) = register_surface_contributions(&declarations);
    duplicates.extend(crate::claim_host_names(&mut declarations));
    surface_diagnostics.extend(about(BuildPart::Collision, duplicates));

    let field_forms = graph_inputs::field_forms(&kinds, &fields);
    let graph_inputs = graph_inputs::derive(&kinds, &fields, &field_forms, &candidates);
    RegistryBuild {
        declarations,
        kinds,
        fields,
        field_forms,
        graph_inputs,
        edges,
        rules,
        codes,
        settings,
        routes,
        contexts,
        checks,
        commands,
        passes,
        declaration_diagnostics,
        registry_diagnostics,
        probe_diagnostics: Vec::new(),
        surface_diagnostics,
        refused,
        candidates,
    }
}
