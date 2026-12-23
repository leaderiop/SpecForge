//! What an extension contributes to the surfaces: commands, MCP tools and resources, prompts, agents, skills, slash
//! commands and hooks, each member a word or data ([`super`]).

use super::{data, words};
use specforge_protocol_types::{
    AgentDescriptor, Attribution, CommandArgDescriptor, CommandDescriptor, HookDescriptor,
    McpResourceDescriptor, McpToolDescriptor, PromptArgDescriptor, PromptDescriptor, PromptStep,
    SkillDescriptor, SlashCommandDescriptor, SurfaceDescriptor,
};

pub(super) fn surface(surface: &mut SurfaceDescriptor) {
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
        id,
        title,
        description,
        category,
        export,
        args,
        writes,
        human,
        imports,
        gates,
        subject,
        inputs,
    } = command;
    data("the command and tool routes", &mut [id, category]);
    data("the export a run calls", &mut [export]);
    data(
        "the run: what it may do and what it is served",
        &mut [writes, human, imports, inputs],
    );
    data("the entry gate", &mut [gates, subject]);
    words(&mut [title, description]);
    for arg in args {
        let CommandArgDescriptor {
            name,
            arg_type,
            required,
            default_value,
            description,
            minimum,
        } = arg;
        data(
            "the arg rule, which admits a value and fills a default",
            &mut [name, arg_type, required, default_value, minimum],
        );
        words(&mut [description]);
    }
}

fn tool(tool: &mut McpToolDescriptor) {
    let McpToolDescriptor {
        name,
        description,
        category,
        export,
        input_schema,
        output_schema,
    } = tool;
    data("the tool routes", &mut [name, category]);
    data("the export a call runs", &mut [export]);
    data(
        "the check of a call's arguments and of its answer",
        &mut [input_schema, output_schema],
    );
    words(&mut [description]);
}

fn resource(resource: &mut McpResourceDescriptor) {
    let McpResourceDescriptor {
        uri_template,
        name,
        description,
        export,
        mime_type,
    } = resource;
    data(
        "the resource routes: what a read names",
        &mut [uri_template],
    );
    data("the export a read calls", &mut [export]);
    // What a client shows: no host code reads a MIME type, and none holds a credential's shape.
    words(&mut [name, description, mime_type]);
}

fn prompt(prompt: &mut PromptDescriptor) {
    let PromptDescriptor {
        id,
        title,
        description,
        export,
        args,
        gates,
        subject,
        steps,
        inputs,
        when,
        attribution,
    } = prompt;
    data("the prompt routes", &mut [id, when]);
    data(
        "the export a render calls, and what it is served",
        &mut [export, inputs],
    );
    data("the entry gate", &mut [gates, subject]);
    words(&mut [title, description]);
    for arg in args {
        let PromptArgDescriptor {
            name,
            field_type,
            enum_values,
            target_kind,
            minimum,
            maximum,
            required,
            default,
            description,
            rest,
        } = arg;
        data(
            "the arg's form, which admits a value and fills a default",
            &mut [
                name,
                field_type,
                enum_values,
                target_kind,
                minimum,
                maximum,
                required,
                default,
                rest,
            ],
        );
        words(&mut [description]);
    }
    for step in steps {
        let PromptStep {
            id,
            title,
            command,
            agent,
            prompt,
        } = step;
        data(
            "the render, which looks each step's gate and target up",
            &mut [id, command, agent, prompt],
        );
        words(&mut [title]);
    }
    credit(attribution);
}

fn agent(agent: &mut AgentDescriptor) {
    let AgentDescriptor {
        id,
        description,
        tools,
        model,
        effort,
        color,
        variants,
        variant_setting,
        when,
        attribution,
    } = agent;
    data("the host file's name and the render's export", &mut [id]);
    data(
        "the host's front matter, which the host acts on",
        &mut [tools, model, effort, color],
    );
    data(
        "the choice of a variant and of what is installed",
        &mut [variants, variant_setting, when],
    );
    words(&mut [description]);
    credit(attribution);
}

fn skill(skill: &mut SkillDescriptor) {
    let SkillDescriptor {
        id,
        description,
        tools,
        argument_hint,
        when,
        attribution,
    } = skill;
    data("the host file's name and the render's export", &mut [id]);
    data(
        "the host's front matter, which the host acts on",
        &mut [tools],
    );
    data("the choice of what is installed", &mut [when]);
    words(&mut [description, argument_hint]);
    credit(attribution);
}

fn slash(slash: &mut SlashCommandDescriptor) {
    let SlashCommandDescriptor {
        prompt,
        command,
        argument_hint,
        tools,
        effort,
        when,
        attribution,
    } = slash;
    data(
        "the routes: what the slash command runs",
        &mut [prompt, command],
    );
    data(
        "the host's front matter, which the host acts on",
        &mut [tools, effort],
    );
    data("the choice of what is installed", &mut [when]);
    words(&mut [argument_hint]);
    credit(attribution);
}

fn hook(hook: &mut HookDescriptor) {
    let HookDescriptor {
        id,
        description,
        event,
        tools,
        paths,
        timeout_ms,
        on_failure,
        writes,
        when,
        hosts,
        inputs,
        export,
    } = hook;
    data(
        "the hook routes and the host's hook file",
        &mut [id, event, hosts, when],
    );
    data(
        "the filter of the events it is called for",
        &mut [tools, paths],
    );
    data(
        "the run of the hook",
        &mut [timeout_ms, on_failure, writes, inputs, export],
    );
    words(&mut [description]);
}

/// Where a contribution came from: a notice a person reads, which nothing acts on.
fn credit(attribution: &mut Option<Attribution>) {
    if let Some(Attribution {
        upstream,
        path,
        version,
        license,
        copyright,
    }) = attribution
    {
        words(&mut [upstream, path, version, license, copyright]);
    }
}
