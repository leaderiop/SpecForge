<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/review.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
@~/.claude/gsd-core/references/response-language-directive.md

<!-- gsd:loop-host
step: review
points: review:pre
agent-roles: reviewer
produces:
consumes: PLAN.md
-->

<purpose>
Cross-AI peer review — invoke external AI CLIs to independently review phase plans.
Each CLI gets the same prompt (PROJECT.md context, phase plans, requirements) and
produces structured feedback. Results are combined into one review round, recorded on the phase, for the planner
to incorporate via --reviews flag.

This implements adversarial review: different AI models catch different blind spots.
A plan that survives review from 2-3 independent AI systems is more robust.
</purpose>

<process>

<step name="detect_clis">
No AI CLI is probed: a selected lane runs its CLI through `specforge run --`, whose exit 127 says the CLI is not installed (`missing_binary`); only the local servers are asked here:

```bash
# the commands below are specforge commands: there is no launcher to define
# no CLI is probed: each lane runs its own (claude, codex, coderabbit, opencode, qwen, cursor-agent, agy, kimi)

# Check local model servers (OpenAI-compatible HTTP API — no CLI binary required);
# hosts come from the review.*_host settings (there is no lane descriptor: no lane runner here)
for lane in "ollama http://localhost:11434 {{setting:review.ollama_host|}}" "lm_studio http://localhost:1234 {{setting:review.lm_studio_host|}}" "llama_cpp http://localhost:8080 {{setting:review.llama_cpp_host|}}"; do read -r name def host <<<"$lane"; { [ -z "$host" ] || [ "$host" = null ]; } && host=$def; [ "$(specforge http get "$host/v1/models" --timeout 2s --pick .ok 2>/dev/null)" = true ] && echo "$name:available" || echo "$name:missing"; done

# No JSON tool here (#2589): the config and model lookups read --pick, and
# a structured lane answer (an OpenAI-compatible /v1/chat/completions response,
# opencode's JSONL event stream, agy's conversation cache) is written raw to the
# lane's output file for the agent to read, so no lane has a jq prerequisite.

```

**Structured reviewer lanes.** The `ollama`, `lm_studio`, `llama_cpp`, `opencode` and
`antigravity` lanes answer in JSON. Write each lane's raw answer to its output file and read
the review text there (the response's message content; opencode's event text; agy's last
reply). A lane is undetected only when its binary is missing or its server does not answer,
and follows the same "known-but-undetected" path as a missing CLI. Which path that is
depends on how the lane was selected (see the precedence rules below): reached
through `review.default_reviewers` or `--all` it is an info note and the lane is
ignored; named by an explicit flag it is an **error**, because the user asserted
that lane.


Parse flags from `$ARGUMENTS`:
- `--claude` → include Claude
- `--codex` → include Codex
- `--coderabbit` → include CodeRabbit
- `--opencode` → include OpenCode
- `--qwen` → include Qwen Code
- `--cursor` → include Cursor
- `--agy` or `--antigravity` → include Antigravity CLI
- `--kimi-code` → include Kimi CLI
- `--ollama` → include Ollama (local server, OpenAI-compatible)
- `--lm-studio` → include LM Studio (local server, OpenAI-compatible)
- `--llama-cpp` → include llama.cpp (local server, OpenAI-compatible)
- `--all` → include all available (CLIs + running local servers)
- `--cycle-summary` → not a reviewer: end the run with the machine-readable `CYCLE_SUMMARY` counters (step `cycle_summary`, #4617); it never changes which lanes run
- No flags (a lone `--cycle-summary` still counts as no reviewer flags) → if `review.default_reviewers` is set, include only configured reviewers that are detected; otherwise include all available

Reviewer-selection precedence:
1. Individual reviewer flags (`--claude`, `--codex`, etc.)
2. `--all`
3. `review.default_reviewers`
4. No key + no flags → all detected reviewers

**Explicit reviewer flags are an assertion, not a preference (ADR-2782 D4).** A lane the user
named on the command line and that cannot run is an **error**, surfaced and non-silent — even
when other named lanes did run. Do not proceed with a thinner reviewer set and report success:
`--codex --qwen` on a host without `qwen` fails, it does not quietly become a Codex-only
review. This applies however the lane became unavailable — binary missing
or a local server not reachable.

The asymmetry is deliberate: *not finding a lane nobody asked for is normal; failing to run a
lane somebody asked for is an error.* A user who wants "whatever is available" has `--all`; a
user who wants a preferred set has `review.default_reviewers`. Both stay lenient below.

`review.default_reviewers` behavior:
- Value must be a non-empty array of slug strings (configured via `specforge settings set @gsd/core review.default_reviewers codex claude`)
- Unknown slugs warn and are ignored
- Known-but-undetected slugs emit an info note and are ignored — a configured default is a
  preference evaluated across many hosts, so a subset being present is expected, not an error
- If all configured reviewers are unavailable, fail with an actionable message

<!-- gsd:section id="reviewer-instances-note-1" when="state:reviewer-instances-configured" -->
If `section_manifest` is `null` or `"reviewer-instances-note-1"` is in its `included` list: read and execute `gsd-core/workflows/review/steps/reviewer-instances-note-1.md`. Otherwise skip — do not read the file.
<!-- /gsd:section -->

If no CLIs are available, display:
```
No external AI CLIs found. Install at least one:
- codex: https://github.com/openai/codex
- claude: https://github.com/anthropics/claude-code
- opencode: https://opencode.ai (leverages GitHub Copilot subscription models)
- qwen: https://github.com/nicepkg/qwen-code (Alibaba Qwen models)
- cursor: https://cursor.com (Cursor IDE agent mode)
- agy: curl -fsSL https://antigravity.google/cli/install.sh | bash (Antigravity CLI — free with Google credentials)

Then run /gsd:review again.
```
Exit.

Determine which CLI to skip based on the current runtime environment:

```bash
# Environment-based runtime detection (priority order)
if [ "$ANTIGRAVITY_AGENT" = "1" ]; then
  # Antigravity is a separate client — all CLIs are external, skip none
  SELF_CLI="none"
elif [ -n "$CURSOR_SESSION_ID" ]; then
  # Running inside Cursor agent — skip cursor for independence
  SELF_CLI="cursor"
elif [ -n "$CLAUDE_CODE_ENTRYPOINT" ]; then
  # Running inside Claude Code CLI — skip claude for independence
  SELF_CLI="claude"
else
  # Other environments (Codex CLI, Antigravity CLI, etc.)
  # Fall back to AI self-identification to decide which CLI to skip
  SELF_CLI="auto"
fi
```

Rules:
- If `SELF_CLI="none"` → invoke ALL available CLIs (no skip)
- If `SELF_CLI="claude"` → skip claude, use codex/antigravity
- If `SELF_CLI="auto"` → the executing AI identifies itself and skips its own CLI
- At least one DIFFERENT CLI must be available for the review to proceed.
</step>

<step name="gather_context">
Collect phase artifacts for the review prompt:

```bash

INIT=$(specforge query "$PHASE_ID" --depth 2 --format json)

# #2358: ONE run-scoped temp dir (portable via ${TMPDIR:-/tmp}) so overlapping
# runs never collide or read each other's stale files.
RUN_DIR=$(specforge files temp --dir --prefix gsd-review- --pick .path)
echo "RUN_DIR=$RUN_DIR"
```

Read from the query: the phase's title and goal, and its plans, contexts and research notes.

In a phase's label, `{N}` is the phase's number, the last segment of its `id` (`v1.0/03` gives `03`).

Capture `RUN_DIR` above (created ONCE) and thread it into every `{run_dir}`
placeholder and `$RUN_DIR`/`${RUN_DIR}` reference within a bash block. Do NOT
re-run `specforge files temp --dir` later — every block must resolve to this same directory, or
`build_prompt`'s writes and `invoke_reviewers`' reads split.

Then read:
1. the `project` entity (first 80 lines — project context)
2. Phase section from the `milestone` and `phase` entities
3. All `*-PLAN.md` files in the phase directory
4. `*-CONTEXT.md` if present (user decisions)
5. `*-RESEARCH.md` if present (domain research)
6. the `requirement` entities (requirements this phase addresses)
</step>

<step name="build_prompt">
Build a structured review prompt:

```markdown
# Cross-AI Plan Review Request

You are reviewing implementation plans for a software project phase.
Provide structured feedback on plan quality, completeness, and risks.

## Project Context
{first 80 lines of PROJECT.md}

## Phase {N}: {phase name}
### Roadmap Section
{roadmap phase section}

### Requirements Addressed
{requirements for this phase}

### User Decisions (CONTEXT.md)
{context if present}

### Research Findings
{research if present}

### Plans to Review
For each plan of the phase (its own plans, `specforge query "$PHASE_ID" --depth 2 --kinds plan --pick ".nodes[fields.phase=$PHASE_ID].id"`, the selection the manifest lists; each one's text is the query of its id at `--depth 3 --format context`), in id order, include its full content preceded by a `####` header carrying the plan's **id** (e.g. `#### 02-01`). The id header is the citable anchor for findings about the plan itself — cite it as `<plan id>:<line>` (name the heading in prose beside the citation if it helps the reader); reserve `path:line` for repo files the plan references.
{per-plan: `#### <plan id>` + full plan contents}

## Review Instructions

**Verify against source — do not review the plan text in isolation.** The plans reference real files, migrations, routes, and tests in this repo.
1. Open the referenced files and check each claim against the actual code.
2. For every strength or concern, cite concrete `path/to/file:line` evidence plus the mechanism.
3. When a plan asserts a mechanism works (a guard, a query filter, a test that exercises a path), trace whether it actually does what is claimed — do not take the plan's word for it.
4. If you cannot read the repo (no file access), say so and downgrade that finding to an open question rather than asserting it.

Findings citing `file:line` evidence are weighted far more heavily than impressionistic ones; a review that only restates the plan's own claims has low value.

**Plan coverage is mandatory (#3301).** The exact list of plan ids and the total plan count for
this review are given in the "## Plan Coverage Manifest" section below. Give **every** listed id
its own `##`-level section headed with that id **verbatim** (e.g. `## 12.6-01`) before writing any
cross-plan comparison, an overall risk assessment, or a consensus-style summary. A review that
stops before every id has its own section is an incomplete review, not a summary — if you must
stop early, say so explicitly and name which ids you did not reach.

Analyze each plan and provide:

1. **Summary** — One-paragraph assessment
2. **Strengths** — What's well-designed (bullet points)
3. **Concerns** — Potential issues, gaps, risks (bullet points with severity: HIGH/MEDIUM/LOW)
4. **Suggestions** — Specific improvements (bullet points)
5. **Risk Assessment** — Overall risk level (LOW/MEDIUM/HIGH) with justification

Focus on:
- Missing edge cases or error handling
- Dependency ordering issues
- Scope creep or over-engineering
- Security considerations
- Performance implications
- Whether the plans actually achieve the phase goals

Output your review in markdown format.
```

Write to a temp file: `{run_dir}/gsd-review-prompt.md`

Append the plan coverage manifest to the prompt:

```bash
# #2962: zsh aborts the block on an unmatched for-list glob (nomatch); bash passes it through. nullglob both.
shopt -s nullglob 2>/dev/null; setopt NULL_GLOB 2>/dev/null

RUN_DIR="{run_dir}"   # from gather_context

# #3301: plan coverage manifest — tell reviewers exactly which plan ids exist and
# how many there are, so a review that silently covers 6 of 7 plans is no longer
# indistinguishable from one that covers all 7. The id is the plan file's own
# basename with the `-PLAN.md` suffix stripped (e.g. `12.6-01-PLAN.md` ->
# `12.6-01`) — NOT the `plan:` frontmatter key, which holds only the bare
# in-phase sequence number ("01") and can never reconstruct the phase-qualified
# id reviewers need to cite. The filename is guaranteed present for every plan,
# so no plan is ever dropped from the manifest for lacking a key.
# Count and bullets are both derived directly from the glob loop below, never
# from re-splitting an accumulated string: bash word-splits an unquoted `$VAR`
# on IFS by default, but zsh does not (no `setopt SH_WORD_SPLIT` here), so a
# prior `PLAN_IDS="$PLAN_IDS $id"` + `for x in $PLAN_IDS` round-trip silently
# collapsed every id onto one iteration under zsh whenever there were 2+ plans
# (gsd-core#4099). Direct glob iteration (`for f in "${PHASE_DIR}"/*-PLAN.md`)
# is identical under both shells, so this never needs word-splitting at all.
PLAN_COUNT=0
PLAN_ID_BULLETS=""
for PLAN_REF in $(specforge query "$PHASE_ID" --depth 2 --kinds plan --pick ".nodes[fields.phase=$PHASE_ID].id"); do
  PLAN_BASENAME=${PLAN_REF##*/}
  PLAN_ID="$PLAN_BASENAME"
  PLAN_COUNT=$((PLAN_COUNT + 1))
  PLAN_ID_BULLETS="${PLAN_ID_BULLETS}- ${PLAN_ID}
"
done

# Dot-prefixed so the `gsd-review-*.md` glob over RUN_DIR (reviewer reports,
# invoke_reviewers) can never pick it up as a report.
{
  echo ""
  echo "## Plan Coverage Manifest"
  echo ""
  echo "Total plans in this review: ${PLAN_COUNT}"
  echo ""
  echo "Plan ids (give each one its own \`##\`-level section, headed verbatim):"
  printf '%s' "$PLAN_ID_BULLETS"
} > "${RUN_DIR}/.plans-manifest.md"

# #3301: append the manifest to the one prompt file every lane reads.
specforge files read "${RUN_DIR}/.plans-manifest.md" --format human >> "${RUN_DIR}/gsd-review-prompt.md" || exit 1
```

Append the capability review rules addressed to external reviewers (#3997). The `review:pre` loop point
publishes one role, `reviewer`. The block is appended to the one prompt file every lane reads, so each prompt-bearing lane receives it exactly once and
CodeRabbit, which is fed no prompt, is unaffected. The fragments count toward every lane's cap in
`invoke_reviewers`: an over-cap lane is refused, never shortened. With no matching contribution nothing is appended
and the prompt is byte-identical. This is advisory by construction: any failure leaves the prompt without the block and
never blocks the review.
```bash
REVIEW_HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" review:pre --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)   # one compact JSON answer per line, one per capability extension: its activeHooks / skippedHooks are those of every line, in order
```

**The reviewers' rules.** Read the `activeHooks` of every line of `REVIEW_HOOKS_JSON` in-context (do NOT pipe it
through a shell parser) and keep each hook with `kind == "contribution"`, `into == "reviewer"` and a non-empty string
`fragment.inline`. A literal closing tag inside a fragment is escaped (`</capability_reviewer_rules>` becomes
`<\/capability_reviewer_rules>`) so third-party text cannot end the block early. When any is kept, the block is
`<capability_reviewer_rules>`, a newline, the fragments joined by a blank line, a newline and
`</capability_reviewer_rules>`; append it after a blank line (an empty or unparseable line contributes nothing, and
with nothing kept, run nothing):

```bash
RUN_DIR="{run_dir}"   # from gather_context
IFS= read -rd '' REVIEWER_RULES <<'TEXT' || true; REVIEWER_RULES=${REVIEWER_RULES%$'\n'}
{the <capability_reviewer_rules> block composed above}
TEXT
printf '\n\n%s\n' "$REVIEWER_RULES" >> "${RUN_DIR}/gsd-review-prompt.md" || true
```

Dispatch each `kind == "contribution"` hook that `review:pre` returns per @gsd-core/references/loop-hook-dispatch.md. Only an entry whose `into == "reviewer"` is inserted by the block above; every other target is ignored here, and so are `step` and `gate` hooks (the point is wired for contributions only).

Note: the plans are the phase's `plan` entities; `RUN_DIR` is the run-scoped dir from `gather_context` (#2358) re-assigned from `{run_dir}` above. Every lane receives `gsd-review-prompt.md` whole — it is never trimmed per lane (#4559). A lane whose prompt exceeds its cap is refused in `invoke_reviewers`, not shortened.
</step>

<step name="invoke_reviewers">
Every reviewer lane is **declared data** (ADR-2782). This step iterates the lanes the selection
resolved; it does not enumerate them. Adding a reviewer is a capability manifest, not an edit here.

**Do not re-add a per-CLI block.** A `<!-- reviewer-lane: … -->` marker anywhere in this step now
FAILS the parity gate (`checkReviewerLaneParity` → `bespoke_leg_present`). Lane divergence is
declared in the manifest — timeout floor, probe, prompt/output channel, empty-output policy — and
behaviour that data genuinely cannot express is a named first-party `handler` (ADR-2782 D6), never
a bespoke block here.

**Effort and model resolution (#4255).** A lane's reasoning effort and model each resolve through
their own declared key, and the resolution order is inspectable rather than implicit:

| piece | order, highest first |
|---|---|
| model | pinned reviewer-instance `--model` → the lane's `modelConfigKey` (`review.models.<slug>`) → the CLI's own default |
| effort | the lane's `effortConfigKey` (`review.effort.<slug>`) → the lane's declared `defaultEffort` → **nothing emitted**, so the CLI's own configuration applies |

Both come from the LANE. Effort in particular is never read from an agent's execution settings:
until #4255 it was resolved by querying `gsd-plan-checker`, so every prompt-fed lane ran at that
verifier's `low` and, because the rendered argument is a CLI config override, it silently beat the
effort the operator had configured for the reviewer CLI itself. A lane that declares no effort
emits no argument at all — a value borrowed from an unrelated agent is worse than no value.

**Timeout guidance (#2194):** prompt-fed source-grounded reviews are slow — measured ~570 s for
Codex at `xhigh` effort and ~525 s for headless Claude on a large plan set. Each lane declares its
own `timeoutFloorMs` and the runner enforces it internally, but the **Bash tool call wrapping the
loop below must still be given a high `timeout:`** — at least `900000`, and `1200000` when Codex or
headless Claude are in the selection — or the host kills the whole loop mid-lane. On Claude Code,
raise the host cap via `BASH_MAX_TIMEOUT_MS` if a review can exceed it.

A silent empty output after a long run is a **timeout kill, not a crash** — the Codex `0xc0000142`
misdiagnosis persisted for exactly this reason, because an empty result cannot distinguish the two
on its own. Treat an empty result on a slow lane as a dropped lane and re-run with more time rather
than diagnosing a CLI or sandbox failure. A cross-AI review that silently drops a lane is blind in
one eye.

**No hook-trust bypass (#2479):** no lane passes a hook-trust bypass flag and none runs a capability
probe for one. That flag only bypasses *persisted* hook trust (a first-run condition) and flagless
invocations work in steady state, while host-harness safety classifiers deny commands carrying it.
An environment that genuinely hits an untrusted-hook prompt surfaces through the `.err` capture and
the empty-output stub as a dropped lane with diagnosable stderr, not silent attrition. Do not
reintroduce the flag (even spelled out in prose — a regression test bans the literal file-wide).

<!-- gsd:section id="reviewer-instances-note-2" when="state:reviewer-instances-configured" -->
If `section_manifest` is `null` or `"reviewer-instances-note-2"` is in its `included` list: read and execute `gsd-core/workflows/review/steps/reviewer-instances-note-2.md`. Otherwise skip — do not read the file.
<!-- /gsd:section -->

Lanes run **sequentially by default** — concurrent invocation trips provider rate limits, and a lane
lost to one is a cross-AI review that quietly went blind in one eye. A project whose providers can
accept the concurrency opts in with `review.parallel_lanes: true` (#3034): the selected lanes are
dispatched together and **all** joined before aggregation. The default is unchanged, and convergence
cycles stay sequential either way — only the lanes *within* one pass overlap.

```bash
# #2962: zsh aborts the block on an unmatched for-list glob (nomatch); bash passes it through. nullglob both.
shopt -s nullglob 2>/dev/null; setopt NULL_GLOB 2>/dev/null

RUN_DIR="{run_dir}"
REPO_ROOT="$(specforge git repo --pick .top 2>/dev/null || pwd)"
read -r SELECTED_REVIEWERS <<'GSD_REVIEWERS' || true   # the selected slugs, space-separated, as text (ADR-0011 precedence: explicit flags > --all > review.default_reviewers > all detected). Unchanged by this phase.
{selected_reviewers}
GSD_REVIEWERS
# #3034: opt-in concurrent lane dispatch. STRICT equality on "true" is deliberate — "1", "yes" and
# "TRUE" must NOT opt in, so a mistyped config gets the conservative behaviour rather than firing
# concurrent requests at a rate-limited provider. Note the `|| echo "false"` fallback is the
# OPPOSITE polarity from a guard that keeps a commit on when its key is unset, which fails OPEN:
# there, failing open preserves the user's intent; here it would fire exactly the requests the
# default exists to prevent.
PARALLEL_LANES="{{setting:review.parallel_lanes|}}"   # review.parallel_lanes (the settings)

: # review-lane plan: the lanes are the reviewers selected above; there is no lane manifest to resolve

# One lane, start to finish. Hoisted into a function so the sequential and concurrent paths share
# ONE body: two dispatch bodies kept in sync by hand is the generative-fix divergence ADR-2782 spent
# a phase deleting, and it is what let #2494/#2605 be filed twice as the same defect.
#
# The result goes to a SLUG-SCOPED file, never a shared append. Concurrent O_APPEND is atomic only
# below PIPE_BUF (4096 on Linux, 512 on some platforms), so a lane result above that bound could
# interleave — and write_reviews parses this JSONL to record each reviewer's model and source,
# so a torn line is a broken review round, not a cosmetic log defect.
run_review_lane() {
  # `local` is hygiene, not a live fix: each `&`-dispatched call already forks its own subshell, so
  # concurrent lanes cannot share these today. Scoped anyway so the isolation is a property of this
  # function rather than of the dispatch mechanism happening to fork.
  local SLUG PROMPT_BYTES STUB
  SLUG="$1"
  # #4559: no per-lane trimming. Every lane receives the whole prompt; `specforge gsd review-lane-cap` measures it
  # against the lane's cap (its own `review.max_prompt_tokens_per_reviewer.<slug>`, the global
  # `review.max_prompt_tokens`, or 65% of its context window) and REFUSES a lane that is over: its review file holds
  # the answer's `review did not run: prompt exceeds` stub. A trimmed prompt reviewed something other than the plans.
  # The size is the file's bytes (`files read` stops at 1 MiB); a cap that cannot be read runs nothing either.
  # A reviewer instance (#1517) is capped by its base lane: pass that lane's slug.
  PROMPT_BYTES=$(specforge files stat "$RUN_DIR/gsd-review-prompt.md" --pick '.entries[0].size') || return 1
  STUB=$(specforge gsd review-lane-cap --lane "$SLUG" --prompt-bytes "$PROMPT_BYTES" --pick .stub) || return 1
  if [ -n "$STUB" ]; then
    printf '%s\n' "$STUB" > "$RUN_DIR/gsd-review-$SLUG.md"
    # the round's `refused` row; a refused lane leaves no result line: it did not run
    specforge gsd review-lane-cap --lane "$SLUG" --prompt-bytes "$PROMPT_BYTES" --pick .refusal > "$RUN_DIR/gsd-review-refused-$SLUG.json" || return 1
    return 0
  fi

  # One invocation, whatever the lane's transport, prompt channel, output channel or handler.
  # `--explicit` marks a lane the user NAMED: ADR-2782 D4 — not finding a lane nobody asked for is
  # normal, failing to run one somebody asked for is an error.
  # review-lane invoke: run the CLI of "$SLUG" through `specforge run --` non-interactively on "$RUN_DIR/gsd-review-prompt.md" (its --help names the flag that takes a prompt); exit 127 is `missing_binary`;
  # its review goes to "$RUN_DIR/gsd-review-$SLUG.md" and its stderr to "$RUN_DIR/gsd-review-$SLUG.err"; a failed or empty run leaves a stub that says so
  [ -s "$RUN_DIR/gsd-review-$SLUG.md" ] && echo "{\"slug\":\"$SLUG\"}" > "$RUN_DIR/gsd-review-lane-result-$SLUG.json"   # a lane that left no review has no result line
}

# Split ONCE, de-duplicated, and reuse for both loops below. Two reasons, and the second is
# load-bearing: a slug repeated in SELECTED_REVIEWERS would put TWO concurrent background jobs on
# `> "$RUN_DIR/gsd-review-lane-result-$SLUG.json"` — the same file, both truncating. The shared-append
# form this replaced could not corrupt itself that way, so de-duping is what keeps the concurrent
# path no worse than the sequential one. Selection de-dupes today (the roster is a Set;
# review.default_reviewers normalizes lowercase-unique), but reachability analysis is not a contract
# and the next caller should not have to redo it.
#
# A plain string accumulator, not an array: zsh and bash disagree on array indexing and this block
# runs under both (see the nullglob/NULL_GLOB pairing above).
DISPATCH_SLUGS=""
for SLUG in $(printf '%s' "$SELECTED_REVIEWERS"); do
  case " $DISPATCH_SLUGS " in
    *" $SLUG "*) continue ;;
  esac
  DISPATCH_SLUGS="$DISPATCH_SLUGS $SLUG"
done

# Rewrapped through unquoted command substitution, not consumed as a bare
# `$DISPATCH_SLUGS`: bash word-splits an unquoted scalar on IFS by default,
# but zsh does not, so a bare re-split collapsed every slug onto one
# iteration under zsh whenever 2+ reviewers were selected (gsd-core#4109).
# Unquoted `$(...)` re-splits identically under both shells regardless of
# `SH_WORD_SPLIT` — same reason the accumulator-building loop above already
# works under both.
for SLUG in $(printf '%s' "$DISPATCH_SLUGS"); do
  if [ "$PARALLEL_LANES" = "true" ]; then
    run_review_lane "$SLUG" &
  else
    run_review_lane "$SLUG"
  fi
done

# Join every dispatched lane. A bare `wait` with no background jobs returns 0, so the sequential
# path needs no guard around it. NOTHING below this line may run before every lane has finished —
# write_reviews records the round and its consensus summary from the aggregate below, and a review
# assembled from a partial set looks complete while silently missing a reviewer.
wait

# Aggregate in SELECTED_REVIEWERS order, NOT completion order, so the JSONL a concurrent run
# produces is byte-identical to the one a sequential run produces. This is post-join and therefore
# single-threaded, so `>>` here is safe. A lane that never started leaves no result file, and a lane
# REFUSED for its prompt cap (#4559: reason `prompt_exceeds_context`) returned before its result line —
# it did not run, so it must not count as a lane result or feed the reviewers' models.
# Its refusal stays in RUN_DIR (`gsd-review-refused-<slug>.json`) for the round's `refused`.
# Rewrapped through unquoted command substitution (gsd-core#4109) — see the
# dispatch loop above for why a bare `$DISPATCH_SLUGS` collapses under zsh.
for SLUG in $(printf '%s' "$DISPATCH_SLUGS"); do
  LANE_RESULT="$RUN_DIR/gsd-review-lane-result-$SLUG.json"
  if [ -f "$LANE_RESULT" ]; then
    specforge files read "$LANE_RESULT" --format human >> "$RUN_DIR/gsd-review-lane-results.jsonl" || exit 1   # the bytes as they are, or a stop: a lane result never vanishes
  fi
done
```

Each lane leaves `{run_dir}/gsd-review-<slug>.md` — its review, or a diagnostic stub carrying the
captured stderr (and, for an OpenAI-compatible lane, the raw response body, where such a server puts
its error JSON on an HTTP 4xx/5xx while still exiting 0). A stub is never mistaken for a clean
review: it keeps its "failed or returned empty output" header (#2494/#2605/#2794).

A lane that will not run reports a typed reason rather than an empty file — `missing_binary`,
`probe_failed`, `probe_timeout`, `missing_required_binary`, `host_unreachable`,
`egress_host_changed`, `unknown_handler`, `prompt_exceeds_context` (the prompt is over
the lane's cap — refused, never trimmed; its review file carries a `review did not run: prompt exceeds` stub).
**`egress_host_changed` means the lane
was consented to send plans to one destination and the settings now names another; it is
blocked, not silently redirected** (ADR-2782 D5).

Display progress:
```
### GSD ► CROSS-AI REVIEW — Phase {N}

◆ Reviewing with {CLI}... done ✓
◆ Reviewing with {CLI}... done ✓
```
</step>

<step name="write_reviews">
**#3352 (ADR-3473 §8.5): no artifact from failed inputs.** Before rendering anything, gate on
whether any lane actually produced a result — "every lane failed" is exactly "the aggregate
JSONL has zero lines" (§`invoke_reviewers`'s aggregation loop already builds this file as a
byproduct; a lane that never started or was refused for its prompt cap contributes no line either way).

```bash
RUN_DIR="{run_dir}"
JSONL="$RUN_DIR/gsd-review-lane-results.jsonl"
read -r SELECTED_REVIEWERS <<'GSD_REVIEWERS' || true   # the slugs invoke_reviewers dispatched, space-separated, as text
{selected_reviewers}
GSD_REVIEWERS
TOTAL_LANE_FAILURE="false"
ALL_LANES_SKIPPED="false"
if [ ! -s "$JSONL" ]; then
  # Zero lines means every dispatched lane left no result JSON — either every one
  # was refused for its prompt cap (N5: a refusal is not a failure) or every one actually failed
  # to run. Re-derive the dispatched-slug set the same way invoke_reviewers did
  # (SELECTED_REVIEWERS is a shell block boundary — recompute, do not assume the
  # earlier step's local DISPATCH_SLUGS variable survived into this block).
  DISPATCH_SLUGS=""
  for SLUG in $(printf '%s' "$SELECTED_REVIEWERS"); do
    case " $DISPATCH_SLUGS " in
      *" $SLUG "*) continue ;;
    esac
    DISPATCH_SLUGS="$DISPATCH_SLUGS $SLUG"
  done
  # Distinguish by whether every dispatched slug's stub markdown carries the refusal marker:
  # run_review_lane writes `review did not run: prompt exceeds ...` (#4559) before returning
  # without ever running the lane; a real failure stub does not. If a slug has no
  # stub at all, it is not a refusal.
  DISPATCHED_COUNT=0
  SKIPPED_COUNT=0
  # Rewrapped through unquoted command substitution (gsd-core#4109): a bare
  # `$DISPATCH_SLUGS` word-splits under bash but not zsh, collapsing every
  # slug onto one iteration there whenever 2+ reviewers were selected.
  for SLUG in $(printf '%s' "$DISPATCH_SLUGS"); do
    DISPATCHED_COUNT=$((DISPATCHED_COUNT + 1))
    STUB="$RUN_DIR/gsd-review-$SLUG.md"
    if [ -f "$STUB" ] && specforge files search -q -F "review did not run: prompt exceeds" "$STUB" 2>/dev/null; then
      SKIPPED_COUNT=$((SKIPPED_COUNT + 1))
    fi
  done
  if [ "$DISPATCHED_COUNT" -gt 0 ] && [ "$SKIPPED_COUNT" -eq "$DISPATCHED_COUNT" ]; then
    ALL_LANES_SKIPPED="true"
  else
    TOTAL_LANE_FAILURE="true"
  fi
fi
```

- **If `ALL_LANES_SKIPPED=true`:** record nothing and do NOT run the commit below —
  there is nothing to review. Report to the user that every selected lane refused its prompt cap
  (not a failure; name the cap and the `review.context_window_tokens.<slug>` /
  `review.max_prompt_tokens_per_reviewer.<slug>` keys that raise it) and stop; do not proceed to `present_results`' summary claiming a review ran.
- **If `TOTAL_LANE_FAILURE=true`:** record nothing and do NOT run the commit below.
  Report the total lane failure to the user (name the lanes that were dispatched and point at
  their `.err`/stub files kept in `RUN_DIR` by `present_results`) and stop.
- **Otherwise** (at least one lane produced a result — R1, unchanged): proceed exactly as below.

**#3301: plan coverage check.** For each dispatched lane that produced a *real* review (not a
stub, not refused for its prompt cap, not empty), check whether its output mentions every plan id from
`specforge gsd plan-coverage`'s list — the phase's plans, the selection `build_prompt`'s manifest lists, so the
expected-id list here can never diverge from what the reviewer was actually told. This is diagnostic only: it never
blocks the workflow, never fails a lane, and never changes the `TOTAL_LANE_FAILURE`/
`ALL_LANES_SKIPPED` gate above.

CodeRabbit is excluded — it is a diff-only lane that never receives the source-grounding prompt
(and therefore never receives the manifest or the per-id section instruction either), the same fact
that already excludes it from grounded-review weighting in the Consensus Summary below.

The match is intentionally lenient about *where* an id appears (a `##`-headed section is asked for,
but plain prose mentioning the id still counts as coverage — grading only the letter of the
formatting instruction would produce false INCOMPLETE verdicts against a reviewer that cited real
evidence correctly). It is strict about *what* counts as a match: the id is matched as text, never as a pattern (a
decimal phase like `12.6` must not let `12X6-01` satisfy `12.6-01` as a pattern's `.` would), and a
`-`/word character immediately before or after the candidate match does not count as a boundary (so
a threat id like `T-04-07` elsewhere in the review must not register as covering plan `04-07`).

```bash
RUN_DIR="{run_dir}"
# the plan ids are the phase's: `specforge gsd plan-coverage` reads them from the graph
# space-separated, as text; a shell variable does not survive across fenced blocks (each is its own process),
# so DISPATCH_SLUGS from the gate-check block above cannot be assumed to still be set here. Same recomputation
read -r SELECTED_REVIEWERS <<'GSD_REVIEWERS' || true   # as that block and as invoke_reviewers
{selected_reviewers}
GSD_REVIEWERS
DISPATCH_SLUGS=""
for SLUG in $(printf '%s' "$SELECTED_REVIEWERS"); do
  case " $DISPATCH_SLUGS " in
    *" $SLUG "*) continue ;;
  esac
  DISPATCH_SLUGS="$DISPATCH_SLUGS $SLUG"
done

# Rewrapped through unquoted command substitution (gsd-core#4109): a bare
# `$DISPATCH_SLUGS` word-splits under bash but not zsh, collapsing every
# slug onto one iteration there whenever 2+ reviewers were selected.
# @gsd/core installs no runtime lib (#5640): the check below is `specforge gsd plan-coverage`, which escapes no regex

for SLUG in $(printf '%s' "$DISPATCH_SLUGS"); do
  [ "$SLUG" = "coderabbit" ] && continue
  REVIEW_FILE="$RUN_DIR/gsd-review-$SLUG.md"
  [ -f "$REVIEW_FILE" ] || continue
  [ -s "$REVIEW_FILE" ] || continue
  specforge files search -q -F "review did not run: prompt exceeds" "$REVIEW_FILE" 2>/dev/null && continue
  specforge files search -q -F "failed or returned empty output" "$REVIEW_FILE" 2>/dev/null && continue

  specforge gsd plan-coverage "$PHASE_ID" --review "$(< "$REVIEW_FILE")" --format json > "$RUN_DIR/.plan-coverage-$SLUG.json" || { echo "⚠ plan-coverage failed for $SLUG (see the error above; the review is passed as an argument, and a command line over the platform's limit, 32,767 characters on Windows, cannot be run): its coverage is unknown" >&2; printf '%s\n' '{"complete":false,"missing_ids":null,"total":null,"error":"plan-coverage failed"}' > "$RUN_DIR/.plan-coverage-$SLUG.json"; }   # the phase's plans, each id standing alone in the review; a failed check is an incomplete report, never an empty one

done
```

Each `${RUN_DIR}/.plan-coverage-<slug>.json` carries `{complete, missing_ids, total}` (with `error` and `complete: false` when the check failed: record that lane as incomplete, its coverage unknown) for one
graded lane. A lane with `complete: false` is an item of the round's `coverage` — **only** those (mirrors the
`refused` precedent: present only when there is something to report).

Combine all review responses into one review round and record it on the phase with `specforge gsd record-review`
(`specforge schema --kind review` and `specforge schema --kind review_concern` name the fields). Plan-revision
conflicts are `revision_conflict` entities that `/gsd:plan-phase` records: the round neither carries nor rewrites
them, since reviewers do not own blocking state.

The round's JSON holds, read from each lane's `{run_dir}/gsd-review-<slug>.md`:
- `plans`: the ids of the phase's plans reviewed;
- `reviewers`: one `{name, model, source}` per reviewer actually invoked, a reviewer instance under its own name
  (#1517, `gsd-core/references/reviewer-instances.md`). **Resolved model (#2295):** each lane's
  `review-lane invoke --json` line in `{run_dir}/gsd-review-lane-results.jsonl` carries a `model` object: `model` is
  its `value` and `source` its `source`, as-is (a `(reasoning=<level>)` suffix included). Write the literal
  `unknown` rather than leaving one out: a missing value is indistinguishable from the feature not having run;
- `lanes`: one `{reviewer, summary, strengths, suggestions, risk}` per lane that produced a review (`risk` is `low`,
  `medium` or `high`);
- `refused`: the lanes refused for their prompt cap (#4559), each `{run_dir}/gsd-review-refused-<slug>.json` as it
  is: `{reviewer, reason, estimated_tokens, cap, cap_source}`, `reason` being `prompt_exceeds_context`. Leave the key
  out when no lane was refused. A refused lane is neither a `reviewers` row nor a `lanes` row: it reviewed nothing,
  and its stub is never read as a review;
- `coverage`: one `{reviewer, total, missing}` per incomplete graded lane (#3301), as above;
- `consensus`, `strengths`, `divergent`: the consensus summary below;
- `concerns`: one item per concern any lane raised, `reviewers` naming every lane that raised it (two or more make
  it agreed), `{plan, reviewers, severity, text, actionable, drift, evidence}`
  (`severity` is `high`, `medium` or `low`; `actionable` and `drift` are booleans, `evidence` a list of
  `file:line` citations). `record-review` checks each and writes it as a `review_concern`.

**Consensus summary:** synthesize common concerns across all reviewers. CodeRabbit is a diff-only reviewer (it never received the source-grounding prompt), so do not weight its verdict as a grounded plan review — fold in its diff findings, but base plan-level consensus on the prompt-fed reviewers. A reviewer output carrying the `[reviewed-without-repo-access]` marker (or beginning with `REVIEWED-WITHOUT-REPO-ACCESS`) ran without repo access (#2176) — treat it the same way: note its concerns, but do not count its verdict at full consensus weight. A reviewer output carrying the `[reviewed-without-source-citations]` marker (#3194) declared source-grounded evidence but cited no `file:line` evidence, so it reviewed the plan text only — treat it the same way: note its concerns, but do not count its verdict at full consensus weight. `strengths` are the ones mentioned by 2+ reviewers, `concerns` the ones raised by 2+ reviewers (highest priority), and `divergent` where reviewers disagreed (worth investigating).

Only reached when `TOTAL_LANE_FAILURE` and `ALL_LANES_SKIPPED` are both `false` (the gate above). Fill the values (a
`'` inside the JSON is written `'\''`) and run:

```bash
PHASE_ID="{the phase id, e.g. v1.0/02}"
IFS= read -rd '' REVIEW_JSON <<'TEXT' || true; REVIEW_JSON=${REVIEW_JSON%$'\n'}
{the round as JSON: {"plans": [...], "reviewers": [...], "lanes": [...], "consensus": "...", "strengths": [...], "divergent": [...], "concerns": [...]}}
TEXT
REVIEW_ID=$(specforge gsd record-review "$PHASE_ID" --review "$REVIEW_JSON" --pick .review) || exit 1
echo "Recorded review: $REVIEW_ID"
```

Commit the recorded round (the spec only: `RUN_DIR` is never part of it):
```bash
PHASE_ID="{the phase id, e.g. v1.0/02}"
specforge git commit --add spec -m "docs(review): record the review of $PHASE_ID" || exit 1
```
</step>

<step name="present_results">
**If `write_reviews` set `TOTAL_LANE_FAILURE=true` or `ALL_LANES_SKIPPED=true`, skip the success
summary below entirely** — no review was recorded or committed, so there is nothing to
present as complete. Report instead:

```
### GSD ► REVIEW FAILED

Phase {N}: every selected reviewer lane {failed to produce a result|refused its prompt cap} — no
review was recorded.

{If the preserve+cleanup block below reports success: "Diagnostics preserved:
{diagnostics directory}". If it reports failure: relay its own warning verbatim —
it names the intact run directory holding the un-preserved evidence instead.}
```

Otherwise (at least one lane succeeded), display summary:

```
### GSD ► REVIEW COMPLETE

Phase {N} reviewed by {count} AI systems.

Consensus concerns:
{top 3 shared concerns}

Full review: specforge query {REVIEW_ID} --depth 1 --format context

To incorporate feedback into planning:
  /gsd:plan-phase {N} --reviews
```

**#3352 (ADR-3473 §8.5, R3): keep per-lane evidence before cleaning up.** Regardless of
which branch above ran, the run's temp directory is the only record that a lane failed at all —
it stays in that directory after this block. A lane that produced no output at all (L4)
leaves nothing to keep; that is a smaller directory, not a fabricated one, and is
NOT a failure. The directory is deliberately NOT part of the commit above (N6) — that
step names only `spec` explicitly, never a directory glob, so `RUN_DIR` is never swept into it.

**#4097: keep lane OUTPUT, never the run's own input copies.** `RUN_DIR` holds not only
lane outputs — prompt assembly also writes the run's assembled INPUT there under the same
`gsd-review-` prefix: the combined prompt (`gsd-review-prompt.md`). It duplicates what the spec
already holds; keeping it buries
the actual evidence under plan duplicates. The
exclusion list below is CLOSED and owned here: this workflow itself writes every input
basename at prompt-assembly time, so a future input file CANNOT silently join the evidence
set — adding one means adding its stem to this list consciously. Lane slugs never begin with
any excluded stem (`prompt`, `instructions`, `plan-`, `project`, `roadmap`, `context`,
`research`, `requirements`), so a lane report can never be excluded by accident.

Removing the inputs and the verdict MUST run in the same fenced block below (a shell variable cannot
survive across separate fences — each is its own process). Every `specforge files remove` is
exit-status checked; `specforge files remove --recursive "$RUN_DIR" >/dev/null` runs ONLY if no evidence is left.
Evidence left: the block names `$RUN_DIR`, which holds it, and stops there. If
a remove fails, `$RUN_DIR` is left intact and a warning names it as the location of
the run — a leftover temp directory is far cheaper than destroyed evidence:

```bash
shopt -s nullglob 2>/dev/null; setopt NULL_GLOB 2>/dev/null

RUN_DIR="{run_dir}"
_PRESERVE_OK=true

# #4097: `gsd-review-*.md` matches BOTH lane outputs (reports, diagnostic stubs) and the
# run's own assembled input (see the #4097 note above). `files list` answers which is
# which: the closed input set this workflow itself writes is its glob, and an empty `.err` is
# its `size=0`; the loop only hands each path, one per row, to `files remove` (#4099/#4109).
# `gsd-review-prompt*` is the one input file this workflow now writes (#4559 removed the
# per-lane trimmed prompts and the section copies). The section-copy names stay in the closed
# list: they are inputs, never lane evidence.
while IFS= read -r f; do
  specforge files remove "$f" >/dev/null || _PRESERVE_OK=false
done < <(specforge files list "$RUN_DIR" --glob 'gsd-review-{prompt,instructions,plan-,project,roadmap,context,research,requirements}*.md' --pick '.entries[]' --fields path; specforge files list "$RUN_DIR" --glob 'gsd-review-*.err' --pick '.entries[size=0]' --fields path)

# what is left is evidence: a lane's report or stub, and a stderr file with text; a failed listing
# leaves its files, and an unread count keeps the directory
_EVIDENCE=$(specforge files list "$RUN_DIR" --glob 'gsd-review-*.{md,err}' --pick '.entries[].path' --count) || _PRESERVE_OK=false

if [ "$_PRESERVE_OK" != "true" ]; then
  echo "WARNING: a review input could not be removed — leaving the run directory intact at: $RUN_DIR" >&2
elif [ "$_EVIDENCE" -gt 0 ]; then
  echo "Review evidence kept at: $RUN_DIR"
else
  specforge files remove --recursive "$RUN_DIR" >/dev/null
fi
```
</step>

<step name="cycle_summary">
**Runs only when `--cycle-summary` was given** (#4617): the typed flag reads `true` below. Without the flag, skip this
step entirely: `/gsd:review` output is unchanged.

```bash
CYCLE_SUMMARY_ASKED="{{arg:cycle_summary|false}}"   # the typed --cycle-summary flag: true or false
```

This step is the single owner of the CYCLE_SUMMARY contract. A caller that drives
`/gsd:review` + `/gsd:plan-phase --reviews` itself (a board worker, a CI job) and
`/gsd:plan-review-convergence` (which passes this flag to its review agent) all read the same
counters, produced by the same rules, from this one place: the round the review recorded. Do not count them
another way.

**If `write_reviews` set `TOTAL_LANE_FAILURE=true` or `ALL_LANES_SKIPPED=true`, emit no
CYCLE_SUMMARY line.** Nothing was reviewed, so there is nothing to count; the REVIEW FAILED report
above stands, and the caller's "did not honor the CYCLE_SUMMARY contract" abort is the correct
outcome. Never emit `current_high=0 current_actionable=0` for a cycle in which no review ran.

**With the flag, `write_reviews` records the round's concerns by these rules**, so that its computed `open.high` and
`open.actionable` are the counters: <N> is the round's unresolved HIGH-severity concerns, <M> its unresolved actionable
MEDIUM/LOW concerns that the latest plans do not yet incorporate, defer or reject.

Consensus gate (applies to NEWLY RAISED HIGHs only; evaluate before the recording rules below):
  This gate engages ONLY when 2 or more reviewers actually ran and produced a review this
  cycle. With exactly one reviewer, skip this entire gate — a single reviewer's HIGH always counts.

  Classify each newly raised HIGH by what the claim ASSERTS, not by whether it happens to contain a
  file:line citation:
    - EXISTENCE-CLASS — asserts that a named symbol, file, path, flag, commit, or ID exists,
      is absent, or says something specific ("X does not exist", "the plan cites Y which is missing",
      "file Z contains Q").
    - JUDGMENT-CLASS — asserts a design or correctness property ("no idempotency on retried writes",
      "race between A and B", "missing rate limit"). A judgment-class HIGH stays judgment-class even
      when it cites a file for context.

  A HIGH raised by 2+ reviewers is corroborated and always counts.

  For a HIGH raised by exactly ONE reviewer:
    - EXISTENCE-CLASS — counts only if the source-grounding pass independently confirms it against
      real project source, or another reviewer raised the same or a materially overlapping concern
      (i.e. it is one of the round's agreed concerns).
    - JUDGMENT-CLASS — counts UNLESS that reviewer's own review OPENS with an evidence-quality
      discount marker blockquote: `[reviewed-without-source-citations]` or
      `[reviewed-without-repo-access]`, or the reviewer is a diff-only lane (CodeRabbit). The marker
      must be the LEADING blockquote of that reviewer's review — a review that merely quotes a
      marker while discussing it is NOT marked. Corroboration by another reviewer overrides the
      marker and the HIGH counts.

  Judgment-class findings are deliberately NOT subject to corroboration. Different reviewers catch
  materially different classes of issue, so requiring two of them to independently raise the same
  architectural concern would suppress exactly the findings a multi-reviewer setup exists to surface.

  FAIL OPEN: if EVERY reviewer that ran this cycle carries a discount marker, this gate does not
  apply at all — count as if it were absent. A gate must never manufacture convergence out of a
  cycle in which nothing was verified.

  A HIGH suppressed by this gate is still recorded, its text tagged `(single-reviewer, unconfirmed)`,
  with severity `high` and `actionable` false: excluded from `open.high` only — never silently dropped,
  and never removed from the round. It is still listed under "## Current HIGH Concerns".

  This gate governs the HIGH count only; the actionable count is unaffected.

Recording rules:
  RECORD as a concern of this round:
    - Newly raised HIGHs in this cycle (subject to the consensus gate above)
    - PARTIALLY RESOLVED HIGHs: concern acknowledged and a mitigation is in progress, but not yet verified/completed
    - Previously raised HIGHs that are still unresolved
    - Actionable MEDIUM/LOW concerns, with `actionable` true

  DO NOT RECORD as a concern:
    - FULLY RESOLVED HIGHs: concern addressed with verification complete (closed ticket, verification log, or reviewer sign-off)
    - HIGH mentions in retrospective/summary tables comparing cycles
    - Quoted excerpts from prior reviews referencing past HIGH items

  A MEDIUM/LOW concern already incorporated into a plan's task, action, acceptance criteria, verify command, truth,
  threat, artifact, or a deferral disposition is recorded with `actionable` false.

Definitions:
  PARTIALLY RESOLVED — concern acknowledged and mitigation is in progress but not yet verified/completed (e.g., open ticket exists but fix not landed).
  FULLY RESOLVED — concern addressed with verification complete (closed ticket, verification log, or explicit reviewer sign-off confirming closure).
  ACTIONABLE — a non-HIGH review finding that would be invisible to /gsd:execute-phase unless a plan incorporates it or a disposition defers it.

Otherwise, after `present_results` completes, read the counters and the open concerns of the round `write_reviews`
recorded (`REVIEW_ID`):

```bash
REVIEW_ID="{the review id write_reviews printed, e.g. v1.0/02/RV1}"
HIGH_COUNT=$(specforge query "$REVIEW_ID" --depth 0 --pick '.nodes[0].fields.open.high') || exit 1
ACTIONABLE_COUNT=$(specforge query "$REVIEW_ID" --depth 0 --pick '.nodes[0].fields.open.actionable') || exit 1
# the derive writes both counts on every review, 0 included: an empty answer is a count that could not be read
[ -n "$HIGH_COUNT" ] && [ -n "$ACTIONABLE_COUNT" ] || { echo "open.high or open.actionable of $REVIEW_ID unreadable: is it a review whose counts were derived?" >&2; exit 1; }
specforge query "$REVIEW_ID" --depth 1 --kinds review_concern --pick '.nodes[fields.status=open]' --fields fields.severity,fields.actionable,title
```

Your final response MUST end with this, the machine-readable line first:

```text
CYCLE_SUMMARY: current_high={HIGH_COUNT} current_actionable={ACTIONABLE_COUNT}

## Current HIGH Concerns
{each open concern of severity high, one per bullet, a suppressed one tagged `(single-reviewer, unconfirmed)`; if none: exactly `None.`}

## Current Actionable Non-HIGH Concerns
{each open concern of severity medium or low with `actionable` true, one per bullet, with the plan change still needed; if none: exactly `None.`}
```

These two sections MUST be the final content of your response, in this exact order, with no additional "## " headings
after them.
</step>

</process>

<success_criteria>
- [ ] At least one external CLI invoked successfully
- [ ] The review round recorded with its concerns
- [ ] Consensus summary synthesized from multiple reviewers
- [ ] Temp files cleaned up
- [ ] User knows how to use feedback (/gsd:plan-phase --reviews)
- [ ] With `--cycle-summary`: the final response ends with `CYCLE_SUMMARY: current_high=<N> current_actionable=<M>` followed by the two `## Current ...` sections, the round's `open.high` and `open.actionable` (step `cycle_summary`); without the flag, none of that is emitted
- [ ] With `--cycle-summary` and no review run (every lane failed or refused): no CYCLE_SUMMARY line at all, never zero counts
</success_criteria>
