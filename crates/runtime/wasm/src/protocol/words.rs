//! A declaration's words, written by the loader through the display door (D-32(2), the owner's "Type them all"). The
//! runtime reads a handshake's and a describe's answer whole, never masked when it decodes it; the loader reads it
//! into the protocol's own descriptors, then writes each word they hold (a description, a title, a message, a guide, a
//! template: prose a person or a model reads) through the display door, so no surface shows one unmasked, and keeps
//! as written every name, kind, field, label, export, pattern, path and value a program acts on: a kind, a field or an
//! entity the guest names is exact. A starter template and a process's config template are files a person reads:
//! through the door with their lines (ADR 0244). A JSON schema of an MCP tool, and a settings item the protocol could
//! not read, are untyped: every string in them through the door, as before. Each descriptor is taken apart whole (no
//! `..`), so a field the protocol adds does not build here until it is named a word or data.

use specforge_common::remedy::{hold_printable, printable, printable_lines};
use specforge_protocol_types::{
    AgentDescriptor, Attribution, CapabilityDescriptor, CheckerDescriptor, CodeDescriptor,
    CommandArgDescriptor, CommandDescriptor, ContextDescriptor, ContextRecordDescriptor,
    EdgeTypeDescriptor, EntityEnhancementDescriptor, EntityKindDescriptor, ExtensionDeclaration,
    FeatureFlagDescriptor, FieldDescriptor, HandshakeResponse, HookDescriptor,
    McpResourceDescriptor, McpToolDescriptor, PortScope, ProcessConfig, ProcessScope,
    PromptArgDescriptor, PromptDescriptor, PromptStep, RouteAnnotationDescriptor, RouteDescriptor,
    RouteStepDescriptor, SecretDescriptor, SettingDescriptor, SettingsItem, SkillDescriptor,
    SlashCommandDescriptor, SurfaceDescriptor, UnreadableItem, ValidationRuleDescriptor,
};

/// `declaration`, read whole, with each of its words written through the display door and its data as written.
pub(crate) fn written(mut declaration: ExtensionDeclaration) -> ExtensionDeclaration {
    let ExtensionDeclaration {
        handshake,
        entities,
        edges,
        shared_fields,
        enhancements,
        validation_rules,
        surfaces,
        collectors: _,
        passes: _,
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
    surface(surfaces);
    feature_flags.iter_mut().for_each(flag);
    codes.iter_mut().for_each(code);
    settings.iter_mut().for_each(setting);
    routes.iter_mut().for_each(route);
    capabilities.iter_mut().for_each(capability);
    checkers.iter_mut().for_each(checker);
    contexts.iter_mut().for_each(context);
    declaration
}

/// A word: through the display door, on one line.
fn word(text: &mut String) {
    *text = printable(text).into();
}

fn some_word(text: &mut Option<String>) {
    if let Some(text) = text {
        word(text);
    }
}

/// A file's text a person reads: through the display door with its lines.
fn file_text(text: &mut String) {
    *text = printable_lines(text).into();
}

fn greeting(handshake: &mut HandshakeResponse) {
    let HandshakeResponse {
        protocol_version: _,
        name: _,
        version: _,
        peer_dependencies: _,
        sandbox_policy: _,
        starter_template,
        migration_hook: _,
        theme_color: _,
        ext_short: _,
        description,
        keywords,
        providers: _,
    } = handshake;
    if let Some(template) = starter_template {
        file_text(template);
    }
    some_word(description);
    keywords.iter_mut().for_each(word);
}

fn kind(kind: &mut EntityKindDescriptor) {
    let EntityKindDescriptor {
        name: _,
        keyword: _,
        description,
        fields,
        testable: _,
        singleton: _,
        supports_verify: _,
        incremental: _,
        has_body_parser: _,
        open_fields: _,
        semantic_token: _,
        lsp_icon: _,
        dot_shape: _,
        dot_color: _,
        dot_fillcolor: _,
        verify_kinds: _,
        inference_guide,
        contract_target: _,
        declares_types: _,
        lifecycle_field: _,
        scoped_by: _,
        append_only: _,
        never_inferred: _,
        writer: _,
        schemes: _,
        result: _,
        complete_when: _,
    } = kind;
    some_word(description);
    some_word(inference_guide);
    fields.iter_mut().for_each(field);
}

fn field(field: &mut FieldDescriptor) {
    let FieldDescriptor {
        name: _,
        field_type: _,
        required: _,
        description,
        edge: _,
        target_kind: _,
        default_value: _,
        enum_values: _,
        inverse_of: _,
        normative: _,
        exempts_obligations: _,
        headline: _,
        derived_from: _,
        proof_role: _,
        members,
        target_kinds: _,
        minimum: _,
        maximum: _,
        writer: _,
        immutable: _,
        append_only: _,
        checks: _,
        checks_while: _,
    } = field;
    some_word(description);
    members.iter_mut().for_each(self::field);
}

fn edge(edge: &mut EdgeTypeDescriptor) {
    let EdgeTypeDescriptor {
        label: _,
        description,
        source_kind: _,
        target_kind: _,
        edge_style: _,
        edge_color: _,
        edge_arrowhead: _,
    } = edge;
    some_word(description);
}

fn enhancement(enhancement: &mut EntityEnhancementDescriptor) {
    let EntityEnhancementDescriptor {
        target_kind: _,
        fields,
        verify_kinds: _,
    } = enhancement;
    fields.iter_mut().for_each(field);
}

fn rule(rule: &mut ValidationRuleDescriptor) {
    let ValidationRuleDescriptor {
        code: _,
        severity: _,
        message_template,
        check: _,
        target_kind: _,
        edge_type: _,
        field: _,
        constraint: _,
        wasm_function: _,
        target_extension: _,
        judged: _,
    } = rule;
    word(message_template);
}

fn surface(surface: &mut SurfaceDescriptor) {
    let SurfaceDescriptor {
        commands,
        mcp_tools,
        mcp_resources,
        prompts,
        agents,
        skills,
        slash_commands,
        hooks,
    } = surface;
    commands.iter_mut().for_each(command);
    mcp_tools.iter_mut().for_each(tool);
    mcp_resources.iter_mut().for_each(resource);
    prompts.iter_mut().for_each(prompt);
    agents.iter_mut().for_each(agent);
    skills.iter_mut().for_each(skill);
    slash_commands.iter_mut().for_each(slash);
    hooks.iter_mut().for_each(hook);
}

fn command(command: &mut CommandDescriptor) {
    let CommandDescriptor {
        id: _,
        title,
        description,
        category: _,
        export: _,
        args,
        writes: _,
        human: _,
        imports: _,
        gates: _,
        subject: _,
        inputs: _,
    } = command;
    word(title);
    word(description);
    for arg in args {
        let CommandArgDescriptor {
            name: _,
            arg_type: _,
            required: _,
            default_value: _,
            description,
            minimum: _,
        } = arg;
        some_word(description);
    }
}

fn tool(tool: &mut McpToolDescriptor) {
    let McpToolDescriptor {
        name: _,
        description,
        category: _,
        export: _,
        input_schema,
        output_schema,
    } = tool;
    word(description);
    // A schema is untyped JSON: every string in it (a property's description) through the door, as before.
    hold_printable(input_schema, &[]);
    if let Some(schema) = output_schema {
        hold_printable(schema, &[]);
    }
}

fn resource(resource: &mut McpResourceDescriptor) {
    let McpResourceDescriptor {
        uri_template: _,
        name,
        description,
        export: _,
        mime_type: _,
    } = resource;
    // Its name is what a client shows; its URI template is what a call reads.
    word(name);
    some_word(description);
}

fn prompt(prompt: &mut PromptDescriptor) {
    let PromptDescriptor {
        id: _,
        title,
        description,
        export: _,
        args,
        gates: _,
        subject: _,
        steps,
        inputs: _,
        when: _,
        attribution,
    } = prompt;
    word(title);
    word(description);
    for arg in args {
        let PromptArgDescriptor {
            name: _,
            field_type: _,
            enum_values: _,
            target_kind: _,
            minimum: _,
            maximum: _,
            required: _,
            default: _,
            description,
            rest: _,
        } = arg;
        some_word(description);
    }
    for step in steps {
        let PromptStep {
            id: _,
            title,
            command: _,
            agent: _,
            prompt: _,
        } = step;
        word(title);
    }
    credit(attribution);
}

fn agent(agent: &mut AgentDescriptor) {
    let AgentDescriptor {
        id: _,
        description,
        tools: _,
        model: _,
        effort: _,
        color: _,
        variants: _,
        variant_setting: _,
        when: _,
        attribution,
    } = agent;
    word(description);
    credit(attribution);
}

fn skill(skill: &mut SkillDescriptor) {
    let SkillDescriptor {
        id: _,
        description,
        tools: _,
        argument_hint,
        when: _,
        attribution,
    } = skill;
    word(description);
    some_word(argument_hint);
    credit(attribution);
}

fn slash(slash: &mut SlashCommandDescriptor) {
    let SlashCommandDescriptor {
        prompt: _,
        command: _,
        argument_hint,
        tools: _,
        effort: _,
        when: _,
        attribution,
    } = slash;
    some_word(argument_hint);
    credit(attribution);
}

fn hook(hook: &mut HookDescriptor) {
    let HookDescriptor {
        id: _,
        description,
        event: _,
        tools: _,
        paths: _,
        timeout_ms: _,
        on_failure: _,
        writes: _,
        when: _,
        hosts: _,
        inputs: _,
        export: _,
    } = hook;
    word(description);
}

/// Where a contribution came from: its upstream, path, version and licence as written; its copyright line a word.
fn credit(attribution: &mut Option<Attribution>) {
    if let Some(Attribution {
        upstream: _,
        path: _,
        version: _,
        license: _,
        copyright,
    }) = attribution
    {
        word(copyright);
    }
}

fn flag(flag: &mut FeatureFlagDescriptor) {
    let FeatureFlagDescriptor {
        name: _,
        description,
        default_enabled: _,
    } = flag;
    some_word(description);
}

fn code(code: &mut CodeDescriptor) {
    let CodeDescriptor {
        code: _,
        title,
        explanation,
        docs,
        machine: _,
        reported_while: _,
        settled_later: _,
        facts: _,
    } = code;
    word(title);
    word(explanation);
    some_word(docs);
}

fn setting(item: &mut SettingsItem) {
    match item {
        SettingsItem::Setting(SettingDescriptor {
            name: _,
            keys: _,
            field_type: _,
            enum_values: _,
            minimum: _,
            maximum: _,
            members,
            default: _,
            description,
            gates: _,
            gates_when_on: _,
        }) => {
            some_word(description);
            members.iter_mut().for_each(field);
        }
        SettingsItem::Preset(_) => {}
        SettingsItem::Secret(SecretDescriptor {
            name: _,
            env: _,
            description,
        }) => some_word(description),
        // An item the protocol could not read: untyped, every string through the door, as before.
        SettingsItem::Unreadable(UnreadableItem { raw, reason }) => {
            hold_printable(raw, &[]);
            word(reason);
        }
    }
}

fn route(route: &mut RouteDescriptor) {
    let RouteDescriptor {
        name: _,
        description,
        start: _,
        default: _,
        annotations,
        steps,
    } = route;
    some_word(description);
    annotations.iter_mut().for_each(annotation);
    for step in steps {
        let RouteStepDescriptor {
            name: _,
            from: _,
            via: _,
            label,
            annotations,
        } = step;
        some_word(label);
        annotations.iter_mut().for_each(annotation);
    }
}

fn annotation(annotation: &mut RouteAnnotationDescriptor) {
    let RouteAnnotationDescriptor {
        field: _,
        of: _,
        judgement: _,
        absent,
    } = annotation;
    some_word(absent);
}

fn capability(capability: &mut CapabilityDescriptor) {
    let CapabilityDescriptor {
        name: _,
        why,
        call_kinds: _,
        port,
    } = capability;
    word(why);
    if let PortScope::Process(ProcessScope {
        argv: _,
        deadline_ms: _,
        env: _,
        config: Some(ProcessConfig { name: _, template }),
        filter: _,
    }) = port
    {
        file_text(template);
    }
}

fn checker(checker: &mut CheckerDescriptor) {
    let CheckerDescriptor {
        name: _,
        applies_to: _,
        args,
        scopes: _,
        codes: _,
        value: _,
        root_arg: _,
        when: _,
        description,
    } = checker;
    some_word(description);
    args.iter_mut().for_each(field);
}

fn context(context: &mut ContextDescriptor) {
    let ContextDescriptor {
        name: _,
        description,
        subject: _,
        agent: _,
        budget: _,
        sections: _,
        settings: _,
        records,
        stale: _,
    } = context;
    some_word(description);
    for record in records {
        let ContextRecordDescriptor {
            field: _,
            subject: _,
            suggestion,
        } = record;
        some_word(suggestion);
    }
}
