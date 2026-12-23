//! What an extension contributes to the surfaces: commands, MCP tools and resources, prompts, agents, skills, slash
//! commands and hooks, each member a word, a name or a value ([`super`]).

use super::{Checked, each, folded, value, words};
use specforge_common::remedy::schema_names;
use specforge_protocol_types::{
    AgentDescriptor, Attribution, CommandArgDescriptor, CommandDescriptor, HookDescriptor,
    McpResourceDescriptor, McpToolDescriptor, PromptArgDescriptor, PromptDescriptor, PromptStep,
    SkillDescriptor, SlashCommandDescriptor, SurfaceDescriptor,
};

pub(super) fn surface(surface: &mut SurfaceDescriptor) -> Checked {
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
    each("command", commands, |i| &i.id, command)?;
    each("tool", mcp_tools, |i| &i.name, tool)?;
    each("resource", mcp_resources, |i| &i.name, resource)?;
    each("prompt", prompts, |i| &i.id, prompt)?;
    each("agent", agents, |i| &i.id, agent)?;
    each("skill", skills, |i| &i.id, skill)?;
    each(
        "slash command of",
        slash_commands,
        |s| {
            s.prompt
                .as_ref()
                .or(s.command.as_ref())
                .map_or("", String::as_str)
        },
        slash,
    )?;
    each("hook", hooks, |i| &i.id, hook)?;
    Ok(())
}

fn command(command: &mut CommandDescriptor) -> Checked {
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
    names!("the command and tool routes": id, category);
    names!("the export a run calls": export);
    names!("the run: what it may do and what it is served": writes, human, imports, inputs);
    names!("the entry gate": gates, subject);
    folded(&mut [title, description]);
    each("argument", args, |a| &a.name, command_arg)?;
    Ok(())
}

fn command_arg(arg: &mut CommandArgDescriptor) -> Checked {
    let CommandArgDescriptor {
        name,
        arg_type,
        required,
        default_value,
        description,
        minimum,
    } = arg;
    names!("the arg rule, which reads a value": name, required, minimum);
    value("the arg rule, which admits a value", arg_type);
    value("the arg rule, which fills a default", default_value);
    words(&mut [description]);
    Ok(())
}

fn tool(tool: &mut McpToolDescriptor) -> Checked {
    let McpToolDescriptor {
        name,
        description,
        category,
        export,
        input_schema,
        output_schema,
    } = tool;
    names!("the tool routes": name, category);
    names!("the export a call runs": export);
    // A list shows a property's name exact, for a call to use: a name, inside a value.
    let read = "a call, which names a property by it";
    super::name(read, "input_schema", &schema_names(input_schema))?;
    super::name(
        read,
        "output_schema",
        &output_schema.as_ref().map(schema_names),
    )?;
    value("the check of a call's arguments", input_schema);
    value("the check of a call's answer", output_schema);
    words(&mut [description]);
    Ok(())
}

fn resource(resource: &mut McpResourceDescriptor) -> Checked {
    let McpResourceDescriptor {
        uri_template,
        name,
        description,
        export,
        mime_type,
    } = resource;
    names!("the resource routes: what a read names": uri_template);
    names!("the export a read calls": export);
    // What a client shows: no host code reads a MIME type, and none holds a credential's shape.
    words(&mut [name, description, mime_type]);
    Ok(())
}

fn prompt(prompt: &mut PromptDescriptor) -> Checked {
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
    names!("the prompt routes": id, when);
    names!("the export a render calls, and what it is served": export, inputs);
    names!("the entry gate": gates, subject);
    folded(&mut [title, description]);
    each("argument", args, |a| &a.name, prompt_arg)?;
    each("step", steps, |s| &s.id, step)?;
    credit(attribution);
    Ok(())
}

fn prompt_arg(arg: &mut PromptArgDescriptor) -> Checked {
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
    names!("the arg's form, which reads a value": name, field_type, target_kind, minimum, maximum, required, rest);
    value("the arg's form, which admits a value", enum_values);
    value("the arg's form, which fills a default", default);
    words(&mut [description]);
    Ok(())
}

fn step(step: &mut PromptStep) -> Checked {
    let PromptStep {
        id,
        title,
        command,
        agent,
        prompt,
    } = step;
    names!("the render, which looks each step's gate and target up": id, command, agent, prompt);
    words(&mut [title]);
    Ok(())
}

fn agent(agent: &mut AgentDescriptor) -> Checked {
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
    names!("the host file's name and the render's export": id);
    names!("the host's front matter, which the host acts on": tools, model, effort, color);
    names!("the choice of a variant and of what is installed": variants, variant_setting, when);
    folded(&mut [description]);
    credit(attribution);
    Ok(())
}

fn skill(skill: &mut SkillDescriptor) -> Checked {
    let SkillDescriptor {
        id,
        description,
        tools,
        argument_hint,
        when,
        attribution,
    } = skill;
    names!("the host file's name and the render's export": id);
    names!("the host's front matter, which the host acts on": tools);
    names!("the choice of what is installed": when);
    folded(&mut [description, argument_hint]);
    credit(attribution);
    Ok(())
}

fn slash(slash: &mut SlashCommandDescriptor) -> Checked {
    let SlashCommandDescriptor {
        prompt,
        command,
        argument_hint,
        tools,
        effort,
        when,
        attribution,
    } = slash;
    names!("the routes: what the slash command runs": prompt, command);
    names!("the host's front matter, which the host acts on": tools, effort);
    names!("the choice of what is installed": when);
    folded(&mut [argument_hint]);
    credit(attribution);
    Ok(())
}

fn hook(hook: &mut HookDescriptor) -> Checked {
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
    names!("the hook routes and the host's hook file": id, event, hosts, when);
    names!("the filter of the events it is called for": tools, paths);
    names!("the run of the hook": timeout_ms, on_failure, writes, inputs, export);
    words(&mut [description]);
    Ok(())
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
