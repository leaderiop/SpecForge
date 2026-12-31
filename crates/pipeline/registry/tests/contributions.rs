//! What the registry makes of the agents, skills, slash commands and hooks an extension declares (ADR 0292): one
//! namespace of host file names per project, hook routes, and a contribution it refuses dropped with a W021.

use serde_json::{Value, json};
use specforge_protocol_types::ExtensionDeclaration;
use specforge_registry::{RegistryBuild, build_registries};
use specforge_test_macros::test as specforge_test;

fn declaration(name: &str, short: &str, extras: Value) -> ExtensionDeclaration {
    let mut wire = json!({
        "handshake": {
            "protocol_version": "1.10.0", "name": name, "version": "1.0.0", "peer_dependencies": [],
            "sandbox_policy": null, "ext_short": short,
        },
    });
    for (key, value) in extras.as_object().unwrap() {
        wire[key] = value.clone();
    }
    serde_json::from_value(wire).unwrap()
}

/// `@t/core` (short `t`): the kind `phase`, the bool setting `workflow.on`, the string setting `models.planner`,
/// a prompt `plan_phase`, and `surfaces` merged over that.
fn core(surfaces: Value) -> ExtensionDeclaration {
    let mut all = json!({
        "prompts": [{"id": "plan_phase", "title": "P", "description": "P", "export": "prompt__plan_phase"}],
    });
    for (key, value) in surfaces.as_object().unwrap() {
        all[key] = value.clone();
    }
    declaration(
        "@t/core",
        "t",
        json!({
            "entities": [{"name": "phase", "keyword": "phase"}],
            "settings": [
                {"kind": "setting", "name": "workflow.on", "field_type": "bool", "default": true},
                {"kind": "setting", "name": "models.planner", "field_type": "string", "default": "standard"},
                {"kind": "setting", "name": "count", "field_type": "integer", "default": 1},
            ],
            "surfaces": all,
        }),
    )
}

fn w021(build: &RegistryBuild) -> Vec<String> {
    build
        .diagnostics()
        .filter(|d| d.code == "W021")
        .map(|d| d.message.to_string())
        .collect()
}

/// The registry's answers, as the pins read them.
mod asked {
    use super::RegistryBuild;

    pub fn agents(build: &RegistryBuild) -> Vec<String> {
        build.agents().map(|a| a.item.id.clone()).collect()
    }
    pub fn hooks(build: &RegistryBuild) -> Vec<String> {
        build.hooks().map(|h| h.item.id.clone()).collect()
    }
    /// The host names kept across skills and slash commands.
    pub fn skills_and_slashes(build: &RegistryBuild) -> usize {
        build.skills().count() + build.slash_commands().count()
    }
    /// The extension and description of the agent `id`.
    pub fn agent(build: &RegistryBuild, id: &str) -> Option<(String, String)> {
        build
            .agent(id)
            .map(|(extension, a)| (extension.to_string(), a.description.clone()))
    }
}

fn hook(id: &str, event: &str, extra: Value) -> Value {
    let mut hook =
        json!({"id": id, "description": id, "event": event, "export": format!("hook__{id}")});
    for (key, value) in extra.as_object().unwrap() {
        hook[key] = value.clone();
    }
    hook
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_host_name_claimed_twice_is_e039() {
    // The slash command of the prompt `plan_phase` is named `t-plan-phase`, as is this skill.
    let build = build_registries(vec![core(json!({
        "skills": [{"id": "t-plan-phase", "description": "S"}],
        "slash_commands": [{"prompt": "plan_phase"}],
        "agents": [{"id": "t-x", "description": "A"}],
    }))]);
    let e039: Vec<String> = build
        .diagnostics()
        .filter(|d| d.code == "E039")
        .map(|d| d.message.to_string())
        .collect();
    assert_eq!(e039.len(), 1, "{e039:#?}");
    assert!(e039[0].contains("t-plan-phase"), "{e039:#?}");
    assert_eq!(asked::skills_and_slashes(&build), 1, "one claimant is kept");
    assert_eq!(asked::agents(&build).len(), 1, "an unrelated name is kept");
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_contribution_the_registry_refuses_is_w021() {
    let refused = [
        (
            "agent",
            json!({"id": "t-badtool", "description": "A", "tools": ["teleport"]}),
        ),
        (
            "agent",
            json!({"id": "t-badmodel", "description": "A", "model": "gigantic"}),
        ),
        (
            "agent",
            json!({"id": "t-ghostsetting", "description": "A", "model": "setting:nope"}),
        ),
        (
            "agent",
            json!({"id": "t-novariant", "description": "A", "variants": ["compact"]}),
        ),
        ("agent", json!({"id": "Bad_Id", "description": "A"})),
    ];
    let mut agents: Vec<Value> =
        vec![json!({"id": "t-fine", "description": "A", "tools": ["read"]})];
    agents.extend(refused.iter().map(|(_, a)| a.clone()));
    let build = build_registries(vec![core(json!({
        "agents": agents,
        "slash_commands": [{"prompt": "nowhere"}],
        "hooks": [
            hook("fine", "pre_tool", json!({"tools": ["write"]})),
            hook("tools_on_session", "session_start", json!({"tools": ["read"]})),
            hook("slow", "pre_tool", json!({"timeout_ms": 60000})),
            hook("zero", "pre_tool", json!({"timeout_ms": 0})),
            hook("writing_statusline", "statusline", json!({"writes": true})),
            hook("not_bool", "pre_tool", json!({"when": "models.planner"})),
            hook("wrong_export", "pre_tool", json!({"export": "cmd__wrong_export"})),
            hook("elsewhere", "pre_tool", json!({"hosts": ["windsurf"]})),
            hook("cursor_only", "pre_tool", json!({"hosts": ["cursor"]})),
            hook("from_the_future", "a_future_event", json!({})),
            hook("git_on_a_non_setting", "pre_tool", json!({"inputs": [{"input": "git", "when": "models.nope"}]})),
            hook("watch_nothing", "file_changed", json!({})),
            hook("watch_with_tools", "file_changed", json!({"paths": ["specforge.json"], "tools": ["write"]})),
            hook("watch_a_glob", "file_changed", json!({"paths": ["*.json"]})),
            hook("watch_nested", "file_changed", json!({"paths": ["config/app.json"]})),
            hook("reads_no_setting", "pre_tool", json!({"inputs": [{"input": "setting", "extension": "@t/ui", "name": ""}]})),
            hook("reads_own_setting", "pre_tool", json!({"inputs": [{"input": "setting", "extension": "@t/core", "name": "models.planner"}]})),
            hook("reads_a_peer_setting", "pre_tool", json!({"inputs": [{"input": "setting", "extension": "@t/ui", "name": "workflow.ui_phase"}]})),
            hook("watch_a_file", "file_changed", json!({"paths": ["specforge.json"]})),
        ],
    }))]);
    let messages = w021(&build);
    for named in [
        "t-badtool",
        "t-badmodel",
        "t-ghostsetting",
        "t-novariant",
        "Bad_Id",
        "nowhere",
        "tools_on_session",
        "slow",
        "zero",
        "writing_statusline",
        "not_bool",
        "wrong_export",
        "elsewhere",
        "from_the_future",
        "git_on_a_non_setting",
        "watch_nothing",
        "watch_with_tools",
        "watch_a_glob",
        "watch_nested",
        "reads_no_setting",
        "reads_own_setting",
    ] {
        let hits = messages
            .iter()
            .filter(|m| m.contains(&format!("'{named}'")))
            .count();
        assert_eq!(hits, 1, "{named}: {messages:#?}");
    }
    assert_eq!(asked::agents(&build), ["t-fine"]);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("its host 'windsurf' is not claude-code, codex or cursor")),
        "{messages:#?}"
    );
    assert_eq!(
        asked::hooks(&build),
        [
            "fine",
            "cursor_only",
            "reads_no_setting",
            "reads_own_setting",
            "reads_a_peer_setting",
            "watch_a_file"
        ]
    );
    for why in [
        "its event is one this host does not know",
        "a file_changed hook names the files it watches in paths",
        "the event 'file_changed' takes no tools",
        "declares the input '@t/ui:', which is not served: it does not name an extension and a setting",
        "declares the input '@t/core:models.planner', which is not served: it names its own extension: read it with Settings::current",
        "a file_changed hook's paths are file names, not globs: '*.json'",
        "a file_changed hook's paths are bare file names of the project root, not 'config/app.json'",
    ] {
        assert!(
            messages.iter().any(|m| m.contains(why)),
            "{why}: {messages:#?}"
        );
    }
}

#[specforge_test(requirement = "FEATURE-028")]
fn an_input_its_call_kind_is_not_served_is_w021_and_served_empty() {
    let build = build_registries(vec![core(json!({
        "commands": [{"id": "go", "title": "Go", "description": "Go", "export": "cmd__go",
                      "inputs": [{"input": "state"}, {"input": "git"}, {"input": "state"}]}],
        "prompts": [{"id": "plan_phase", "title": "P", "description": "P", "export": "prompt__plan_phase",
                     "inputs": [{"input": "graph"}, {"input": "tests"}]}],
        "hooks": [hook("guard", "pre_tool", json!({"inputs": [
            {"input": "files", "name": "src", "glob": "src/**"}, {"input": "git", "status": true}]}))],
    }))]);
    let messages = w021(&build);
    for said in [
        "command 'go' declares the input 'git', which is not served: its kind of call is not served it",
        "command 'go' declares the input 'state', which is not served: it is declared twice",
        "prompt 'plan_phase' declares the input 'tests', which is not served: its kind of call is not served it",
        "hook 'guard' declares the input 'files', which is not served: its kind of call is not served it",
    ] {
        assert!(
            messages.iter().any(|m| m.contains(said)),
            "{said}: {messages:#?}"
        );
    }
    assert_eq!(messages.len(), 4, "{messages:#?}");
    // Each call is kept: an input is served empty, never the call refused.
    assert_eq!(asked::hooks(&build), ["guard"]);
    let served = |kind, input| specforge_registry::served(kind, &input);
    use specforge_protocol_types::Input;
    use specforge_registry::CallKind;
    assert!(served(CallKind::Pass, Input::Tests) && !served(CallKind::Command, Input::Tests));
    assert!(served(CallKind::Hook, Input::git()) && !served(CallKind::Prompt, Input::git()));
    assert!(served(
        CallKind::Collector,
        Input::Files(Default::default())
    ));
    assert!(!served(CallKind::Hook, Input::Files(Default::default())));
}

#[specforge_test(requirement = "FEATURE-128")]
fn a_check_outcomes_input_on_a_pass_is_w021_and_served_empty() {
    use specforge_protocol_types::Input;
    use specforge_registry::{CallKind, served};
    for kind in [
        CallKind::Pass,
        CallKind::Command,
        CallKind::Prompt,
        CallKind::Hook,
    ] {
        assert!(!served(kind, &Input::CheckOutcomes), "{kind:?}");
    }
    assert!(served(CallKind::Collector, &Input::CheckOutcomes));
    let build = build_registries(vec![core(json!({
        "commands": [{"id": "go", "title": "Go", "description": "Go", "export": "cmd__go",
                      "inputs": [{"input": "check_outcomes"}]}],
    }))]);
    let w021 = w021(&build);
    assert_eq!(w021.len(), 1, "{w021:#?}");
    assert!(w021[0].contains("the input 'check_outcomes'"), "{w021:#?}");
}

#[specforge_test(requirement = "FEATURE-013")]
fn the_registry_answers_an_agent_by_id() {
    let build = build_registries(vec![core(json!({
        "agents": [{"id": "t-plan-checker", "description": "Checks"}],
    }))]);
    let (extension, description) =
        asked::agent(&build, "t-plan-checker").expect("the agent is declared");
    assert_eq!(extension, "@t/core");
    assert_eq!(description, "Checks");
    assert!(asked::agent(&build, "t-nobody").is_none());
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_judge_naming_no_agent_of_its_extension_is_w112() {
    let rule = |code: &str, judge: &str| {
        json!({"code": code, "severity": "warning", "check": "judged", "message_template": "{id} does not hold",
               "target_kind": "phase",
               "judged": {"judge": judge, "outcomes": ["passed", "issues"], "passing": ["passed"],
                          "targets": [{"kind": "phase", "inputs": [{"name": "phase", "selector": "self"}]}]}})
    };
    let mut declaration =
        core(json!({"agents": [{"id": "t-plan-checker", "description": "Checks"}]}));
    declaration.validation_rules = serde_json::from_value(json!([
        rule("W311", "t-plan-checker"),
        rule("W312", "t-nobody"),
    ]))
    .unwrap();
    let build = build_registries(vec![declaration]);
    let w112: Vec<String> = build
        .diagnostics()
        .filter(|d| d.code == "W112")
        .map(|d| d.message.to_string())
        .collect();
    assert_eq!(w112.len(), 1, "{w112:#?}");
    assert!(w112[0].contains("t-nobody"), "{w112:#?}");
    assert_eq!(
        build
            .rules()
            .judged()
            .filter(|r| r.code.ends_with("W311"))
            .count(),
        1,
        "the rule with an agent is kept"
    );
}

#[specforge_test(requirement = "FEATURE-125")]
fn each_when_name_is_a_bool_setting() {
    let build = build_registries(vec![core(json!({
        "agents": [
            {"id": "t-fine", "description": "A", "when": ["workflow.on", "workflow.on"]},
            {"id": "t-ghost", "description": "A", "when": ["workflow.on", "nope"]},
            {"id": "t-text", "description": "A", "when": ["models.planner"]},
        ],
        "prompts": [
            {"id": "plan_phase", "title": "P", "description": "P", "export": "prompt__plan_phase",
             "when": ["workflow.on", "count"]},
        ],
    }))]);
    let messages = w021(&build);
    assert_eq!(asked::agents(&build), ["t-fine"]);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("'t-ghost'") && m.contains("'nope'")),
        "{messages:#?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("'t-text'")),
        "{messages:#?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("'plan_phase'") && m.contains("'count'")),
        "{messages:#?}"
    );
}

/// The commands of `@t/core` an engine tool class may name: `stats` reads, `approve` is human-attested.
fn commands() -> Value {
    json!([
        {"id": "stats", "title": "S", "description": "S", "export": "cmd__stats"},
        {"id": "approve", "title": "A", "description": "A", "export": "cmd__approve", "human": true, "writes": true},
    ])
}

#[specforge_test(requirement = "FEATURE-013")]
fn an_engine_tool_class_names_a_tool_a_group_or_a_declared_command() {
    let tools = json!([
        "read",
        "specforge:trace",
        "specforge:reads",
        "specforge:t.stats"
    ]);
    let build = build_registries(vec![core(json!({
        "commands": commands(),
        "agents": [{"id": "t-checker", "description": "A", "tools": tools}],
        "skills": [{"id": "t-skill", "description": "S", "tools": tools}],
        "slash_commands": [{"command": "stats", "tools": tools}],
    }))]);
    assert_eq!(w021(&build), Vec::<String>::new());
    assert_eq!(asked::agents(&build), ["t-checker"]);
    assert_eq!(asked::skills_and_slashes(&build), 2);
    let (_, agent) = build.agent("t-checker").unwrap();
    assert_eq!(agent.tools, tools.as_array().unwrap().clone());
}

#[specforge_test(requirement = "FEATURE-013")]
fn an_engine_tool_class_the_registry_refuses_is_w021() {
    let agent =
        |id: &str, class: &str| json!({"id": id, "description": "A", "tools": ["read", class]});
    let build = build_registries(vec![core(json!({
        "commands": commands(),
        "agents": [
            agent("t-fine", "specforge:navigation"),
            agent("t-nope", "specforge:nope"),
            agent("t-no-command", "specforge:t.nope"),
            agent("t-human", "specforge:t.approve"),
            agent("t-server", "mcp:specforge/*"),
        ],
        "hooks": [
            hook("engine_hook", "pre_tool", json!({"tools": ["specforge:query"]})),
            hook("host_hook", "pre_tool", json!({"tools": ["write"]})),
        ],
    }))]);
    let messages = w021(&build);
    for (named, why) in [
        (
            "t-nope",
            "its tool class 'specforge:nope' names no engine tool, engine group or command an agent may run",
        ),
        (
            "t-no-command",
            "its tool class 'specforge:t.nope' names no engine tool",
        ),
        (
            "t-human",
            "its tool class 'specforge:t.approve' names 't.approve', which only a person runs",
        ),
        (
            "t-server",
            "its tool class 'mcp:specforge/*' names SpecForge's own server",
        ),
        (
            "engine_hook",
            "its tool class 'specforge:query' is on a hook",
        ),
    ] {
        let hits: Vec<&String> = messages
            .iter()
            .filter(|m| m.contains(&format!("'{named}'")))
            .collect();
        assert_eq!(hits.len(), 1, "{named}: {messages:#?}");
        assert!(hits[0].contains(why), "{named}: {hits:#?}");
    }
    assert_eq!(messages.len(), 5, "{messages:#?}");
    assert_eq!(asked::agents(&build), ["t-fine"]);
    assert_eq!(asked::hooks(&build), ["host_hook"]);
}

#[specforge_test(requirement = "FEATURE-013")]
fn an_engine_tool_class_naming_a_refused_command_is_w021() {
    // `--format` is the host's own option: no surface serves a command whose arg takes it.
    let refused = json!({"id": "dump", "title": "D", "description": "D", "export": "cmd__dump",
        "args": [{"name": "format", "arg_type": "string"}]});
    let build = build_registries(vec![core(json!({
        "commands": [commands()[0].clone(), refused],
        "agents": [
            {"id": "t-fine", "description": "A", "tools": ["read", "specforge:t.stats"]},
            {"id": "t-refused", "description": "A", "tools": ["read", "specforge:t.dump"]},
        ],
    }))]);
    let messages = w021(&build);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(
        messages[0].contains("'t-refused'")
            && messages[0].contains("its tool class 'specforge:t.dump' names no engine tool"),
        "{messages:#?}"
    );
    assert_eq!(asked::agents(&build), ["t-fine"]);
}

/// The routes a build keeps: the commands and prompts, the slash commands, the hooks.
fn routed(build: &RegistryBuild) -> Vec<String> {
    let commands = build.commands().routed().iter();
    commands
        .map(|r| format!("{} {}", r.short(), r.cli_name()))
        .chain((build.prompts().iter()).map(|p| format!("{} prompt {}", p.short(), p.cli_name())))
        .chain(build.slash_commands().map(|s| format!("/{}", s.name())))
        .chain(build.hooks().map(|h| h.route()))
        .collect()
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_tool_class_and_a_hooks_path_hold_only_what_a_host_reads_as_a_name() {
    let refused = [
        "a;b", "a b", "a$b", "a`b", "a'b", "a\"b", "a|b", "a,b", "a\\b", "a(b", "a\u{e9}", "a/b",
    ];
    let mut agents = vec![
        json!({"id": "t-fine", "description": "A", "tools": ["mcp:plugin_context7-x.y/*", "mcp:a/get_*.v-2"]}),
    ];
    let mut hooks = vec![hook(
        "fine",
        "pre_tool",
        json!({"tools": ["mcp:a/b*"], "paths": ["{spec_root}/**/*.spec", "a?/@b/c-d_e=f+g~/*.{md,txt}", "caf\u{e9}"]}),
    )];
    for (at, text) in refused.iter().enumerate() {
        agents.push(json!({"id": format!("t-tool{at}"), "description": "A", "tools": [format!("mcp:s/{text}")]}));
        if !text.contains('/') {
            let class = format!("mcp:{text}/t");
            hooks.push(hook(
                &format!("server{at}"),
                "pre_tool",
                json!({"tools": [class]}),
            ));
        }
        if !text.contains(['/', ',', '\u{e9}']) {
            hooks.push(hook(
                &format!("path{at}"),
                "pre_tool",
                json!({"paths": [text]}),
            ));
        }
    }
    agents.push(json!({"id": "t-server", "description": "A", "tools": ["mcp:a*/t"]}));
    let count = agents.len() + hooks.len() - 2;
    let build = build_registries(vec![core(json!({"agents": agents, "hooks": hooks}))]);
    assert_eq!(asked::agents(&build), ["t-fine"]);
    assert_eq!(asked::hooks(&build), ["fine"]);
    let messages = w021(&build);
    assert_eq!(messages.len(), count, "{messages:#?}");
    for why in [
        "its tool class 'mcp:s/a;b' is not mcp:<server>/<tool>",
        "its tool class 'mcp:a*/t' is not mcp:<server>/<tool>",
        "its path 'a$b' holds '$'",
    ] {
        assert!(
            messages.iter().any(|m| m.contains(why)),
            "{why}: {messages:#?}"
        );
    }
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_command_whose_id_or_argument_is_no_name_is_not_served() {
    let command = |id: &str, arg: &str| {
        json!({"id": id, "title": "S", "description": "S", "export": "cmd__s",
               "args": [{"name": arg, "arg_type": "string"}]})
    };
    let mut commands = vec![
        command("go_on", "sortOrder"),
        command("list-all", "sort-by"),
    ];
    for id in [
        "",
        "a=b",
        "a b",
        "$(x)",
        "a:b",
        "a,b",
        "../x",
        "caf\u{e9}",
        "-x",
        "1a",
        "a\nb",
    ] {
        commands.push(command(id, "fine"));
        commands.push(command("fine", id));
    }
    let build = build_registries(vec![core(json!({"commands": commands}))]);
    assert_eq!(
        routed(&build),
        ["t go-on", "t list-all", "t prompt plan-phase"]
    );
    let messages = w021(&build);
    assert_eq!(messages.len(), 22, "{messages:#?}");
    for why in [
        "command 'a=b' of '@t/core' is not served: its id is not a name",
        "command 'fine' of '@t/core' is not served: its argument name 'a=b' is not a name",
    ] {
        assert!(
            messages.iter().any(|m| m.contains(why)),
            "{why}: {messages:#?}"
        );
    }
}

#[specforge_test(requirement = "FEATURE-028")]
fn nothing_is_routed_under_a_short_name_e030_reports() {
    let surfaces = json!({
        "commands": [{"id": "go", "title": "G", "description": "G", "export": "cmd__go"}],
        "prompts": [{"id": "plan", "title": "P", "description": "P", "export": "prompt__plan"}],
        "slash_commands": [{"command": "go"}],
        "hooks": [hook("g", "pre_tool", json!({}))],
        "agents": [{"id": "x-agent", "description": "A"}],
    });
    let of = |name: &str, short: Option<&str>, surfaces: &Value| {
        let mut d = declaration(name, "s", json!({"surfaces": surfaces}));
        d.handshake.ext_short = short.map(str::to_string);
        d
    };
    for (name, short, said) in [
        (
            "@t/x",
            Some("x;touch RAN;y"),
            "ext_short 'x;touch RAN;y' is not lowercase kebab case",
        ),
        (
            "@t/My.Tools",
            None,
            "its default short name 'My.Tools' is not lowercase kebab case",
        ),
    ] {
        let build = build_registries(vec![of(name, short, &surfaces)]);
        assert_eq!(routed(&build), Vec::<String>::new(), "{name}");
        // What no short name routes is kept.
        assert_eq!(asked::agents(&build), ["x-agent"]);
        let e030: Vec<_> = build.diagnostics().filter(|d| d.code == "E030").collect();
        assert_eq!(e030.len(), 1, "{e030:#?}");
        assert!(e030[0].message.contains(said), "{e030:#?}");
        // One member under it is enough to be told.
        for one in ["commands", "prompts", "hooks"] {
            let build = build_registries(vec![of(name, short, &json!({one: surfaces[one]}))]);
            assert_eq!(
                build.diagnostics().filter(|d| d.code == "E030").count(),
                1,
                "{one}"
            );
        }
    }
    // A name that routes nothing needs no short name.
    let build = build_registries(vec![of(
        "@t/My.Tools",
        None,
        &json!({"agents": surfaces["agents"]}),
    )]);
    assert_eq!(build.diagnostics().count(), 0);
}
