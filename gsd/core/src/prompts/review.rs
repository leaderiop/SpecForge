//! `review` and `review_backlog` (D-r43-1 rows 10-11): cross-AI review of a phase's plans, and the review of the
//! backlog phases. The reviewers are external CLIs the shell runs; a backlog phase is promoted or removed by `phase`.
//!
//! Also ports gsd-core bin/lib modules: review-*, reviewer-step-dispatch.cjs.

use specforge_extension_sdk::prelude::*;

use super::args::Arg;
use super::workflow::{Do, Slash, Spec, Step};

/// Upstream's order: the reviewer lanes, then `--all`.
const REVIEW_ARGS: &[Arg] = &[
    Arg::reference("phase", "phase"),
    Arg::flag("claude"),
    Arg::flag("codex"),
    Arg::flag("coderabbit"),
    Arg::flag("opencode"),
    Arg::flag("qwen"),
    Arg::flag("cursor"),
    Arg::flag("antigravity"),
    Arg::flag("agy"),
    Arg::flag("ollama"),
    Arg::flag("lm_studio"),
    Arg::flag("llama_cpp"),
    Arg::flag("kimi_code"),
    Arg::flag("all"),
    Arg::flag("cycle_summary"),
];

/// Where the reviews go: nowhere on disk.
fn shown(_call: &PromptCall<'_>) -> String {
    "\n\n## The reviewers\n\n\
     The reviewers are the CLIs of the flags (`claude`, `codex`, `coderabbit`, `opencode`, `qwen`, `cursor`, `agy`, \
     `kimi`) and the local servers (`ollama`, `lm-studio`, `llama-cpp`), run through the shell. Their invocation is \
     the CLI's own: there is no lane manifest and no lane runner here, so read each CLI's `--help` for the flag that \
     takes a prompt. A lane's prompt cap is `specforge gsd review-lane-cap`'s answer, from \
     `review.max_prompt_tokens_per_reviewer.*`, `review.max_prompt_tokens` and `review.context_window_tokens.*`: a \
     prompt over its cap is refused, never trimmed. The settings `review.models.*`, `review.timeouts.*` and \
     `review.effort.*` are declared but inert for that reason: nothing reads them (`review.default_reviewers` is \
     read).\n"
        .to_string()
}

static REVIEW: Spec = Spec {
    id: "review",
    title: "Ask other AI CLIs to review the phase plans",
    description: "Request cross-AI peer review of phase plans from external AI CLIs",
    command: "review",
    args: REVIEW_ARGS,
    subject: Some("phase"),
    gates: &[],
    steps: &[],
    slash: Some(Slash {
        hint: "<phase> [--claude] [--codex] [--opencode] [--qwen] [--cursor] [--agy] [--all] [--cycle-summary]",
        tools: &["read", "write", "shell", "search"],
        effort: None,
    }),
    inputs: &[],
    rejudges: &[],
    tail: Some(shown),
};

const BACKLOG_STEPS: &[Step] = &[Step {
    id: "phase",
    title: "Promote a backlog phase into the milestone, or remove it (specforge gsd phase)",
    does: Do::Command("phase"),
}];

static REVIEW_BACKLOG: Spec = Spec {
    id: "review_backlog",
    title: "Review the backlog",
    description: "Review and promote backlog items to active milestone",
    command: "review-backlog",
    args: &[],
    subject: None,
    gates: &[],
    steps: BACKLOG_STEPS,
    slash: Some(Slash {
        hint: "",
        tools: &["read", "write", "shell", "search", "ask_user"],
        effort: None,
    }),
    inputs: &[],
    rejudges: &[],
    tail: None,
};

/// The workflows of this family, in the order they are declared.
pub(super) static SPECS: &[&Spec] = &[&REVIEW, &REVIEW_BACKLOG];
