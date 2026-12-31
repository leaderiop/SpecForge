//! A declaration's strings, each read once where the loader reads it (D-33(1), D-34(1), the owner's "Exact values, strict
//! names"). The runtime reads a handshake's and a describe's answer whole and raw; each descriptor is taken apart here
//! member by member, and each member is one of three things:
//!
//! - a word ([`words`]): prose a person or a model reads, through the display door, from the guest's raw text, so a line
//!   break in one reads `\n`, or a space where a host's front matter holds it ([`folded`]);
//! - a name ([`names`]), with the reader that acts on it named beside it: an id, a kind, a field, a route, an export, a
//!   path, a host, a version. It is exact, and it is refused when it holds a control or bidirectional character
//!   ([`Checked`]): no name needs one, and nothing downstream has to ask;
//! - a value ([`value`]), with its reader: what a program or a guest is given as it was declared (an argument of a
//!   command line, a default, an allowed value, a rule's pattern, a preset's settings, a config file's template, a
//!   schema). It is left as it is, line breaks and all. The host reads one through
//!   [`specforge_common::remedy::Values`], whose type names a door wherever it is shown. One is refused: an allowed
//!   value or a default of an entity's field that no `.spec` file can hold ([`entity_field`], D-35(7)).
//!
//! No member is passed over (no `_`, no `..`: this file's test reads it and [`surfaces`]), so a member the protocol adds
//! does not build here until it is named one of the three. A member no host code reads is a word.

use serde::Serialize;
use serde_json::Value;
use specforge_common::remedy::{Values, hold_printable, holds_unprintable, printable};
use specforge_protocol_types::{
    AutoDetectConfig, CapabilityDescriptor, CheckRef, CheckerDescriptor, CodeDescriptor,
    CollectorDescriptor, CompilerPassDescriptor, CompleteWhen, ContextDescriptor,
    ContextRecordDescriptor, ContextSectionDescriptor, DeclaredCategory, EdgeTypeDescriptor,
    EntityEnhancementDescriptor, EntityKindDescriptor, ExtensionDeclaration, FeatureFlagDescriptor,
    FieldConstraintDescriptor, FieldDescriptor, HandshakeResponse, PeerDependency, PortScope,
    PresetDescriptor, PresetEntry, ProcessConfig, ProcessScope, ProtocolError,
    RouteAnnotationDescriptor, RouteDescriptor, RouteStepDescriptor, SecretDescriptor,
    SettingDescriptor, SettingsItem, UnreadableItem, ValidationRuleDescriptor,
};

/// Whether every name of a part of a declaration is one, or what it says of the first that is not.
pub(crate) type Checked = Result<(), String>;

/// Names `reader` acts on, each named by its member: `names!("reader": id, kind)`.
macro_rules! names {
    ($reader:literal: $($member:ident),+) => {
        { $($crate::protocol::words::name($reader, stringify!($member), $member)?;)+ }
    };
}

mod surfaces;

/// `declaration`, read raw, with each of its words written through the display door and its values as they are; or the
/// describe category that holds a name which is none, and which.
pub fn written(
    mut declaration: ExtensionDeclaration,
) -> Result<ExtensionDeclaration, ProtocolError> {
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
    greeting(handshake).map_err(ProtocolError::HandshakeFailed)?;
    let of = |category: DeclaredCategory, checked: Checked| {
        checked.map_err(|reason| ProtocolError::DescribeFailed {
            category: category.name().to_string(),
            reason,
        })
    };
    of(
        DeclaredCategory::Entities,
        each("kind", entities, |k| &k.name, kind),
    )?;
    of(
        DeclaredCategory::Edges,
        each("edge", edges, |e| &e.label, edge),
    )?;
    of(
        DeclaredCategory::SharedFields,
        each("field", shared_fields, |f| &f.name, entity_field),
    )?;
    of(
        DeclaredCategory::Enhancements,
        each(
            "enhancement of",
            enhancements,
            |e| &e.target_kind,
            enhancement,
        ),
    )?;
    of(
        DeclaredCategory::ValidationRules,
        each("rule", validation_rules, |r| &r.code, rule),
    )?;
    of(DeclaredCategory::Surfaces, surfaces::surface(surfaces))?;
    of(
        DeclaredCategory::Collectors,
        each("collector", collectors, |c| &c.name, collector),
    )?;
    of(
        DeclaredCategory::Passes,
        each("pass", passes, |p| &p.name, pass),
    )?;
    of(
        DeclaredCategory::FeatureFlags,
        each("flag", feature_flags, |f| &f.name, flag),
    )?;
    of(
        DeclaredCategory::Codes,
        each("code", codes, |c| &c.code, code),
    )?;
    of(
        DeclaredCategory::Settings,
        each("setting", settings, named, setting),
    )?;
    of(
        DeclaredCategory::Routes,
        each("route", routes, |r| &r.name, route),
    )?;
    of(
        DeclaredCategory::Capabilities,
        each("capability", capabilities, |c| &c.name, capability),
    )?;
    of(
        DeclaredCategory::Checkers,
        each("checker", checkers, |c| &c.name, checker),
    )?;
    of(
        DeclaredCategory::Contexts,
        each("context", contexts, |c| &c.name, context),
    )?;
    Ok(declaration)
}

/// Each of `items` read by `read`; what one of them refuses is told of the `what` it is, by its name.
fn each<T>(
    what: &str,
    items: &mut [T],
    named: fn(&T) -> &str,
    read: impl Fn(&mut T) -> Checked,
) -> Checked {
    for item in items {
        read(item).map_err(|why| format!("{what} '{}': {why}", printable(named(item))))?;
    }
    Ok(())
}

/// Words: each through the display door, on one line, a line break in one read as `\n`.
fn words(members: &mut [&mut dyn Word]) {
    for member in members {
        member.write(&|text| printable(text).into());
    }
}

/// Words a host reads in a file's front matter, whose syntax is a line: [`words`], a line break in one read as a space
/// (D-34(8)).
fn folded(members: &mut [&mut dyn Word]) {
    fn fold(text: &str) -> String {
        let lines = text.split(['\n', '\r']).map(str::trim);
        let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
        printable(&lines.join(" ")).into()
    }
    for member in members {
        member.write(&fold);
    }
}

/// A member that holds words.
trait Word {
    fn write(&mut self, written: &dyn Fn(&str) -> String);
}

impl Word for String {
    fn write(&mut self, written: &dyn Fn(&str) -> String) {
        *self = written(self);
    }
}

impl<T: Word> Word for Option<T> {
    fn write(&mut self, written: &dyn Fn(&str) -> String) {
        self.iter_mut().for_each(|word| word.write(written));
    }
}

impl<T: Word> Word for Vec<T> {
    fn write(&mut self, written: &dyn Fn(&str) -> String) {
        self.iter_mut().for_each(|word| word.write(written));
    }
}

/// A name `reader` acts on, of any type: each string it holds, a key too, is one a name may be.
fn name<T: Serialize>(reader: &str, member: &str, held: &T) -> Checked {
    let held = serde_json::to_value(held).map_err(|e| format!("its {member} is no JSON: {e}"))?;
    match no_name(&held) {
        None => Ok(()),
        Some(text) => Err(format!(
            "its {member} '{}' holds a control or bidirectional character, which a name may not (read by {reader})",
            printable(text)
        )),
    }
}

/// The first string of `held`, a value or a key, that no name may be.
fn no_name(held: &Value) -> Option<&str> {
    match held {
        Value::String(text) => holds_unprintable(text).then_some(text.as_str()),
        Value::Array(items) => items.iter().find_map(no_name),
        Value::Object(members) => members.iter().find_map(|(key, item)| {
            holds_unprintable(key)
                .then_some(key.as_str())
                .or_else(|| no_name(item))
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => None,
    }
}

/// A field's check: its checker, and each branch's.
fn check(check: &CheckRef) -> Checked {
    match check {
        CheckRef::One { checker, args } => {
            names!("the checker registry": checker);
            for (argument, given) in args {
                names!("the checker's arguments": argument);
                value(
                    "the checker, which a field's value is given to with it",
                    given,
                );
            }
            Ok(())
        }
        CheckRef::AnyOf { any_of } => any_of.iter().try_for_each(self::check),
    }
}

/// What a settings item is called: a setting's name, a preset's source, a secret's name.
fn named(item: &SettingsItem) -> &str {
    match item {
        SettingsItem::Setting(setting) => &setting.name,
        SettingsItem::Preset(preset) => &preset.source,
        SettingsItem::Secret(secret) => &secret.name,
        SettingsItem::Unreadable(UnreadableItem { raw, reason }) => {
            raw["name"].as_str().unwrap_or(reason)
        }
    }
}

/// A value `_reader` is given as it was declared: nothing here changes it, and nothing refuses it.
fn value<T: ?Sized>(_reader: &'static str, _held: &T) {}

pub(crate) fn greeting(handshake: &mut HandshakeResponse) -> Checked {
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
    names!("the loader's version check": protocol_version, sandbox_policy);
    names!("the registries, the lock and the routes": name, version, ext_short);
    names!("the build's provider check": providers);
    names!("the export migrate calls": migration_hook);
    names!("the diagrams' colour attribute": theme_color);
    each("peer", peer_dependencies, |p| &p.name, peer)?;
    value("the parser of the project it starts", starter_template);
    words(&mut [description, keywords]);
    Ok(())
}

fn peer(peer: &mut PeerDependency) -> Checked {
    let PeerDependency {
        name,
        version,
        optional,
    } = peer;
    names!("the peer resolver and the lock": name, version, optional);
    Ok(())
}

fn kind(kind: &mut EntityKindDescriptor) -> Checked {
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
    names!("the kind registry, by which a block is parsed": name, keyword);
    names!("the graph build and the checks": testable, singleton, supports_verify, incremental, has_body_parser, open_fields, contract_target, declares_types, append_only, never_inferred);
    names!("the verify check": verify_kinds);
    names!("the scope, the identity and the writer checks": scoped_by, writer, schemes, result);
    if let Some(CompleteWhen { field, values }) = complete_when {
        names!("the completeness check": field);
        value(
            "the completeness check, which compares a field's value",
            values,
        );
    }
    names!("the editor's legend and icons": semantic_token, lsp_icon);
    names!("the diagrams' node attributes": dot_shape, dot_color, dot_fillcolor);
    words(&mut [description, inference_guide, lifecycle_field]);
    each("field", fields, |f| &f.name, entity_field)?;
    Ok(())
}

/// A field an entity is written with: [`field`], and a `.spec` file can hold each allowed value and default of it and
/// of its members (D-35(7)).
fn entity_field(declared: &mut FieldDescriptor) -> Checked {
    field(declared)?;
    writable(declared)
}

/// No `.spec` file holds a control or bidirectional character but a tab and a line break (E001), and a quoted value has
/// no escape for another: such a value could be allowed, and no entity could be written with it.
fn writable(field: &mut FieldDescriptor) -> Checked {
    let default = field.declared_default().into_iter();
    let default = default.map(|text| ("default_value", text));
    let allowed = field.allowed().into_iter();
    for (member, text) in default.chain(allowed.map(|text| ("enum_values", text))) {
        if holds_unprintable(&text.exact().replace(['\t', '\n', '\r'], "")) {
            return Err(format!(
                "its {member} '{}' holds a control or bidirectional character, which no .spec file can hold, so no \
                 entity could be written with it",
                printable(text.exact())
            ));
        }
    }
    each("member", &mut field.members, |f| &f.name, writable)
}

fn field(field: &mut FieldDescriptor) -> Checked {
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
    names!("the field registry and the field's form": name, field_type, required);
    names!("the graph's edges": edge, target_kind, target_kinds, inverse_of);
    names!("the field's form, which bounds a value": minimum, maximum);
    value("the field's form, which fills a default", default_value);
    value("the field's form, which admits a value", enum_values);
    names!("the obligations and the proof": normative, exempts_obligations, derived_from, proof_role);
    names!("the emitters' choice of a heading": headline);
    names!("the writer and the history checks": writer, immutable, append_only);
    names!("the value checks": checks_while);
    checks.iter().try_for_each(check)?;
    words(&mut [description]);
    each("member", members, |f| &f.name, self::field)?;
    Ok(())
}

fn edge(edge: &mut EdgeTypeDescriptor) -> Checked {
    let EdgeTypeDescriptor {
        label,
        description,
        source_kind,
        target_kind,
        edge_style,
        edge_color,
        edge_arrowhead,
    } = edge;
    names!("the edge registry": label, source_kind, target_kind);
    names!("the diagrams' edge attributes": edge_style, edge_color, edge_arrowhead);
    words(&mut [description]);
    Ok(())
}

fn enhancement(enhancement: &mut EntityEnhancementDescriptor) -> Checked {
    let EntityEnhancementDescriptor {
        target_kind,
        fields,
        verify_kinds,
    } = enhancement;
    names!("the kind registry": target_kind);
    names!("the verify check": verify_kinds);
    each("field", fields, |f| &f.name, entity_field)?;
    Ok(())
}

fn rule(rule: &mut ValidationRuleDescriptor) -> Checked {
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
    names!("the code catalog and the severity settings": code, severity);
    names!("the rule engine": check, target_kind, edge_type, field, target_extension);
    names!("the export a custom rule calls": wasm_function);
    names!("the judged rules": judged);
    if let Some(FieldConstraintDescriptor {
        kind,
        pattern,
        values,
    }) = constraint
    {
        names!("the rule engine": kind);
        value("the rule engine, which matches a field's value", pattern);
        value("the rule engine, which compares a field's value", values);
    }
    words(&mut [message_template]);
    Ok(())
}

fn collector(collector: &mut CollectorDescriptor) -> Checked {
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
    names!("the collector registry and its config": name);
    names!("the export collect calls, and what it is served": export, writes, inputs);
    names!("the run of its program, and where its report is read": capability, report, capture);
    names!("the order collectors run in": answers);
    names!("doctor and collect, which look its programs up": requires);
    if let Some(AutoDetectConfig {
        file_patterns,
        env_vars,
        repository,
    }) = auto_detect
    {
        names!("the detection": file_patterns, env_vars, repository);
    }
    // The line a person reads and copies, and formats no host code reads.
    words(&mut [install, input_formats]);
    Ok(())
}

fn pass(pass: &mut CompilerPassDescriptor) -> Checked {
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
    names!("the pass order and its export's name": name, after, before, phase);
    names!("what the pass is served and may answer": baseline, computes, reports, inputs);
    Ok(())
}

fn flag(flag: &mut FeatureFlagDescriptor) -> Checked {
    let FeatureFlagDescriptor {
        name,
        description,
        default_enabled,
    } = flag;
    names!("the settings": name, default_enabled);
    words(&mut [description]);
    Ok(())
}

fn code(code: &mut CodeDescriptor) -> Checked {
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
    names!("the code catalog": code, machine, settled_later);
    names!("what decides whether the code is reported": reported_while, facts);
    words(&mut [title, explanation, docs]);
    Ok(())
}

fn setting(item: &mut SettingsItem) -> Checked {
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
            names!("the settings, by name and by config key": name, keys);
            names!("the setting's form, which bounds a value": field_type, minimum, maximum);
            value("the setting's form, which fills a default", default);
            value("the setting's form, which admits a value", enum_values);
            names!("the severity of the codes it gates": gates, gates_when_on);
            words(&mut [description]);
            each("member", members, |f| &f.name, field)?;
        }
        SettingsItem::Preset(PresetDescriptor { source, values }) => {
            names!("the setting whose value picks an entry": source);
            for (picked, entry) in values.iter() {
                let PresetEntry {
                    settings,
                    severities,
                } = entry;
                value("the setting whose value picks an entry", picked);
                names!("the severity of the codes it presets": severities);
                for (setting, preset) in settings {
                    names!("the settings a preset fills": setting);
                    value("the settings a preset fills", preset);
                }
            }
        }
        SettingsItem::Secret(SecretDescriptor {
            name,
            env,
            description,
        }) => {
            names!("the secrets: the name asked for and the variable read": name, env);
            words(&mut [description]);
        }
        // An item the protocol could not read: nothing acts on it.
        SettingsItem::Unreadable(UnreadableItem { raw, reason }) => {
            hold_printable(raw);
            words(&mut [reason]);
        }
    }
    Ok(())
}

fn route(route: &mut RouteDescriptor) -> Checked {
    let RouteDescriptor {
        name,
        description,
        start,
        default,
        annotations,
        steps,
    } = route;
    names!("the route walk of trace and context": name, start, default);
    words(&mut [description]);
    each(
        "annotation",
        annotations,
        |a| a.field.as_deref().unwrap_or_default(),
        annotation,
    )?;
    each("step", steps, |s| &s.name, step)?;
    Ok(())
}

fn step(step: &mut RouteStepDescriptor) -> Checked {
    let RouteStepDescriptor {
        name,
        from,
        via,
        label,
        annotations,
    } = step;
    names!("the route walk": name, from, via);
    words(&mut [label]);
    each(
        "annotation",
        annotations,
        |a| a.field.as_deref().unwrap_or_default(),
        annotation,
    )?;
    Ok(())
}

fn annotation(annotation: &mut RouteAnnotationDescriptor) -> Checked {
    let RouteAnnotationDescriptor {
        field,
        of,
        judgement,
        absent,
    } = annotation;
    names!("the route walk, which reads the value it names": field, of, judgement);
    words(&mut [absent]);
    Ok(())
}

fn capability(capability: &mut CapabilityDescriptor) -> Checked {
    let CapabilityDescriptor {
        name,
        why,
        call_kinds,
        port,
    } = capability;
    names!("the grants, by capability and call kind": name, call_kinds);
    words(&mut [why]);
    match port {
        PortScope::Http(scope) => names!("the http port's scope check": scope),
        PortScope::Fs(scope) => names!("the fs port's scope check": scope),
        PortScope::Git(scope) => names!("the git port's scope check": scope),
        PortScope::Process(ProcessScope {
            argv,
            deadline_ms,
            env,
            config,
            filter,
        }) => {
            names!("the process port, which runs it": deadline_ms, env);
            value("the program the process port runs", argv);
            value("the program the process port runs", filter);
            if let Some(ProcessConfig { name, template }) = config {
                names!("the process port, which writes the file": name);
                value("the program that reads the file", template);
            }
        }
    }
    Ok(())
}

fn checker(checker: &mut CheckerDescriptor) -> Checked {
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
    names!("the checker registry, by which a field's check is found": name, applies_to, when);
    names!("the check's grants, its codes and its input": scopes, codes, value, root_arg);
    words(&mut [description]);
    each("argument", args, |a| &a.name, field)?;
    Ok(())
}

fn context(context: &mut ContextDescriptor) -> Checked {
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
    names!("the context packs, by name, subject and agent": name, subject, agent, budget);
    names!("the pack's settings and its staleness check": settings, stale);
    words(&mut [description]);
    each("section", sections, |s| &s.name, section)?;
    each("record of", records, |r| &r.field, record)?;
    Ok(())
}

fn section(section: &mut ContextSectionDescriptor) -> Checked {
    let ContextSectionDescriptor {
        name,
        selector,
        tier,
    } = section;
    names!("the pack, which selects by it": name, selector, tier);
    Ok(())
}

fn record(record: &mut ContextRecordDescriptor) -> Checked {
    let ContextRecordDescriptor {
        field,
        subject,
        suggestion,
    } = record;
    names!("the pack's record check": field, subject);
    words(&mut [suggestion]);
    Ok(())
}

#[cfg(test)]
mod tests {
    /// No descriptor is taken apart but whole, and no member is passed over: each is named a word, or a name
    /// or a value with its reader.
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
