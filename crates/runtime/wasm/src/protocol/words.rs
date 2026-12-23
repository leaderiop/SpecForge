//! A declaration's strings, each written once where the loader reads it (D-33(1), the owner's "Type them all"): a guest's
//! string is prose unless a named reader acts on it. The runtime reads a handshake's and a describe's answer whole and
//! raw; each descriptor is taken apart here member by member, and each member is one of two things:
//!
//! - a word ([`words`]): prose a person or a model reads, through the display door, from the guest's raw text, so a line
//!   break in one reads `\n`. A file's text a person reads (a starter template, a process's config template) keeps its
//!   lines ([`file_text`]);
//! - data ([`data`]), with the reader that acts on it named beside it: through the data door, which masks nothing, so a
//!   kind, a pattern or a default the guest names is exact, and escapes each control and bidirectional character, so no
//!   surface writes a raw one from it. Where data is shown as well as acted on (a default, an allowed value), each place
//!   that shows it writes it through the display door there.
//!
//! No member is passed over (no `_`, no `..`: this file's test reads it and [`surfaces`]), so a member the protocol adds
//! does not build here until it is named a word or data. A member no host code reads is a word.

use serde::Serialize;
use serde::de::DeserializeOwned;
use specforge_common::remedy::{hold_exact, hold_printable, printable, printable_lines};
use specforge_protocol_types::{
    AutoDetectConfig, CapabilityDescriptor, CheckerDescriptor, CodeDescriptor, CollectorDescriptor,
    CompilerPassDescriptor, ContextDescriptor, ContextRecordDescriptor, ContextSectionDescriptor,
    EdgeTypeDescriptor, EntityEnhancementDescriptor, EntityKindDescriptor, ExtensionDeclaration,
    FeatureFlagDescriptor, FieldConstraintDescriptor, FieldDescriptor, HandshakeResponse,
    PeerDependency, PortScope, PresetDescriptor, ProcessConfig, ProcessScope,
    RouteAnnotationDescriptor, RouteDescriptor, RouteStepDescriptor, SecretDescriptor,
    SettingDescriptor, SettingsItem, UnreadableItem, ValidationRuleDescriptor,
};

mod surfaces;

/// `declaration`, read raw, with each of its strings written through its door.
pub fn written(mut declaration: ExtensionDeclaration) -> ExtensionDeclaration {
    let ExtensionDeclaration {
        handshake,
        entities,
        edges,
        shared_fields,
        enhancements,
        validation_rules,
        surfaces,
        collectors,
        passes,
        feature_flags,
        codes,
        settings,
        routes,
        capabilities,
        checkers,
        contexts,
    } = &mut declaration;
    greeting(handshake);
    entities.iter_mut().for_each(kind);
    edges.iter_mut().for_each(edge);
    shared_fields.iter_mut().for_each(field);
    enhancements.iter_mut().for_each(enhancement);
    validation_rules.iter_mut().for_each(rule);
    surfaces::surface(surfaces);
    collectors.iter_mut().for_each(collector);
    passes.iter_mut().for_each(pass);
    feature_flags.iter_mut().for_each(flag);
    codes.iter_mut().for_each(code);
    settings.iter_mut().for_each(setting);
    routes.iter_mut().for_each(route);
    capabilities.iter_mut().for_each(capability);
    checkers.iter_mut().for_each(checker);
    contexts.iter_mut().for_each(context);
    declaration
}

/// Words: each through the display door, on one line.
fn words(members: &mut [&mut dyn Word]) {
    for member in members {
        member.write();
    }
}

/// A member that holds words.
trait Word {
    fn write(&mut self);
}

impl Word for String {
    fn write(&mut self) {
        *self = printable(self).into();
    }
}

impl<T: Word> Word for Option<T> {
    fn write(&mut self) {
        self.iter_mut().for_each(T::write);
    }
}

impl<T: Word> Word for Vec<T> {
    fn write(&mut self) {
        self.iter_mut().for_each(T::write);
    }
}

/// Data `_reader` acts on: each string of each member through the data door ([`hold_exact`]).
fn data(_reader: &'static str, members: &mut [&mut dyn Data]) {
    for member in members {
        member.write();
    }
}

/// A member of any type, named as data.
trait Data {
    fn write(&mut self);
}

impl<T: Serialize + DeserializeOwned> Data for T {
    fn write(&mut self) {
        let written = serde_json::to_value(&*self).expect("a member of a declaration is JSON");
        let mut held = written.clone();
        hold_exact(&mut held);
        // Most data holds nothing to escape: it is left as it was read.
        if held != written {
            *self = serde_json::from_value(held).expect("an escaped string is a string still");
        }
    }
}

/// A file's text a person reads: through the display door with its lines (ADR 0244).
fn file_text(text: &mut String) {
    *text = printable_lines(text).into();
}

pub(crate) fn greeting(handshake: &mut HandshakeResponse) {
    let HandshakeResponse {
        protocol_version,
        name,
        version,
        peer_dependencies,
        sandbox_policy,
        starter_template,
        migration_hook,
        theme_color,
        ext_short,
        description,
        keywords,
        providers,
    } = handshake;
    data(
        "the loader's version check",
        &mut [protocol_version, sandbox_policy],
    );
    data(
        "the registries, the lock and the routes",
        &mut [name, version, ext_short],
    );
    data("the build's provider check", &mut [providers]);
    data("the export migrate calls", &mut [migration_hook]);
    data("the diagrams' colour attribute", &mut [theme_color]);
    for peer in peer_dependencies {
        let PeerDependency {
            name,
            version,
            optional,
        } = peer;
        data(
            "the peer resolver and the lock",
            &mut [name, version, optional],
        );
    }
    if let Some(template) = starter_template {
        file_text(template);
    }
    words(&mut [description, keywords]);
}

fn kind(kind: &mut EntityKindDescriptor) {
    let EntityKindDescriptor {
        name,
        keyword,
        description,
        fields,
        testable,
        singleton,
        supports_verify,
        incremental,
        has_body_parser,
        open_fields,
        semantic_token,
        lsp_icon,
        dot_shape,
        dot_color,
        dot_fillcolor,
        verify_kinds,
        inference_guide,
        contract_target,
        declares_types,
        lifecycle_field,
        scoped_by,
        append_only,
        never_inferred,
        writer,
        schemes,
        result,
        complete_when,
    } = kind;
    data(
        "the kind registry, by which a block is parsed",
        &mut [name, keyword],
    );
    data(
        "the graph build and the checks",
        &mut [
            testable,
            singleton,
            supports_verify,
            incremental,
            has_body_parser,
            open_fields,
            contract_target,
            declares_types,
            append_only,
            never_inferred,
        ],
    );
    data("the verify check", &mut [verify_kinds]);
    data(
        "the scope, the identity and the writer checks",
        &mut [scoped_by, writer, schemes, result],
    );
    data("the completeness check", &mut [complete_when]);
    data(
        "the editor's legend and icons",
        &mut [semantic_token, lsp_icon],
    );
    data(
        "the diagrams' node attributes",
        &mut [dot_shape, dot_color, dot_fillcolor],
    );
    words(&mut [description, inference_guide, lifecycle_field]);
    fields.iter_mut().for_each(field);
}

fn field(field: &mut FieldDescriptor) {
    let FieldDescriptor {
        name,
        field_type,
        required,
        description,
        edge,
        target_kind,
        default_value,
        enum_values,
        inverse_of,
        normative,
        exempts_obligations,
        headline,
        derived_from,
        proof_role,
        members,
        target_kinds,
        minimum,
        maximum,
        writer,
        immutable,
        append_only,
        checks,
        checks_while,
    } = field;
    data(
        "the field registry and the field's form",
        &mut [name, field_type, required],
    );
    data(
        "the graph's edges",
        &mut [edge, target_kind, target_kinds, inverse_of],
    );
    data(
        "the field's form, which admits a value and fills a default",
        &mut [default_value, enum_values, minimum, maximum],
    );
    data(
        "the obligations and the proof",
        &mut [normative, exempts_obligations, derived_from, proof_role],
    );
    data("the emitters' choice of a heading", &mut [headline]);
    data(
        "the writer and the history checks",
        &mut [writer, immutable, append_only],
    );
    data("the value checks", &mut [checks, checks_while]);
    words(&mut [description]);
    members.iter_mut().for_each(self::field);
}

fn edge(edge: &mut EdgeTypeDescriptor) {
    let EdgeTypeDescriptor {
        label,
        description,
        source_kind,
        target_kind,
        edge_style,
        edge_color,
        edge_arrowhead,
    } = edge;
    data("the edge registry", &mut [label, source_kind, target_kind]);
    data(
        "the diagrams' edge attributes",
        &mut [edge_style, edge_color, edge_arrowhead],
    );
    words(&mut [description]);
}

fn enhancement(enhancement: &mut EntityEnhancementDescriptor) {
    let EntityEnhancementDescriptor {
        target_kind,
        fields,
        verify_kinds,
    } = enhancement;
    data("the kind registry", &mut [target_kind]);
    data("the verify check", &mut [verify_kinds]);
    fields.iter_mut().for_each(field);
}

fn rule(rule: &mut ValidationRuleDescriptor) {
    let ValidationRuleDescriptor {
        code,
        severity,
        message_template,
        check,
        target_kind,
        edge_type,
        field,
        constraint,
        wasm_function,
        target_extension,
        judged,
    } = rule;
    data(
        "the code catalog and the severity settings",
        &mut [code, severity],
    );
    data(
        "the rule engine",
        &mut [check, target_kind, edge_type, field, target_extension],
    );
    data("the export a custom rule calls", &mut [wasm_function]);
    data("the judged rules", &mut [judged]);
    if let Some(FieldConstraintDescriptor {
        kind,
        pattern,
        values,
    }) = constraint
    {
        data("the rule engine", &mut [kind, pattern, values]);
    }
    words(&mut [message_template]);
}

fn collector(collector: &mut CollectorDescriptor) {
    let CollectorDescriptor {
        name,
        input_formats,
        export,
        auto_detect,
        capability,
        report,
        capture,
        writes,
        inputs,
        answers,
        install,
        requires,
    } = collector;
    data("the collector registry and its config", &mut [name]);
    data(
        "the export collect calls, and what it is served",
        &mut [export, writes, inputs],
    );
    data(
        "the run of its program, and where its report is read",
        &mut [capability, report, capture],
    );
    data("the order collectors run in", &mut [answers]);
    data(
        "doctor and collect, which look its programs up",
        &mut [requires],
    );
    if let Some(AutoDetectConfig {
        file_patterns,
        env_vars,
        repository,
    }) = auto_detect
    {
        data("the detection", &mut [file_patterns, env_vars, repository]);
    }
    // The line a person reads and copies, and formats no host code reads.
    words(&mut [install, input_formats]);
}

fn pass(pass: &mut CompilerPassDescriptor) {
    let CompilerPassDescriptor {
        name,
        after,
        before,
        phase,
        baseline,
        computes,
        reports,
        inputs,
    } = pass;
    data(
        "the pass order and its export's name",
        &mut [name, after, before, phase],
    );
    data(
        "what the pass is served and may answer",
        &mut [baseline, computes, reports, inputs],
    );
}

fn flag(flag: &mut FeatureFlagDescriptor) {
    let FeatureFlagDescriptor {
        name,
        description,
        default_enabled,
    } = flag;
    data("the settings", &mut [name, default_enabled]);
    words(&mut [description]);
}

fn code(code: &mut CodeDescriptor) {
    let CodeDescriptor {
        code,
        title,
        explanation,
        docs,
        machine,
        reported_while,
        settled_later,
        facts,
    } = code;
    data("the code catalog", &mut [code, machine, settled_later]);
    data(
        "what decides whether the code is reported",
        &mut [reported_while, facts],
    );
    words(&mut [title, explanation, docs]);
}

fn setting(item: &mut SettingsItem) {
    match item {
        SettingsItem::Setting(SettingDescriptor {
            name,
            keys,
            field_type,
            enum_values,
            minimum,
            maximum,
            members,
            default,
            description,
            gates,
            gates_when_on,
        }) => {
            data("the settings, by name and by config key", &mut [name, keys]);
            data(
                "the setting's form, which admits a value and fills a default",
                &mut [field_type, enum_values, minimum, maximum, default],
            );
            data(
                "the severity of the codes it gates",
                &mut [gates, gates_when_on],
            );
            words(&mut [description]);
            members.iter_mut().for_each(field);
        }
        SettingsItem::Preset(PresetDescriptor { source, values }) => {
            data("the settings a preset fills", &mut [source, values]);
        }
        SettingsItem::Secret(SecretDescriptor {
            name,
            env,
            description,
        }) => {
            data(
                "the secrets: the name asked for and the variable read",
                &mut [name, env],
            );
            words(&mut [description]);
        }
        // An item the protocol could not read: nothing acts on it.
        SettingsItem::Unreadable(UnreadableItem { raw, reason }) => {
            hold_printable(raw);
            words(&mut [reason]);
        }
    }
}

fn route(route: &mut RouteDescriptor) {
    let RouteDescriptor {
        name,
        description,
        start,
        default,
        annotations,
        steps,
    } = route;
    data(
        "the route walk of trace and context",
        &mut [name, start, default],
    );
    words(&mut [description]);
    annotations.iter_mut().for_each(annotation);
    for step in steps {
        let RouteStepDescriptor {
            name,
            from,
            via,
            label,
            annotations,
        } = step;
        data("the route walk", &mut [name, from, via]);
        words(&mut [label]);
        annotations.iter_mut().for_each(annotation);
    }
}

fn annotation(annotation: &mut RouteAnnotationDescriptor) {
    let RouteAnnotationDescriptor {
        field,
        of,
        judgement,
        absent,
    } = annotation;
    data(
        "the route walk, which reads the value it names",
        &mut [field, of, judgement],
    );
    words(&mut [absent]);
}

fn capability(capability: &mut CapabilityDescriptor) {
    let CapabilityDescriptor {
        name,
        why,
        call_kinds,
        port,
    } = capability;
    data(
        "the grants, by capability and call kind",
        &mut [name, call_kinds],
    );
    words(&mut [why]);
    match port {
        PortScope::Http(scope) => data("the http port's scope check", &mut [scope]),
        PortScope::Fs(scope) => data("the fs port's scope check", &mut [scope]),
        PortScope::Git(scope) => data("the git port's scope check", &mut [scope]),
        PortScope::Process(ProcessScope {
            argv,
            deadline_ms,
            env,
            config,
            filter,
        }) => {
            data(
                "the process port, which runs it",
                &mut [argv, deadline_ms, env, filter],
            );
            if let Some(ProcessConfig { name, template }) = config {
                data("the process port, which writes the file", &mut [name]);
                file_text(template);
            }
        }
    }
}

fn checker(checker: &mut CheckerDescriptor) {
    let CheckerDescriptor {
        name,
        applies_to,
        args,
        scopes,
        codes,
        value,
        root_arg,
        when,
        description,
    } = checker;
    data(
        "the checker registry, by which a field's check is found",
        &mut [name, applies_to, when],
    );
    data(
        "the check's grants, its codes and its input",
        &mut [scopes, codes, value, root_arg],
    );
    words(&mut [description]);
    args.iter_mut().for_each(field);
}

fn context(context: &mut ContextDescriptor) {
    let ContextDescriptor {
        name,
        description,
        subject,
        agent,
        budget,
        sections,
        settings,
        records,
        stale,
    } = context;
    data(
        "the context packs, by name, subject and agent",
        &mut [name, subject, agent, budget],
    );
    data(
        "the pack's settings and its staleness check",
        &mut [settings, stale],
    );
    words(&mut [description]);
    for section in sections {
        let ContextSectionDescriptor {
            name,
            selector,
            tier,
        } = section;
        data("the pack, which selects by it", &mut [name, selector, tier]);
    }
    for record in records {
        let ContextRecordDescriptor {
            field,
            subject,
            suggestion,
        } = record;
        data("the pack's record check", &mut [field, subject]);
        words(&mut [suggestion]);
    }
}

#[cfg(test)]
mod tests {
    /// No descriptor is taken apart but whole, and no member is passed over: each is named a word, a file's text or
    /// data with its reader.
    #[test]
    fn no_member_is_passed_over() {
        for source in [include_str!("words.rs"), include_str!("words/surfaces.rs")] {
            let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
            for (at, line) in code.lines().enumerate() {
                let line = line.split("//").next().unwrap();
                for dropped in [": _", "..", "_ =>", "_,"] {
                    assert!(!line.contains(dropped), "{}: {line}", at + 1);
                }
            }
        }
    }
}
