//! Upstream's own vectors through the port. The Cursor cases are `tests/cursor-conversion.test.cjs`'; the filter and
//! neutralising cases are `tests/runtime-converters.test.cjs`' (`#4482`, `#766`). Both files are vendored beside the
//! source. A case the port does not do is named and skipped: the frontmatter and file name of a skill or agent
//! (`convertClaudeCommandToCursorSkill`'s `name:`, `convertClaudeAgentToCursorAgent`), and the install-side path rewrite
//! `_applyRuntimeRewrites(cursor)`, which runs after references are re-pointed (D-r42-5). The cases of
//! `#5447` (Antigravity tool names and its block-list `tools` field) are skipped: Antigravity is not a host here.

use super::*;

const SOURCE: &str = include_str!(crate::snapshot!("src/runtime-artifact-conversion.cts"));

/// Cursor's `preserves slash for slash commands in markdown body`.
#[test]
fn cursor_conversion_matches_upstreams_vectors() {
    let out = to_cursor("Next:\n/gsd:execute-phase 17\n/gsd-help\ngsd:progress\n");
    assert!(out.contains("/gsd-execute-phase 17"), "{out}");
    assert!(out.contains("/gsd-help"), "{out}");
    assert!(out.contains("gsd-progress"), "{out}");
    assert!(!out.contains("/gsd:execute-phase"), "{out}");
    // The rewrites of `convertClaudeToCursorMarkdown`, one line each.
    let converted = to_cursor(
        "Bash(ls) and Edit(f) and AskUserQuestion\nTask(subagent_type=\"general-purpose\")\nSee ./CLAUDE.md, `CLAUDE.md` and .claude/skills/x\nThis is Claude Code.\n",
    );
    assert_eq!(
        converted,
        "Shell(ls) and StrReplace(f) and conversational prompting\nTask(subagent_type=\"generalPurpose\")\nSee .cursor/rules/, `.cursor/rules/` and .cursor/skills/x\nThis is Cursor.\n"
    );
}

#[test]
fn cursor_keeps_claude_code_inside_a_runtime_compatibility_table() {
    let text = "Claude Code runs it.\n<runtime_compatibility>\n| Claude Code | yes |\n</runtime_compatibility>\nClaude Code again.";
    assert_eq!(
        to_cursor(text),
        "Cursor runs it.\n<runtime_compatibility>\n| Claude Code | yes |\n</runtime_compatibility>\nCursor again."
    );
}

#[test]
fn cursor_drops_the_claude_code_bug_workarounds() {
    let text = "keep\n**Known Claude Code bug (classifyHandoffIfNeeded):** text\n- **classifyHandoffIfNeeded false failure:** more\nkeep too\n";
    assert_eq!(to_cursor(text), "keep\nkeep too\n");
}

/// `neutralizeAgentReferences` (#766).
#[test]
fn codex_conversion_matches_upstreams_vectors() {
    let n = |text: &str| neutralize_agent_references(text, "AGENTS.md");
    assert_eq!(
        n("Claude handles these decisions. Claude should read the file."),
        "the agent handles these decisions. the agent should read the file."
    );
    let kept = "This is a Claude Code bug. Use Claude Code settings. Use Claude Opus for planning. Claude Sonnet for execution. Claude Haiku for research.";
    assert_eq!(n(kept), kept);
    let out = n("Read CLAUDE.md for project instructions. Check ./CLAUDE.md if exists.");
    assert!(
        out.contains("AGENTS.md") && !out.contains("CLAUDE.md"),
        "{out}"
    );
    assert!(neutralize_agent_references("Read CLAUDE.md.", "GEMINI.md").contains("GEMINI.md"));
    let out = n("Do NOT load full `AGENTS.md` files — they contain agent definitions.");
    assert!(!out.contains("Do NOT load full"), "{out}");
    let kept = "The claude-ctx session and claude-code package.";
    assert_eq!(n(kept), kept);
    assert_eq!(n("Claude.md stays"), "Claude.md stays");
}

/// #5715 / #5906: Claude Code's own `.claude`-prefixed files are no config dir. The look-alike forms of
/// `tests/path-replacement.test.cjs` (`default-install output for .claude look-alikes`, `.claude.json and .claude.d
/// style names keep their bytes`, `.claude-plugin and .claudeignore are left alone`) stay byte-identical through the
/// Codex and Cursor conversions; the config dir itself is still rewritten. Cursor's is upstream's rule; Codex's is
/// ours (`[codex-config-dir-boundary]`, `the_codex_boundary_is_ours_and_rewrites_no_form_upstream_keeps`).
#[test]
fn claude_json_and_claude_plugin_survive_the_codex_and_cursor_conversions() {
    for form in [
        "~/.claude.json",
        "~/.claude-plugin",
        "$HOME/.claude.json",
        "$HOME/.claude-plugin",
        "./.claude.json",
        "~/.claude-plugin/q",
        "./.claude-plugin/x",
        ".claude-plugin/plugin.json",
        "$HOME/.claude.d/x",
        "~/.claude-",
        "~/.claudex",
        "$HOME/.claudex",
        "./.claude-x",
        "./.claudex",
    ] {
        assert_eq!(codex_paths(form), form, "codex");
        assert_eq!(bare_dot_claude(form), form, "bare");
        assert_eq!(cursor_paths(form), form, "cursor");
    }
    assert_eq!(
        codex_paths(
            "~/.claude/x, $HOME/.claude/y, ./.claude/z, .claude/skills/q, ~/.claude and ~/.claude."
        ),
        "~/.codex/x, $HOME/.codex/y, ./.codex/z, .codex/skills/q, ~/.codex and ~/.codex."
    );
    assert_eq!(
        cursor_paths(
            "~/.claude/x, $HOME/.claude/y, ./.claude/z, ~/.claude, $HOME/.claude and ./.claude."
        ),
        "~/.cursor/x, ~/.cursor/y, ./.cursor/z, ~/.cursor, ~/.cursor and ./.cursor."
    );
}

/// `[codex-config-dir-boundary]`: v1.24.0's `convertClaudeToCodexMarkdown` still ends the home forms at `\b`, so it
/// turns Claude Code's own `~/.claude.json`, `~/.claude-plugin`, `~/.claude-work` and `~/.claude.d` into `.codex` names;
/// ours ends them at #5715's config-dir boundary and keeps them. Each row is one input, upstream's output (its rules,
/// `:2228-2241`, on a scratch regex oracle) and ours: ours is upstream's or the input, never a third text.
#[test]
fn the_codex_boundary_is_ours_and_rewrites_no_form_upstream_keeps() {
    for rule in [
        r"converted.replace(/\$HOME\/\.claude\b/g, '$HOME/.codex');",
        r"converted.replace(/~\/\.claude\b/g, '~/.codex');",
    ] {
        assert!(SOURCE.contains(rule), "{rule}");
    }
    for (input, upstream, ours) in [
        ("~/.claude.json", "~/.codex.json", "~/.claude.json"),
        (
            "$HOME/.claude.json",
            "$HOME/.codex.json",
            "$HOME/.claude.json",
        ),
        (
            "~/.claude-plugin/x",
            "~/.codex-plugin/x",
            "~/.claude-plugin/x",
        ),
        (
            "$HOME/.claude-plugin",
            "$HOME/.codex-plugin",
            "$HOME/.claude-plugin",
        ),
        ("~/.claude-work/x", "~/.codex-work/x", "~/.claude-work/x"),
        ("~/.claude.d/x", "~/.codex.d/x", "~/.claude.d/x"),
        ("~/.claude", "~/.codex", "~/.codex"),
        ("$HOME/.claude", "$HOME/.codex", "$HOME/.codex"),
        ("~/.claude.", "~/.codex.", "~/.codex."),
        (
            "~/.claude and $HOME/.claude,",
            "~/.codex and $HOME/.codex,",
            "~/.codex and $HOME/.codex,",
        ),
        ("~/.claudeish", "~/.claudeish", "~/.claudeish"),
        ("~/.claude/agents", "~/.codex/agents", "~/.codex/agents"),
    ] {
        assert_eq!(to_codex(input), ours, "{input}");
        assert!(ours == upstream || ours == input, "{input}: a third text");
    }
}

/// The skill mentions of `convertSlashCommandsToCodexSkillMentions` (#712).
#[test]
fn codex_skill_mentions_leave_paths_alone() {
    assert_eq!(
        codex_skill_mentions("run /gsd:plan-phase 3"),
        "run $gsd-plan-phase 3"
    );
    assert_eq!(
        codex_skill_mentions("then `/gsd-execute-phase` ok"),
        "then `$gsd-execute-phase` ok"
    );
    assert_eq!(codex_skill_mentions("(/gsd-help)"), "($gsd-help)");
    let path = "see `/gsd-core/workflows/update.md` and /gsd-core/bin/x";
    assert_eq!(codex_skill_mentions(path), path);
    assert_eq!(codex_skill_mentions("a/gsd-help"), "a/gsd-help");
}

#[test]
fn codex_drops_clear_and_moves_paths() {
    assert_eq!(to_codex("run `/clear` then:\nnext"), "run next");
    assert_eq!(to_codex("a\n/clear\nb"), "a\n\nb");
    let out =
        to_codex("see ~/.claude/skills and $HOME/.claude and .claude/commands and x.claude/y");
    assert_eq!(
        out,
        "see ~/.codex/skills and $HOME/.codex and .codex/commands and x.claude/y"
    );
}

/// `#4482`: a Copilot-only note leaves nothing, and a mixed one keeps its neutral part.
#[test]
fn a_runtime_note_for_another_host_is_dropped() {
    let note = "<runtime_note runtime=\"opencode\">\nOnly OpenCode.\n</runtime_note>\n<objective>Keep me.</objective>";
    assert_eq!(
        filter_runtime_notes(note, "codex"),
        "\n<objective>Keep me.</objective>"
    );
    assert_eq!(
        filter_runtime_notes(
            "<runtime_note runtime=\"codex\">\nFor Codex.\n</runtime_note>",
            "codex"
        ),
        "<runtime_note>\nFor Codex.\n</runtime_note>"
    );
}

#[test]
fn copilot_paragraphs_are_dropped_off_copilot() {
    let note = "<runtime_note>\n**Copilot (VS Code):** Use `vscode_askquestions`.\n\n**TEXT_MODE fallback:** Keep me.\n</runtime_note>";
    for host in ["codex", "cursor", "opencode", "claude"] {
        let out = filter_runtime_notes(note, host);
        assert!(!out.contains("vscode_askquestions"), "{host}: {out}");
        assert!(out.contains("TEXT_MODE fallback"), "{host}: {out}");
    }
    assert_eq!(filter_runtime_notes(note, "copilot"), note);
    let only =
        "<runtime_note>\n**Copilot (VS Code):** Use `vscode_askquestions`.\n</runtime_note>\nafter";
    assert_eq!(filter_runtime_notes(only, "codex"), "\nafter");
    let other =
        "<runtime_note>\n**OpenCode:** Keep this runtime-specific guidance.\n</runtime_note>";
    assert_eq!(filter_runtime_notes(other, "codex"), other);
}

#[test]
fn claude_code_gets_the_text_raw() {
    let text = "Claude and ~/.claude/x /gsd:y $ARGUMENTS";
    assert_eq!(convert("claude-code", text), text);
    assert_eq!(header("claude-code"), "");
}

#[test]
fn the_codex_header_has_no_invocation_section_and_no_resolve_model() {
    let header = header("codex");
    assert!(header.starts_with("<codex_skill_adapter>"), "{header}");
    assert!(
        header.trim_end().ends_with("</codex_skill_adapter>"),
        "{header}"
    );
    assert!(!header.contains("## A."), "section A is the trampoline's");
    assert!(
        !header.contains("resolve-model") && !header.contains("gsd_run"),
        "{header}"
    );
    assert!(
        !header.contains("{{GSD_ARGS}}"),
        "the arguments are already in the text"
    );
    assert!(header.contains("## B. AskUserQuestion") && header.contains("## C. Task()"));
    let cursor = super::header("cursor");
    assert!(
        cursor.contains("## D. Subagent Spawning") && !cursor.contains("## A."),
        "{cursor}"
    );
}

/// The lines of the template literal that returns `adapter` in the vendored source, with `\`` unescaped.
fn upstream_lines(adapter: &str) -> Vec<String> {
    let start = SOURCE
        .find(&format!("return `<{adapter}>"))
        .expect("the adapter in the source");
    let end = SOURCE[start..]
        .find(&format!("</{adapter}>`"))
        .expect("its end")
        + start;
    SOURCE[start + "return `".len()..end + adapter.len() + 3]
        .replace("\\`", "`")
        .split('\n')
        .map(String::from)
        .collect()
}

/// The header lines this port rewrote (D-r42-7, D-r42-12): the arguments are text already, and the model resolution is
/// gone because the installed agent carries its model and effort.
const REWRITTEN: [&str; 4] = [
    "- When `request_user_input` is rejected or unavailable, activate TEXT_MODE: behave as if `--text` were among the arguments, so the workflow's built-in text-mode branching takes over. Present every `AskUserQuestion` call as a plain-text numbered list, then stop and wait for the user's reply. Do NOT pick a default and continue (#3018 / #3808).",
    "- The installed agent carries its own model and effort: do not resolve them. Pass `reasoning_effort` only when the",
    "  workflow names one and the visible `spawn_agent` schema advertises it; do not invent one-off effort literals in",
    "  workflow prose.",
];

#[test]
fn adapter_header_lines_are_upstreams() {
    for (adapter, header) in [
        ("codex_skill_adapter", headers::CODEX),
        ("cursor_skill_adapter", headers::CURSOR),
    ] {
        let theirs = upstream_lines(adapter);
        for line in header.split('\n') {
            assert!(
                theirs.iter().any(|t| t == line) || REWRITTEN.contains(&line),
                "{adapter}: a line that is not upstream's and not listed: {line}"
            );
        }
    }
    // Every rewritten line is used by the header it belongs to.
    for line in REWRITTEN {
        assert!(headers::CODEX.contains(line), "{line}");
    }
}

#[test]
fn codex_conversion_survives_multibyte_text_before_a_mention() {
    // `—ab` is five bytes, so a five-byte window at the dash is a valid slice that does not start with `/`.
    let text = "—ab then — run /gsd-help, “quoted” /gsd:next";
    assert_eq!(
        codex_skill_mentions(text),
        "—ab then — run $gsd-help, “quoted” $gsd-next"
    );
}

/// `transformContentToHyphen` and `filterRuntimeNotesForTarget(claude)` of upstream's install.
#[test]
fn claude_gets_hyphen_names_and_no_other_runtimes_notes() {
    let out = to_claude(
        "Run /gsd:plan-phase 3, then gsd:verify-work. Not /gsd:transition, /gsd:plan-phase-x or xgsd:help.\n\
         <runtime_note runtime=\"copilot\">\nuse Copilot\n</runtime_note>\n<runtime_note>\nfor all\n</runtime_note>\n",
    );
    assert_eq!(
        out,
        "Run /gsd-plan-phase 3, then gsd-verify-work. Not /gsd:transition, /gsd:plan-phase-x or xgsd:help.\n\
         \n<runtime_note>\nfor all\n</runtime_note>\n"
    );
    assert_eq!(
        hyphenate_commands("/gsd:ns-review and /gsd:review."),
        "/gsd-ns-review and /gsd-review."
    );
}

/// The probe through upstream's compiled converters (`node`, gsd-core v1.18.0): `convertClaudeToCodexMarkdown`, and
/// `convertClaudeToCursorMarkdown` then `_applyRuntimeRewrites(cursor, '~/.cursor/')`. The
/// two goldens were written by:
/// `m.convertClaudeToCodexMarkdown(probe)` and
/// `m._applyRuntimeRewrites(m.convertClaudeToCursorMarkdown(probe), 'cursor', '~/.cursor/', true)`.
/// The Codex output is that golden with one form changed, the named divergence `[codex-config-dir-boundary]`:
/// `~/.claude-work/x` keeps its bytes, where the converter's `\b` makes it `~/.codex-work/x`.
#[test]
fn the_conversions_equal_upstreams_compiled_converters_on_the_probe() {
    let probe = include_str!("../../../tests/golden/host/probe.md");
    let upstream = include_str!("../../../tests/golden/host/codex.md");
    assert_eq!(
        upstream.matches("~/.codex-work/x").count(),
        1,
        "the recorded form"
    );
    assert_eq!(
        to_codex(probe),
        upstream.replace("~/.codex-work/x", "~/.claude-work/x")
    );
    assert_eq!(
        to_cursor(probe),
        include_str!("../../../tests/golden/host/cursor.md")
    );
}

/// #5501: `slash-tilde-restore` rewrites a bare `~/.claude` / `$HOME/.claude` for a `--config-dir` install
/// only; with the default prefix `rewriteClaudeHomeForms` keeps the match. The host installs into the project's
/// `.claude/`, never a config dir, so Claude's text keeps both forms byte for byte, as upstream's default install does.
#[test]
fn claude_keeps_a_bare_claude_home_as_a_default_install_does() {
    let text = "falling back to git toplevel / $HOME/.claude.\n${CLAUDE_CONFIG_DIR:-$HOME/.claude} and ~/.claude\n";
    assert_eq!(to_claude(text), text);
    assert!(SOURCE.contains(
        "(match: string) => (normalizedPathPrefix === '$HOME/.claude' ? match : normalizedPathPrefix)"
    ));
}

/// A test tag, `[gsd:<id>]` (`specforge_code_junit::names` reads no other spelling), as each host's rendered preamble
/// and a converted text show it: as written, even when its id is a command's name. A bracket that is no tag (a space
/// in it) is still upstream's to rewrite.
#[test]
fn every_host_shows_a_test_tag_as_the_reader_reads_it() {
    use crate::prompt::preamble;
    for host in ["claude-code", "codex", "cursor"] {
        let text = convert(
            host,
            &preamble::text(host, "{}", "@gsd/core", preamble::FILES, false),
        );
        assert!(text.contains("`[gsd:<id>]`"), "{host}: {text}");
        assert!(!text.contains("[gsd-"), "{host}: {text}");
        assert_eq!(
            convert(host, "[gsd:help] and [gsd:01-01/TR1] work"),
            "[gsd:help] and [gsd:01-01/TR1] work",
            "{host}"
        );
    }
    assert_eq!(
        to_cursor("[gsd:dispatch phase=\"03\"] and gsd:help"),
        "[gsd-dispatch phase=\"03\"] and gsd-help"
    );
    assert_eq!(
        to_claude("[gsd:help x] /gsd:help"),
        "[gsd-help x] /gsd-help"
    );
}
