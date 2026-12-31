# roadmap: the launch of a desk lamp

A product team is launching **Halo**, a desk lamp that warms its light through the day and is set with one
dial. This project holds the launch as a checked roadmap: the project, its requirements, milestone v1.0 and
its phases, the decisions taken, one phase's discussion, and a verification.

It is `.spec` only, on `@specforge/checks` and `@gsd/core`, with no code pack: SpecForge outside software.

## Layout

```
spec/project.spec       # project halo: what it is, its core value, the budget constraint, key decisions
spec/requirements.spec  # LIGHT-01, CTRL-01, PACK-01, SALES-01, SALES-02 (v1), RETAIL-01 (v2), APP-01 (out of scope)
spec/v1.0.spec          # milestone v1.0 and phases 01 product, 02 packaging, 03 pre-orders open
spec/discuss.spec       # project decisions, phase 03's context, decisions, deferred idea and discussion
spec/verify.spec        # the verification of phase 01
```

## Try it

```bash
cd examples/roadmap
specforge check                       # 0 errors, 0 warnings
specforge query SALES-01 --depth 1    # the requirement and the phase that holds it
specforge trace SALES-01 --partial    # SALES-01 (not_run) → no plan → no deliverable
```

`trace` also prints two `I210` infos on stderr, each with a hint to `specforge add @code/core`: the
requirement thread reads tests and code items, the kinds of `@code/core`, and this example loads no code pack.
They are expected; `2>/dev/null` hides them.

## Plans appear when gsd runs

There is no plan, task, research or UAT entity here. Plans and tasks appear when gsd runs on this project:
their verdicts and hashes are recorded by the harness, not written by hand. Until then each requirement's
thread stops at "no plan", which is what `specforge trace` shows.
