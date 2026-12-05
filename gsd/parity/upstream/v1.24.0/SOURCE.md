# gsd-core v1.24.0: the configuration roster

Frozen so the roster check (`gsd/core/tests/settings_roster.rs`) runs offline and fails when the tracked tag moves
without the snapshot.

| File | Taken from |
|---|---|
| `config-schema.manifest.json` | `gsd-core/bin/shared/config-schema.manifest.json`, unchanged |
| `config-defaults.manifest.json` | `gsd-core/bin/shared/config-defaults.manifest.json`, unchanged |
| `model-catalog.json` | `gsd-core/bin/shared/model-catalog.json`, unchanged |
| `capabilities.json` | the `config` block of each `capabilities/*/capability.json`, one entry per key: `{capability, type, default, values?}` |

- Repository: <https://github.com/open-gsd/gsd-core>, tag `v1.24.0` (commit `9302bb79b05978f2f061cbaf0cfe4e9929dac960`).
- Licence: MIT, Copyright (c) 2026 Open GSD (`gsd/core/LICENSE-GSD`).
- The roster also names keys only `docs/CONFIGURATION.md` lists (`parallelization.*`, `dynamic_routing.*`,
  `worktree.baseRef`, `context_profile`, the tier defaults of `effort` and `fast_mode`); `settings_roster.rs` lists
  them by hand.
- Defaults come from `config-defaults.manifest.json`, then the capability's own default, then
  `docs/CONFIGURATION.md`. Where the docs disagree with the defaults manifest the manifest wins
  (`workflow.inline_plan_threshold`: docs 3, manifest 2).

## `gate-cutover/`: deterministic gate verdicts

Verdicts of gsd-core's deterministic `gsd-tools` gates, copied unchanged by `git -C <gsd-core> show
v1.24.0:tests/fixtures/gate-cutover/<file>.json`. The fixtures that produced them are built by
`tests/fixtures/gate-cutover/arms.cjs` (`dc`, `vp`, `gap`); `gsd/core/tests/projects/gate_cutover/` is their twin, and
the tests in `tests/cli/parity_plans.rs` and the passes' native tests reproduce the verdicts. r44 T10 vendors the rest
(171 in all; see "r44 T10" below).

| File | Read by |
|---|---|
| `gap-analysis-plan-post-enabled.json` | the table and summary of `gsd/W317` (`passes/scope.rs`) |
| `gap-analysis-plan-post-disabled.json` | no `gsd/W317` with `workflow.post_planning_gaps` off (`tests/cli/parity_plans.rs`) |
| `decision-coverage-plan-{uncovered,all-covered,no-trackable,disabled}.json` | `gsd/E310`: the uncovered decision ids, and none for the other three (`tests/cli/parity_plans.rs`) |
| `verify-command-paths-phase-{findings,clean}.json` | `gsd/E320`: the blocker rows (`tests/cli/parity_plans.rs`) |
| `verify-failure-directions-phase-{findings,clean}.json` | `gsd/E507`: the `missing` rows (`tests/cli/parity_plans.rs`) |

## `agents/`: the 15 core agents

The 15 `@gsd/core` agents of `gsd/core/contributions/README.md` (the Agents table), copied unchanged by `git -C
<gsd-core> show v1.24.0:agents/<file>`: `gsd-<name>.md` for each, and `gsd-<name>.compact.md` for the ten that have one
(all but executor, phase-researcher, plan-checker, planner and verifier). `gsd/core/tests/port.rs` maps the port under
`gsd/core/assets/agents/` against each copy here span by span (`gsd/core/tests/port.lock`, ADR 0332): text that is not
upstream's is an own span with a group. Both copies are MIT, Copyright (c) 2026 Open GSD (`gsd/core/LICENSE-GSD`).

## `src/complexity-trigger.cts` and `tests/complexity-trigger.test.cjs`: the complexity scorer

The refactor trigger's decision-point scorer and its own tests, copied unchanged by `git -C <gsd-core> show
v1.24.0:src/complexity-trigger.cts` and `…:tests/complexity-trigger.test.cjs`. `gsd/core/src/commands/complexity/`
ports `stripLiterals`, `scanFunctions`, `analyzeSource`, `isAnalyzablePath` and `evaluateCandidates`, and
`complexity/tests.rs` ports the test cases that exercise them, with the same source text and expected scores; it names
the cases it leaves out (the baseline file, the proposal file and the JavaScript module's exports). Both files are MIT,
Copyright (c) 2026 Open GSD (`gsd/core/LICENSE-GSD`).

## `src/clusters.cts` and `tests/clusters.test.cjs`: the skill clusters

The ten named groups of skill stems `/gsd:surface` enables and disables, and their own tests, copied unchanged by
`git -C <gsd-core> show v1.24.0:src/clusters.cts` and `…:tests/clusters.test.cjs`. `gsd/core/src/settings/surface.rs`
ports `CLUSTERS` (names, order and members) and declares one `specforge.surface.<cluster>` setting for each;
`tests/cli/cmd_surface.rs` pins the port against the vendored file. Both files are MIT, Copyright (c) 2026 Open GSD
(`gsd/core/LICENSE-GSD`).

## The edge probe: `src/edge-probe.cts`, `src/probe-core.cts`, `src/spec-section.cts` and their unit suites

The spec-phase edge probe's engine (the edge adapter and the generic probe core) and the SPEC section reader, with
their own unit suites, copied unchanged by `git -C <gsd-core> show v1.24.0:<path>`. `gsd/core/src/probe/` ports the
first two and their suites' cases (`probe/tests.rs` names each case it ports and each it leaves out), and `specforge
query` answers the third: a section is supplied when the spec holds an `edge` or `spec_prohibition` entity. All six
are MIT, Copyright (c) 2026 Open GSD (`gsd/core/LICENSE-GSD`).

| File | sha256 |
|---|---|
| `src/edge-probe.cts` | `db6733c3a54533536cf745cade784f0b3229f04f743aa09485adba52d1c7a092` |
| `src/probe-core.cts` | `67c43d89356ceab957cda803569ace8512c0b3be861d0e095da728928f3dca75` |
| `src/spec-section.cts` | `dc597185394651f0cb270dceefb8c86fde91b7ec3fac921e760ed635a4afa8dc` |
| `tests/edge-probe.test.cjs` | `208d6e3b70c5e1b38decdfeb0a9b85755dc085ecf245037aec71e18c371e9b54` |
| `tests/probe-core.test.cjs` | `88bd7a08aeca554962d3169a023bb22fb1ec09a8e71a25a729bf449f54fed348` |
| `tests/spec-section.test.cjs` | `2066e0a4d60c3bb9a89222ecb97f1c96337ecc32b7362f91962388fc68ff1c38` |

<!-- r42 workflows begin -->
## `gsd-core/`, `commands/gsd/`: the lifecycle workflows (r42)

The workflows, references, templates and command files the 16 lifecycle prompts of `@gsd/core` port, copied unchanged
by `git -C <gsd-core> show v1.24.0:<path>`, at the path they have in the tag. `gsd/core/assets/<path>` is the port
(`gsd/core/tests/port.rs` maps each against its copy here span by span, `gsd/core/tests/port.lock`, ADR 0332: text
that is not upstream's is an own span with a group, such as a relative link that left the tree and became the absolute
URL of the file at the tag). A file whose relative links leave this tree, or reach one that does, is kept as
`<name>.md.txt`, so the repository's link check does not read it. The command files keep their frontmatter here; the
port drops it, because the slash binding carries it. All files are MIT, Copyright (c) 2026 Open GSD
(`gsd/core/LICENSE-GSD`).

`src/runtime-artifact-conversion.cts` is the source of the host adapters `gsd/kit/src/prompt/host.rs` ports (Codex's and
Cursor's text rewrites and adapter headers), and `tests/cursor-conversion.test.cjs` and `tests/runtime-converters.test.cjs`
are the tests whose vectors `host/tests.rs` runs through the port.

| File | sha256 |
|---|---|
| `commands/gsd/add-tests.md` | `024dc3b6723c9093f3821a7f9e30dcb61e535af0030a79232e7f4a782820f1f3` |
| `commands/gsd/audit-milestone.md` | `b28b71b64e12bee7d3fbdedc9ee1c3e7e6b1e100686cf4e454f8936b78f4cb55` |
| `commands/gsd/audit-uat.md` | `2ace7e6e01b8a22ef2de8617e1453cd7c5cf75289eccbea5b595cab3e55a2e15` |
| `commands/gsd/complete-milestone.md` | `32153846d9ba35001101dd410fd496270557d3284644079e41a006c4b2b45256` |
| `commands/gsd/discuss-phase.md` | `6302cf0b4afa6d8df67f5322a1d80b56eadb28f9f3d55e3e25b3ae89b83bdf22` |
| `commands/gsd/execute-phase.md` | `fdcce4ccdc10e4dc782f7be8f787d7ce1736c25b0531f193e5b5ca204f93866e` |
| `commands/gsd/mvp-phase.md` | `f4403d0841bfa0046ffe311bb70827c97b6b208db4f1583d659558b70f600f2c` |
| `commands/gsd/new-milestone.md` | `c16ae47c7eb66994c8b392e87a92f4dd91d2f26d860ae870a66f63a7977e7380` |
| `commands/gsd/new-project.md` | `ded6480ead46789a5616e42a896d1dfaa28104f3cec316ce3320c49a128b1afb` |
| `commands/gsd/plan-phase.md` | `03c2ea26a9f4c480fa587bd647551399156c419803dcdf6ad9de259adcaeacf0` |
| `commands/gsd/plan-review-convergence.md` | `76127a65bab10297ac7d20412a2c98742ed8cdb268f8d11acda30be597f5cf1b` |
| `commands/gsd/ship.md` | `b63cc58605b7ccaee6cca771fa68c010f14433c5dbf69567aa748cc6e3b7b68e` |
| `commands/gsd/spec-phase.md` | `99120491c57e274edb56027c5a9573cc6fd6da9fa37304816fda69bbaabebeb1` |
| `commands/gsd/ultraplan-phase.md` | `6ce468cd97f99a3d81a7db17baba2ae20858972e1f0090b621e56d58d9a76cb8` |
| `commands/gsd/validate-phase.md` | `47da3f45f5fb517864921413d06e824dda19ba9272e34192d5c7d5ca1eea73d1` |
| `commands/gsd/verify-work.md` | `9c39dbeceff668986060da04e49ca63a66a8b89b1b3276963814b657e887a084` |
| `gsd-core/references/agent-contracts.md` | `578eceea1fe6c3062b835c2913a76c31c0b6474573d7ef1b4c983f0d7ea41d2f` |
| `gsd-core/references/agent-skills-bootstrap.md.txt` | `a4c2b78b7cb18c01d7ea44e6d50b151f9c611c331d38f90d98095c075096a7b3` |
| `gsd-core/references/checkpoints.md` | `a0499588117c62e5ae2b3a53c1ae6fcea0941e5e176151814bd18247d985370f` |
| `gsd-core/references/compact-content-gate.md` | `30b27c97f5aa9d650a3302c484a3c800934a8b32aa9c57a087199d4f5c4a26e0` |
| `gsd-core/references/context-budget.md` | `0376465732822d601aaedf7073c5b8cae1cab110a256c7ef995405b6874d90c4` |
| `gsd-core/references/dispatch-isolation-gate.md` | `453614e10e17f876ebb97d50a3ac79840046d24ef6c6c2f424076d4dab15b145` |
| `gsd-core/references/doc-conflict-engine.md` | `aab20aa678c51b617d9f3be6b909c26105d95460400c5c8942191e89e7c1f919` |
| `gsd-core/references/domain-probes.md` | `62d23ed1992c48a93b96585c407c8ba3b0b0b76f5f8b7122a0402df17a154392` |
| `gsd-core/references/edge-probe.md` | `696ac314f669b769f1d88bc06905842a62041042f3e0309314fe9abdd77c7305` |
| `gsd-core/references/execute-mvp-tdd.md` | `8cbd16a8649bf3f3326a483e8c1ff8967c7cf92570df892721362391e19d5dd7` |
| `gsd-core/references/execute-phase-between-wave-reset.md` | `bca7832658633a2bff35e39eb733b4b96a5dd6b02c40d8328065d5ca1a4084b0` |
| `gsd-core/references/execute-phase-context-guard.md` | `447dbe3d1363579a6640e623d46fddf6a2e394f2d674a8254b20892aa35faba5` |
| `gsd-core/references/execute-phase-quota-recovery.md` | `c4ca0ee3875b6e0270501460f72fa9901c6e6d7ccbc59bf0404a438b6520fc54` |
| `gsd-core/references/execute-phase-requirement-revert.md` | `9c72e1a082ced37d7298d2c0ee6f31c736bc3c6abfd0ce1243486d98924e6f0d` |
| `gsd-core/references/execute-phase-response-language.md` | `ef2fd7cd7b7cefa24448d262a019bbcdc34b42f06a9582bea3680c7e6443c5cb` |
| `gsd-core/references/execute-phase-wave-guard.md` | `603fc49c18aa76a05a50544d7482e639ee9039872c51a7014b78b4239ec34fa6` |
| `gsd-core/references/executor-examples.md` | `2de8e6a99861e9b12e17d9dd6ffc37b7340274784dbc3b020e3fbc0bf900be45` |
| `gsd-core/references/failing-direction.md` | `6f91f97e2508f76a44d4633a783f651c9c700ece7cea0e8202b13fdfb39a8cce` |
| `gsd-core/references/few-shot-examples/plan-checker.md` | `aac7d938bb4ed6d4087dd15897f13f38bd588731db4c8358f8991a1557e1a221` |
| `gsd-core/references/few-shot-examples/verifier.md` | `5badee4560b14ae8c88bff81749a7d16b506b73de2b3e4092191cd08d1f14a32` |
| `gsd-core/references/gate-prompts.md` | `c49339fde70d7330f1407466a90e50bb9edeb39a540b4564e3e283f2e47aedd9` |
| `gsd-core/references/gates.md` | `bd79c7f90c8cb8d702b4893fb312f82679050824a1fab0fb1f2f4dc22b58ec97` |
| `gsd-core/references/git-integration.md.txt` | `a4d9fb53a1ddacace0cb6325f52dbfb8dc2eba3d906a55ca774a4f350d3f6ae8` |
| `gsd-core/references/gsd-run-resolver.md` | `2c7513820693ac7721f1dcab3f10c816165277959d765d73390f3f6b4fdab9be` |
| `gsd-core/references/honest-verifier.md` | `601aab061a9d5a3260b44e62ee6a5fb8918ddc8a665a4b24b0b83c8e578c878b` |
| `gsd-core/references/ios-scaffold.md` | `5ef0cb7e0fac891f092e5faef305b4abdc8197ef1a522579eca5edfaefee6ec0` |
| `gsd-core/references/loop-hook-dispatch.md.txt` | `261e5c135944dcad18fbc586f6da7e9dbcb190ff3147620d250ab0071af09279` |
| `gsd-core/references/mandatory-initial-read.md` | `fe59abce693717cf4e55c2050d28c9976c5d9e0499ac5a4f73c7979599c3b443` |
| `gsd-core/references/model-profile-resolution.md` | `dd8743209b63e51dca8a26698b042115b3ef2daa31c29e4d0d9f9a5753cc7052` |
| `gsd-core/references/model-profiles.md` | `4ef9205684398dc8f30f7e98cbf223bf7a37e79612ae71035c52d74d0ff529bc` |
| `gsd-core/references/mvp-concepts.md.txt` | `9f0fd9364e5da2f8a49bb1917ed8899478a3128be149e56cc2ca5bb774327315` |
| `gsd-core/references/nyquist-compliance.md` | `513417f4095b4e75d1c0b903e6fab20704faa103ca095b32c3f3d4d7b81612c4` |
| `gsd-core/references/phase-argument-parsing.md` | `a381794f326f91a2b7eb974b51fbabb89162cb5630cac64072ccdfa64acfe5cc` |
| `gsd-core/references/plan-checker-examples.md` | `6e20d4d2c7fe88a85825769a597176b2b8ab156361657a0da5acf368e5045fc7` |
| `gsd-core/references/planner-antipatterns.md` | `23495282315d14a99d849ddbe87744e4a8b1be8d5fe68515b626c2312635fbef` |
| `gsd-core/references/planner-chunked.md` | `5c0a6371048cede46a475ee444f7a47117cd8b7f9209ffdc43a17e702130681f` |
| `gsd-core/references/planner-coupling.md` | `27a8e4553981282a0c60397c5ec94c0d0663c1f11347f5093fe3ef7091135480` |
| `gsd-core/references/planner-failing-direction.md` | `edeede3e6d7ec5671ad7b34eb7647a029dbc6c29c2aaa4eb7dc68a91f03678f0` |
| `gsd-core/references/planner-gap-closure.md` | `6d773b09c373eab5a53bb92f8a108fe394ed96fea1aff7074ee6080900500a9f` |
| `gsd-core/references/planner-guidance.md` | `749f5db630f62827e642834ef57e244ccbf7e14c4805f5110ea97ab9c6908fcb` |
| `gsd-core/references/planner-interface-context.md` | `b28fa3da6ae739a81de4287e3fe893133e46ec406a8ee73355ec46145a9d9b15` |
| `gsd-core/references/planner-load-graph-context.md` | `716edc9ed70118856f0280a3b78727e6f8a810ace5f0abd42d3497cfe2bb4ae9` |
| `gsd-core/references/planner-mvp-mode.md` | `969e533bdf7942ea04573340139d00bdd8e03f4ee1fc09e53d348c452688c5a3` |
| `gsd-core/references/planner-preconditions.md` | `9e482ba753ce3be47a7409673ee656be054af33c7f722548f5fdab2128689cce` |
| `gsd-core/references/planner-quick-batch.md` | `517d562bdc4aa2fbabd831ae363c67a6e58097d302acf2cbb02b198a591a577c` |
| `gsd-core/references/planner-reversibility.md` | `90cf268c14f88e577b5fb6ad83341f0e8860c9c110f212e66eb889d22d669d0e` |
| `gsd-core/references/planner-reviews.md` | `7747edaca4ff22c7872f8dc47be3319c4b052a17128229f3b2c59e56243ec9bb` |
| `gsd-core/references/planner-revision.md` | `3f5b3d86ae4ca8eaf248dd1804313718ed0e38c14bad999926ded522d9b57279` |
| `gsd-core/references/planner-source-audit.md` | `7de5bdb07232ce0b1a9f9217164e1635de30c09cc129f3fc1d10f44a9de7a704` |
| `gsd-core/references/planner-verify-command-grounding.md` | `04c8dc15875942f6488618edd6f917d311a666b1dc7a5a2c973b536979c289d0` |
| `gsd-core/references/planner-verify-command-validation.md` | `865fcb69e8309c5baf35dcb974f33a7a17d2fbbd52668597e7e18f28baafc26d` |
| `gsd-core/references/prohibition-probe-fixtures/01-streak-reminder/expected.json` | `f10df472f2846cc62779f4cb686d7abfc76e5b66571e4d13d84f80aced83408a` |
| `gsd-core/references/prohibition-probe-fixtures/02-clean-utility/expected.json` | `31e8a781eeffe02099947f62a0de445af72b07a2cf444bcfa882a8d234f10018` |
| `gsd-core/references/prohibition-probe-fixtures/03-multi-prohibition/expected.json` | `70a532a7cc1b6ae8b71ac16c959bcaba49261b2df550b7bc92dca669c2759459` |
| `gsd-core/references/prohibition-probe.md` | `f92d998be932a3e96bc7975b1c7f1a931f34ae2d75f46a5438a49d223fe8a0b6` |
| `gsd-core/references/project-skills-discovery.md` | `b92a79f06a286132a6c7ff0f4d7bc63bbf467b63b7d824fadf14dbfd66751d4c` |
| `gsd-core/references/questioning.md` | `a8c988cab05f4651f9b88b7e6217fc8569ba4748a795a47711ee8cf64b2c70b0` |
| `gsd-core/references/research-documentation-lookup.md` | `da9b532d11aeaeb3e8ab4079a50ef92165dd0e98e83e425aa22ddcf29df71e81` |
| `gsd-core/references/research-philosophy.md` | `62930e66cc979c1a0f9870f1f7725365467f0393ce50780aa5d789ece0ad1b07` |
| `gsd-core/references/research-verification-protocol.md` | `9c38c9d9a687e67914c85c9e7e47c8a23366abbee90607065b5398255c2ae572` |
| `gsd-core/references/response-language-directive.md` | `0beb50ccb19fa3489d3398c5280c745e1af96a9f7a8c60f370f70539cc949d5d` |
| `gsd-core/references/revision-loop.md` | `09cf2d9ac1821cd2f8b8a708aa52af53f1c09cded910cedde84fe8624bbb5967` |
| `gsd-core/references/runtime-aware-dispatch.md` | `125ff8314dc243a59bcae1d95c13939874bd7057d09a956e9aad54944473362c` |
| `gsd-core/references/scout-codebase.md` | `ba266ecc18fbf1720ba7f0caa410c9517c720686b01164149fc64104eeddf62c` |
| `gsd-core/references/security-asvs-levels.md` | `4774fac3b94b6ca85dace3995fc6942cd81fd9a4918cfb487c6f3d78b5870434` |
| `gsd-core/references/skeleton-template.md` | `f11e9cd2948bd33c26b709751ba0fe18ac0892b4f3e1fe209920c5ab1e22e42a` |
| `gsd-core/references/specless-probe-fallback.md` | `7aefa777b068907f579f16edf08ffb3907be3249bd40b36d057f93e50aed32cc` |
| `gsd-core/references/spidr-splitting.md` | `6c495fbfebdb42e75db9805bc97350b7e885ca8e822739c3a72a0075690c11e2` |
| `gsd-core/references/tdd-gate-dispatch.md` | `f982265c192a204d068f1f37ceef3abde1bb82eb8fe00f235118f9120c76ac2d` |
| `gsd-core/references/tdd.md` | `73b6ed3b8a3fa56811a54ee70997c8342c37ae893b81f4683e259cf84ed17a54` |
| `gsd-core/references/thinking-models-execution.md` | `dcc650a8b5f3e0495085a2935d2a6420d8c70a6ad8586e1539058316540e2978` |
| `gsd-core/references/thinking-models-planning.md` | `7cc8aeaa693497d751fe52a20a045382edcd07a23efd296887c378754a42925b` |
| `gsd-core/references/thinking-models-research.md` | `5f6bf3f3b889c6e485c88b25cf91494172b9f1f66222372663db2a2c06a505cd` |
| `gsd-core/references/thinking-models-verification.md` | `a71a933d51ca3d8dd2534e27ae93d6148a5ea8b66e37a5e61b879cff25da31ac` |
| `gsd-core/references/thinking-partner.md` | `41069529ef776e391270c384ec392d61e911d0e793c9e7c923b154e6dd38bd5e` |
| `gsd-core/references/ui-brand.md` | `189bb64babb007a09d1610f0ee8013cdfd4c04b82428a334b68f3dddbc015c83` |
| `gsd-core/references/universal-anti-patterns.md` | `bacdc27e0718d0e26a6a1fffec10013dffbccd3f34501d456f6b5b1f2a04b8e0` |
| `gsd-core/references/untrusted-input-boundary.md` | `d33b80d4d348599a3e34074c295c091886509f6afa594926feeaad415cdfa606` |
| `gsd-core/references/user-story-template.md` | `0cc50e06a144ff8ac09b4fca7252cf2c42b53fe277058f230328aa020d5f71ce` |
| `gsd-core/references/verification-overrides.md` | `8213de9bd62283b60065db2e7b715f537d8304e7053dd4a7701f4abfa00f4f55` |
| `gsd-core/references/verification-patterns.md` | `085d3a07d7382a8e94d66ff112276e3adb30d8ee17bb568dc1d9f0a27a56efa7` |
| `gsd-core/references/verifier-evidence-gate.md` | `dcfb6700cdbd667631c1d5c4a480442a0655120cfb5260c5360950136354f27b` |
| `gsd-core/references/verifier-phase-gates.md` | `0e922a8c361b2aadf637ef5e3692b02505eb8b966b80719470e67345ec372a0e` |
| `gsd-core/references/verifier-wiring-patterns.md` | `9f0d2405f4cf6dca66fcd2e28c711bfd7fb3e565a181d9ebbf8bf923e25917de` |
| `gsd-core/references/verify-command-path-resolvability.md` | `0e87f599b538d0ba72d6eff39eafbc1d6702636e771425e05b436d199361318d` |
| `gsd-core/references/verify-mvp-mode.md` | `abc46246b08e1d929db1c4d69768888e7e2e9f505df337c154d4c4ae09453722` |
| `gsd-core/references/workstream-flag.md` | `b0d2e61ae97fca64fa0a9d452b3203c370b75b954ca9e1ac47a0e2fa7ca265b4` |
| `gsd-core/references/worktree-branch-check.md` | `4ee765889967c7a144d7871201f9de6e1dd745ebe98876e082699e13880a39d7` |
| `gsd-core/references/worktree-path-safety.md` | `1eaae641103c961f9fa0adcf39810ed1596ed476ed1dc4c91aefbafb508fe92e` |
| `gsd-core/templates/UAT.md` | `19823ed0f9499ad5fca73832abdc71c07753eadb770409395175565333ed2597` |
| `gsd-core/templates/VALIDATION.md` | `e2281534271f86b7d3c62e833b3c3533b1251bb062596f859c1c4cb3050e550e` |
| `gsd-core/templates/context.md` | `69b01e7909ea3f661d5b0fcec5470314f74176aa5bd998939d80d74c03fd07d9` |
| `gsd-core/templates/milestone-archive.md` | `591b6decdc0c0e51fba1359ed015ed140b33d50a9dcf9c0dbe149d605e3e5f54` |
| `gsd-core/templates/milestone.md` | `74d2f750ae9f4a9c18feec3708d8f414c5b15148b22eb7da554dc2da87587711` |
| `gsd-core/templates/project.md` | `4f311fb1b05b823bd00c655f737b546b98bb1123e0b20ca673ff5a0a3b6e5cc1` |
| `gsd-core/templates/requirements.md` | `a44de4c2f146e473265777500951b12642553606b613168001ed2577d9e968d4` |
| `gsd-core/templates/research-project/ARCHITECTURE.md` | `746b9ef791d758b0222ca03e03d6da314f54c0d560966b5a3d34766b1553b1ea` |
| `gsd-core/templates/research-project/FEATURES.md` | `f2b800de5df91b0f567dbe85754be2bf40fe56cb62da5cf6748f7a3cfe24fd8f` |
| `gsd-core/templates/research-project/PITFALLS.md` | `3ef75fa768422eeca68f4411d1e058c1f447a23a23a43aaed449905940c0cf52` |
| `gsd-core/templates/research-project/STACK.md` | `82c85799ac4dd344441370e791f09563119f62843034b3a094876a476c2bd4e5` |
| `gsd-core/templates/research-project/SUMMARY.md` | `dceb2f346388839d9fce7c8de9ffff2354b8539880e5dadfd10fccfce0062997` |
| `gsd-core/templates/retrospective.md` | `03981e30dd760103c1ea91d31ad24810feb082a388b4231d3a03a2c8ca386c5d` |
| `gsd-core/templates/roadmap.md` | `e4e35a9eb5dd4d4f2b4aed28ca6896c5bf4d652ad565f698325a56a7e840694f` |
| `gsd-core/templates/spec.md` | `26d55bce940f0288cf1b9796b7b99374bc88f53491d445bfe8f8c88d8551900b` |
| `gsd-core/templates/state.md` | `03d21c7d9e571d2684beaf00198d4f371832a4770255d52dab578973cbb4a0a9` |
| `gsd-core/templates/summary.compact.md` | `6416b41b39410bcb21491ed33d81da35e975e2410a70325d082de54b61934c8e` |
| `gsd-core/templates/summary.md` | `605125f679978bd8da28d686ae4b696473f0ed72ff096af57a790cf0f5af0433` |
| `gsd-core/templates/user-setup.compact.md` | `b60869ee028f4c96651fe27baf6fc85167b4f4dafabcad8cd568e52b89099c79` |
| `gsd-core/templates/user-setup.md` | `07c227403d62a9e0cae43a7ee0f9db7d667383e42fefb799067da6b39db145c0` |
| `gsd-core/templates/verification-report.md` | `49d7842d10aa378a71491720bd1fbda593e8f9aa47b8d38876094901ab33bc76` |
| `gsd-core/workflows/add-tests.md` | `866b947be0ba5aed57bea283487c1907afec77cf3dfc4852602cab5e011f948d` |
| `gsd-core/workflows/audit-milestone.md` | `01c800fd612a33519c5ff79a531e197a6bc5f9de0ecfbfbd76765d5137fd9f3f` |
| `gsd-core/workflows/audit-uat.md` | `1ba19ab84f804116ca14e1fa15f2c47e331b22e3a865f89e2a1f54e9c1f3fe25` |
| `gsd-core/workflows/complete-milestone.md` | `d577b0e644ca9b684acce7562de2118009a6f9a853478e71fb72c49c697b8162` |
| `gsd-core/workflows/complete-milestone/detail/elaboration.md` | `5994d74f6d5ae524712d4f480e887ec132b24ce2758aaec1c823d8691a237781` |
| `gsd-core/workflows/complete-milestone/steps/git-tag.md` | `b23ca6b8bb37fdd11b597c027b6a65279ca0764afe1b65cb9e3409a33c9ff437` |
| `gsd-core/workflows/complete-milestone/steps/project-md-evolution-review.md` | `3759fe4a7ad089f3044af15dbb89c46b1d9e4bdc68685f0ef0db1efd3cca7e6c` |
| `gsd-core/workflows/diagnose-issues.md` | `e3ac1a21d55719ba818ca84d656706f8b7e3e491c9ebce6e81cb30255a700f6f` |
| `gsd-core/workflows/discuss-phase-assumptions.md` | `b0b0cd4a0c398722ae32815b478c546604fa50214773f4294106f14b6f64aa40` |
| `gsd-core/workflows/discuss-phase-assumptions/steps/auto-advance-dispatch.md` | `b29510c8bb53cbb7ce057f2b2fc44a04b332026610d385a1a4104d4246da01f8` |
| `gsd-core/workflows/discuss-phase-power.md` | `60157b753a368d7715d9ab6167703b89120d7e79d02014270a96cdba01876312` |
| `gsd-core/workflows/discuss-phase.md` | `2e215a65f8e6de18e97961fba436d5c6dddc899c6a48dcf733449065a74c8cd2` |
| `gsd-core/workflows/discuss-phase/modes/advisor.md` | `cc6638b7b8ffb539afc71cfeec39e639f5902d8bc4138476b17b65c268eac514` |
| `gsd-core/workflows/discuss-phase/modes/all.md` | `c20f95c2c2e9f99f8a37fa292c91f745aa5b18444fe3a44bf6652ab6e323fd64` |
| `gsd-core/workflows/discuss-phase/modes/analyze.md` | `440ef488ba9190d1f3e85729ad1a703614a024effb057e681e76265df04c71eb` |
| `gsd-core/workflows/discuss-phase/modes/auto.md` | `eb1ce55f87047412006bdd40de3a22ea9c48374417d62dea11fdc37a4d5627a1` |
| `gsd-core/workflows/discuss-phase/modes/batch.md` | `9a73b49bc7f435cc4e027e5e7bc9d83fe3ccf1b1ba17dd4b770e20e5282fa8d0` |
| `gsd-core/workflows/discuss-phase/modes/chain.md` | `2545b5572db84f9f5567d5f33246931eebdd195f63597473c572161d2ce10437` |
| `gsd-core/workflows/discuss-phase/modes/default.md` | `cf16a9da917a4499796156bc5ec294299bc75426380ba80473bd14284546f228` |
| `gsd-core/workflows/discuss-phase/modes/power.md` | `ee79bfb72dd35a2b361e8563a488332973553a82e1961105a5f9612b4b5fd216` |
| `gsd-core/workflows/discuss-phase/modes/text.md` | `9644af8abce4766d51abda6654251aa91557a78023f90c0ee60875e928dc8909` |
| `gsd-core/workflows/discuss-phase/templates/checkpoint.json` | `e3bc3dca49db59eb02d2461bb98a53c9ecac041aab377c19a6091d1a517ba186` |
| `gsd-core/workflows/discuss-phase/templates/context.md` | `323884311c94fbc280d0ebbfec7b906bc792e0d50926c4021a24c156eef0378d` |
| `gsd-core/workflows/discuss-phase/templates/discussion-log.md` | `e829d02ec03db8bbc4157845e52283074ef57b9491c04f73833f2cb0876456df` |
| `gsd-core/workflows/execute-phase.md` | `a46032d35afedf899c817e0483a24f9686ad8e55d48522f8fe7dac10ef5861fd` |
| `gsd-core/workflows/execute-phase/detail/elaboration.md` | `6e414bf165124160134f99e2e585898be6252d573248be0d55b645e2d9817e66` |
| `gsd-core/workflows/execute-phase/steps/code-review-disposition.md` | `4b58eec2685a5f6d8d8ad448cd9eb1e13a63b8dab66fd2085316ba2c374a71b5` |
| `gsd-core/workflows/execute-phase/steps/codebase-drift-gate.md` | `3d95f611c22737629705f1ba1da4da41aa9de91a6404b8c50e49537849250b62` |
| `gsd-core/workflows/execute-phase/steps/completion-reconciliation.md` | `87ffd2a105aea8254b83e7687146b5b79437665fde3c67d8b4f0beb989115909` |
| `gsd-core/workflows/execute-phase/steps/executor-isolation-dispatch.md` | `639a29bb3dd01ec255145cfd0afd5c13b67f523dcd06ca543efc5848d062b47f` |
| `gsd-core/workflows/execute-phase/steps/executor-progress-policy.md` | `f12624b5f12ef6b61bf51ac24f7d98081c25adec2985c6becfc5436ca09b15dc` |
| `gsd-core/workflows/execute-phase/steps/gap-closure-artifacts.md` | `68e26d5ca3378eec873204c4bcf9ba039c5687db15864d55b01bd64c00f4e551` |
| `gsd-core/workflows/execute-phase/steps/partial-wave.md` | `e4f2c7fabcce21ef1ae880d220c62202ce9506afeb7993f44da267448b2054ad` |
| `gsd-core/workflows/execute-phase/steps/per-plan-executor-routing.md` | `8b97f7a5713eced73f54385dde4ac6351c68950e2092a55fe7818bbd37949159` |
| `gsd-core/workflows/execute-phase/steps/per-plan-worktree-gate.md` | `5621842d2e9faca738cc649a3bc54de1ce7c4116a6e3325c669aaa50f2879b2b` |
| `gsd-core/workflows/execute-phase/steps/post-merge-gate.md` | `f182ae0f4138dceedff536512248726cb2a23be1ee89b8a19fa0418f0cfe6a3d` |
| `gsd-core/workflows/execute-phase/steps/post-wave-requirements.md` | `7de9b73d8201938a194ea06eded240a0c355d310274972b08f903bc360630e0e` |
| `gsd-core/workflows/execute-phase/steps/pre-execute-gate-hooks.md` | `c1ff1d213cd5ababf316d901294eb6cd5c2c050c637a0456d9b08a70e5c64ea6` |
| `gsd-core/workflows/execute-phase/steps/protected-branch.md` | `19289f31d53b876c24a989aec2e1a20b0d01be566274dd535cf56b4ce7a6e862` |
| `gsd-core/workflows/execute-phase/steps/ready-wave-gate.md` | `3a7b24b4e2fd5d342e4676f64b095615927d83324f47a27f375a50fa1727920b` |
| `gsd-core/workflows/execute-phase/steps/regression-gate-run.md` | `68cbb6a6c8bc7054cc39be89c9b59ee0f695619a0a08ab39d6bf3e437d4eae78` |
| `gsd-core/workflows/execute-phase/steps/regression-gate.md` | `c8c853f094a8b12cc19d4a2a61c99db3eccfd4981747fde8ddc59a6e445305a8` |
| `gsd-core/workflows/execute-phase/steps/sequential-root-pin.md` | `d7bee53684edbfb6e73d204907123f15e00a56508683d79e6a5e6fd46c09388c` |
| `gsd-core/workflows/execute-phase/steps/tdd-applicability-resolution.md` | `d7db442ecc1b15d13fe910b1655d35552b13cb912a573c1f52a513e1040bec83` |
| `gsd-core/workflows/execute-phase/steps/tdd-gate-split-dispatch.md` | `88196362a5c92a80638f8895d2272980162bc781348ffd768aef60617bb1dd29` |
| `gsd-core/workflows/execute-phase/steps/threat-id-gate.md` | `7fcba1e23e636eb668933d7f5e09ce6bcc7c15b2cb6749471cbc53a0f99921cf` |
| `gsd-core/workflows/execute-phase/steps/verify-phase-goal.md` | `36bc02364638d74bebd37e2afc21fee09176e30a3075f563135adcff8874cce6` |
| `gsd-core/workflows/execute-phase/steps/wave-post-gate-hooks.md` | `8ae1ce68ae95ae1fa5dbcb9aff48d89cb9d094e91768923191e7b4446491ba21` |
| `gsd-core/workflows/execute-phase/steps/worktree-base-check.md` | `3df47249c0c69982ed4b9328b3ebff3e90a9eb17c25fe5868162f35c9a9d8dbe` |
| `gsd-core/workflows/execute-phase/steps/worktree-recovery-policy.md` | `3f0c9512794610551b155f1ca6b30b8a897082595cbc23e400196a32217dfac6` |
| `gsd-core/workflows/execute-plan.md` | `45c5d0827bf4d1eebaed1aef22855bf9dbfc70214db37b7c618c8be3286e03e4` |
| `gsd-core/workflows/graduation.md` | `1c27cbf84fe78e9059b455a55b8f15776e10b3598e8e9fdb6fe20afd47d62028` |
| `gsd-core/workflows/list-phase-assumptions.md` | `a02cb23ed26e50479be2a47a381dde3c1aa9fa29649c4f9e976ae1160b5d1431` |
| `gsd-core/workflows/mvp-phase.md` | `6d930aa543f2246a52add3e61f03550af5671b407a391d1029875408eb751baa` |
| `gsd-core/workflows/new-milestone.md` | `1accffe90cded66438d4c66f32dfc13e6bc6ec593259fd1ef44c35ad39ac9b29` |
| `gsd-core/workflows/new-milestone/steps/project-md-milestone-write.md` | `7fbacae20957818a907edffb07f7552de2a9a023add2463f237a9173e3db4414` |
| `gsd-core/workflows/new-milestone/steps/reset-phase-safety.md` | `04ab9ceef0394cc6b7e24885c8555a2dd9062d949c348872bb260a4ea4cf1101` |
| `gsd-core/workflows/new-project.md` | `64889d2e8790c037404c07a00bd67a7ee193d0de45110ce254b537f1a52a1650` |
| `gsd-core/workflows/new-project/detail/elaboration.md` | `31d2072b17423737395afcba4794d79f2077b52f2b8917470ee57b5cd53bd25f` |
| `gsd-core/workflows/new-project/steps/auto-mode-config.md` | `5ce1ebbb86ca122355423c7a367da4ee020dbd32e48301814b2208b377169ba8` |
| `gsd-core/workflows/new-project/steps/auto-mode-detection.md` | `55a6deec1f4e30433e27d976db5dca04c7d5e771c6a960a73148f1f86db1b862` |
| `gsd-core/workflows/new-project/steps/codebase-map-offer.md` | `21b0e14926c29422891eb996c69d81d9bfa28291e6f5b3a59cbf991e25b74442` |
| `gsd-core/workflows/plan-phase.md.txt` | `9bced5bd579451b8c5fe954458c41c7e3fb4c82e447638711c0754f9e4353375` |
| `gsd-core/workflows/plan-phase/detail/elaboration.md` | `c60d696424820c6a25ba8da57d8148912147a918d3b71293fa900733dca174ee` |
| `gsd-core/workflows/plan-phase/steps/adr-ingest-express-path.md` | `b188047653fdb7ceccbbd110a1cb4406c2f899b29d12f0effc2e61b062be0493` |
| `gsd-core/workflows/plan-phase/steps/auto-advance-check.md` | `54a7c8e641617da91877553e37a337120027e4b66675ef948d5d610b30f0a998` |
| `gsd-core/workflows/plan-phase/steps/chunked-planning-mode.md` | `be8f66bf0a849efb3913622b199e2e7439cef9cc7903a0b2afcc66c81bf9016f` |
| `gsd-core/workflows/plan-phase/steps/closed-phase-gate.md` | `3cbe49ebeb202bfa596977264cffb912930d0073fd684b8a66c329a4318c5009` |
| `gsd-core/workflows/plan-phase/steps/plan-pre-dispatch.md` | `dd0f109e99fd17c8c6d09421ccc0119483069516cb8af9fa4b3d8e8b1f202fdc` |
| `gsd-core/workflows/plan-phase/steps/prd-express-gate.md` | `110a18f8d4f5a9041e9732dee674a6f6c961e96f5151d74d23e8f0dcefb7d23f` |
| `gsd-core/workflows/plan-phase/steps/prd-express-path.md` | `9b08c5995db64a3160a54c688e1f8eb1b594d648023ae8ef80741012e92afa92` |
| `gsd-core/workflows/plan-phase/steps/research-only-early-exit.md` | `0a8e2fef954af151f6a49492d5e0bae9cd619bb41e9593c93eaa4383fa346873` |
| `gsd-core/workflows/plan-phase/steps/research-only-modifiers.md` | `eff31aab435712600f536cedbe74bd565b5c590909bb9bd97697d27ce9a46817` |
| `gsd-core/workflows/plan-phase/steps/reviews-prerequisite.md` | `d0d084ad6a1fea566643a476c3dc6e46d85c49075b4a10cf991553c9ee539f02` |
| `gsd-core/workflows/plan-phase/steps/stall-detection-helpers.md` | `fe6a5860dbede1e3e8dbe5cd71015194575d7a0b03cc7d2810e87b16cf0f3a32` |
| `gsd-core/workflows/plan-phase/steps/windows-troubleshooting.md` | `49f58c3f75be3eb5e607b572fd28b1969faa0b47e837c3d9255df36ffbafe80b` |
| `gsd-core/workflows/plan-review-convergence.md` | `cfb9bf3d97f3cc363b554fdb844ee628581ebc66ca024b204b1257df8a6641a2` |
| `gsd-core/workflows/ship.md` | `ecc31e61707354f9011f28a80457b798ee96a0973e73307226b24faf96fa11cb` |
| `gsd-core/workflows/spec-phase.md` | `cd6f348f7d5e1648fac0051e83bc682ab3920258ab570f6198c2c025eaa38447` |
| `gsd-core/workflows/transition.md` | `e6aa3cf08f4050cc75dbd68173f405f2cc891eb4ab364610246b80c7a4b8dbe6` |
| `gsd-core/workflows/transition/steps/workstream-collision-check.md` | `ddf53acd9512bd2b6caab2c45bff4da585f8a2976bba3d4fe7e6092265e7824c` |
| `gsd-core/workflows/ultraplan-phase.md` | `4cef088f0011a6eaee197f6ad3178b80e08dc638e0024d1e0ef77f7fc7b2cc14` |
| `gsd-core/workflows/validate-phase.md` | `83750c4c5094d3dec29113d345c00c40d3edc9bfcf2213b4c45abbdb6b60699d` |
| `gsd-core/workflows/verify-work.md` | `4562fe9d5ffaea9461708e9aab919ecb38f103ab58b22877b5525b482bcd680b` |
| `gsd-core/workflows/verify-work/detail/elaboration.md` | `084b6572e40eeac06aa955be1c35fdc5e134d1e6947ba9ba7ae045663bb66e8d` |
| `gsd-core/workflows/verify-work/steps/automated-ui-verification.md` | `6a2313603645606042261bbfc2af597eebb79ae6c638c10978e806e0e5921045` |
| `gsd-core/workflows/verify-work/steps/mvp-uat-framing.md` | `55a1ab07d3f98ce2e9ac8a6f1782b7924e76b35eeea1e4bf938faa02ce0ed7b7` |
| `src/runtime-artifact-conversion.cts` | `045ac0ac9edee1279a4d97bd30afabc807610a20ce919dec3355b7461baf099a` |
| `tests/cursor-conversion.test.cjs` | `c787bcff4ff452f17459caed63706a11ecc3d8cbc2eb728d20dfcdc448da0e6b` |
| `tests/runtime-converters.test.cjs` | `f0885eae763b7ac146567474844c075ace323772e07d7d3847b479b3c682800d` |
<!-- r42 workflows end -->

## `commands.json`: the 72 commands (r43)

The roster of upstream's commands: for each file of `commands/gsd/` (sorted by stem), its `name` (the stem), its
`description` and its `argument_hint` (`argument-hint`, or null), read from the first YAML block of the file at the tag
`v1.24.0` (a quoted value loses its quotes). It is a snapshot, not a copy: `gsd/core/src/prompts/roster.rs` is checked
against it (`gsd/core/tests/roster.rs`), and so is the README's Commands table.

| File | sha256 |
|---|---|
| `commands.json` | `b043c859c717d0ec458c36006289fe20da5488762794b72ffecacfade58c30c4` |

## `src/smart-entry.cts`, `src/runtime-slash.cts` and `tests/smart-entry.unit.test.cjs`: the router (r43)

`/gsd:next`'s state-aware classifier and the slash-name formatter it uses, and the classifier's own unit tests, copied
unchanged by `git -C <gsd-core> show v1.24.0:<path>`. `gsd/core/src/commands/smart_entry.rs` ports `classify`,
`isComplete`, `isIdleStranded`, `actionsFor`, `phaseSummary`, `buildSummary`, `progressLine` and `SITUATIONS`, and
`formatGsdSlash`, over signals read from the graph a command receives; `smart_entry/tests.rs` ports the unit cases that
call them on a signals object (or on a fixture whose STATE.md and ROADMAP.md reduce to one) and names the cases it
leaves out. All three are MIT, Copyright (c) 2026 Open GSD (`gsd/core/LICENSE-GSD`).

| File | sha256 |
|---|---|
| `src/smart-entry.cts` | `d5ba79c8247eb9560379f8821a54be8c7ab795e0b3522393d47afe9a808e8031` |
| `src/runtime-slash.cts` | `8cdd4a7e717ce3cb476a33559e46bfd5699ff35e780c166ca240ef8ed741d992` |
| `tests/smart-entry.unit.test.cjs` | `18edabf59333c674aca19ec6c4aae1c82e4b1fcce1c50d873bb61d0d9e1f3db3` |

## `src/decision-coverage-support.cts` and its three users: decision coverage

The matcher that decides whether a plan cites a context decision (`decisionMentioned`), and the three gates that read
it: the plan gate (`src/gate-decision-coverage-plan.cts`), the verify gate (`src/gate-decision-coverage-verify.cts`)
and the post-planning gap report (`src/gap-checker.cts`), copied unchanged by `git -C <gsd-core> show v1.24.0:<path>`.
SpecForge ports them in `gsd/core/src/passes/`: `gsd/E310` in `cross_plan.rs`, `gsd/W317` and `gsd/E312`'s exemption
in `scope.rs`, and `gsd/W506` in `decision_coverage.rs`. SpecForge ports the id match (`\b<id>\b`) and not the soft
phrase (the first six normalised words of the decision's text found in the plan's text, `softPhrase` and
`SOFT_PHRASE_MIN_WORDS`): a paraphrase is no citation, a divergence ADR 0371 names. All four are
MIT, Copyright (c) 2026 Open GSD (`gsd/core/LICENSE-GSD`).

| File | sha256 |
|---|---|
| `src/decision-coverage-support.cts` | `24ff766073aedd255cb99a6ccb0b06ff5701816d1e57da723d10309ce0f3ea82` |
| `src/gate-decision-coverage-plan.cts` | `e5c29567782a96ab3d15460e792c31e9def907714d759d41ec27209ce31910a1` |
| `src/gate-decision-coverage-verify.cts` | `21e87cadbc147812b22634ef729b34e6fbe1cfbb0596d5e6f10d3df93e5b25a5` |
| `src/gap-checker.cts` | `d71430bff8afd9f27fe35bdf105629829a4c845b19cd015b344d07ce5dbe97d6` |

## r43 T1: next, progress and manager

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-next`, `/gsd-progress` and `/gsd-manager`.

| File | sha256 |
|---|---|
| `commands/gsd/manager.md` | `0167d2be08cd54f2adc1ada94df50d8515f33771ca7dea3f4dd1daa1e42b3ea5` |
| `commands/gsd/next.md` | `784d99db8f903ff0d67582711300ef1421d6f8b9518e536260325ee46c3bf952` |
| `commands/gsd/progress.md` | `0bd26bb1608c9d17e3e471f6e9ca4e144900eff14613414321729a49d6828fad` |
| `gsd-core/workflows/analyze-dependencies.md` | `8cd8be38bca51baf8dfd7a449c8b77e3ba40519d916a610436d5b4fd7b7a7435` |
| `gsd-core/workflows/do.md` | `cb4bca24fe8b1d3c342e88f10f4794e5b693b453d70326484d5feb0c1e521a0d` |
| `gsd-core/workflows/manager.md` | `88a0223904f1686db4697c131b0e472c4033e0871841dea16cbd5faaceb5a6d5` |
| `gsd-core/workflows/next.md` | `ec4bafb8e3ccf645ed90a3d0d26ca7983cd027f28d971f7f216e396a9e34a018` |
| `gsd-core/workflows/progress.md` | `c0f67c9b19bcff51225ab7f17d3ca50a814771afc699c61ca8bc9676ba66baac` |
| `gsd-core/workflows/progress/steps/forensic-audit.md` | `05284a8dec706f3cbc0d055fd200922a8c933fc66fb2a909cc11185aeb147ce3` |
| `gsd-core/workflows/progress/steps/mvp-display.md` | `5a8cfbca688a9021e05a8c011a4427c59f50ca151332063b7bb43d62f1a25f7c` |
| `gsd-core/workflows/smart-entry.md` | `05637acee2d4249d45631b0c1383587ada3df612bc604cb520b4dbee302598b4` |

## r43 T2: quick, quick-batch and fast

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-quick`, `/gsd-quick-batch` and `/gsd-fast`.

| File | sha256 |
|---|---|
| `commands/gsd/fast.md` | `9d26279e3e038f83a7df29b6a2b65c2f55dfc86cef7249756dcb02b805b50c21` |
| `commands/gsd/quick-batch.md` | `502642bf0a71944f779211d9204f49fecfd9ae6f5a41066bac6cc8c4b9d1bc27` |
| `commands/gsd/quick.md` | `707a8e4aad5e18bbf60bbbd917ad64cae424471c5c2dfce2c9b9261bc3f4ce43` |
| `gsd-core/workflows/fast.md` | `efcd6d5e6e8d52f2887b666c84e91a54eb4a373f7822048ae9ae35330b03a4e4` |
| `gsd-core/workflows/quick-batch.md` | `256900681723d77dc329866be629b8f007ab2d5e55a0669509dddb1a8223c3f4` |
| `gsd-core/workflows/quick-batch/steps/batch-init.md` | `ae78b383ccf94c96a8c3e0f11fa4c7a6ab0f181becd98520c8818f2c02588f02` |
| `gsd-core/workflows/quick-batch/steps/completion.md` | `baefbd66fda578bf61479e7b12cdae2f7fa704e68aafc1a99bd20be5a990dd67` |
| `gsd-core/workflows/quick-batch/steps/merge-wave.md` | `6daba3c35fa3ad7189a3b17420ec635e2d39d58a6bcd2405850274dca2084665` |
| `gsd-core/workflows/quick-batch/steps/plan-checker-loop.md` | `5dd0c0b8f2e1eef85c2997b6726f483d45400880f25c5021cf0d6bfaf16bb62c` |
| `gsd-core/workflows/quick-batch/steps/planner-wave.md` | `d985460359821d90a193f2613eb9060ff8e1e6fef008c2b9fa3257c017088678` |
| `gsd-core/workflows/quick-batch/steps/research-phase.md` | `c9ebeb0e6c19c30417a0f06fdbde6e374e94e0e3faeeb6ec98d9a4df89967b0b` |
| `gsd-core/workflows/quick-batch/steps/resume-mode.md` | `2e0993f30697c8f01277d7a8b05e59a159335d40916b0df2e400586fd99312aa` |
| `gsd-core/workflows/quick-batch/steps/verification-wave.md` | `dfa2ba337fa28b781315e9a5ea9f85f3397b760634d70aff1e596c829e3017bd` |
| `gsd-core/workflows/quick-batch/steps/worktree-dispatch.md` | `f7466b9346f8e441ebf774e5527ef0b75f57136546fe7a4abe01626c106737f0` |
| `gsd-core/workflows/quick.md` | `7d7974794b062b03ddb36dd439d6e3c824784243244df0ba67520da9a821fc73` |
| `gsd-core/workflows/quick/steps/discussion-phase.md` | `ff7a0c851f0b4a3c5ceb26d0aa125897e9a572522c9761a0962279ef46744d7f` |
| `gsd-core/workflows/quick/steps/plan-checker-loop.md` | `9e98b463c3214509a72d5604dddcab19505f4389ef6980f33287c9b7f9279f99` |
| `gsd-core/workflows/quick/steps/quick-verification.md` | `84cd6b07a1378f3d27a1d5dc2a168c8260339d2062e433b6a4dd5e48906f6f04` |
| `gsd-core/workflows/quick/steps/research-phase.md` | `9dbacbf97906704f30b3cedba24a2bd655d189e05274e870ba1c60ab4459dc80` |
| `gsd-core/workflows/quick/steps/worktree-pre-dispatch-commit.md` | `e2387a582bb3f74d4622cbcf31b65eb7e78630c6c1f770c070021d4131115e2f` |

## r43 T3: autonomous

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-autonomous`.

| File | sha256 |
|---|---|
| `commands/gsd/autonomous.md` | `ca5994901b271b6760c96580153a028bc43ee3cdd6740727a65c7d2eb8310083` |
| `gsd-core/references/autonomous-smart-discuss.md` | `1a6dead15d0ddaf19a8b089ebeb5408d305a1dda77060ed0a672e42eafbb38dc` |
| `gsd-core/references/autonomous-ui-design-contract.md` | `be49254b96992c7ef72c34ccc9c85cd6e65fac5773065ec28259638843c174a3` |
| `gsd-core/workflows/autonomous.md` | `57b2d82051b9e90daa79cebf9879d0da806be7a933e96c636140341dfb9b9c86` |
| `gsd-core/workflows/autonomous/steps/converge-banner.md` | `623a3dc7f4ee79b03550dd6c7e5ee6e2e2d53322465e030dff31fd3304cf119d` |
| `gsd-core/workflows/autonomous/steps/converge-dispatch-bg.md` | `a9e80df7f1629639890d87b6227ddeacf2dd7973adb10cce471e2e009ed68691` |
| `gsd-core/workflows/autonomous/steps/converge-dispatch-inline.md` | `9c28a7ff77bdd61ba17fcbf951c69d376a6679018e02e01345ab9502c7dabc4e` |
| `gsd-core/workflows/autonomous/steps/converge-fail-fast.md` | `724b870339135c19f53b9a8e32e552c8659755ebfb9c2631f2e71162b0670908` |
| `gsd-core/workflows/autonomous/steps/converge-loop.md` | `2e7236809b8323b00432aed14c6efc2eb4be0f418cd81f309e0fcef9d8d42cfc` |
| `gsd-core/workflows/autonomous/templates/minimal-context.md` | `5b5a283dbfca92f4f36859f869bfa103442baa107eaa9198f6d42fcb6a5cf891` |

## r43 T4: pause-work and resume-work

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-pause-work` and `/gsd-resume-work`.

| File | sha256 |
|---|---|
| `commands/gsd/pause-work.md` | `8925fea893c4de182079ac2aabc3ad894be685a346e6ccbfa840fdbe922b37bc` |
| `commands/gsd/resume-work.md` | `67a729ea4e2bb0f7a82560bfbdb8d97dc6cc1c17457ed64b5bd8dd8ac837e597` |
| `gsd-core/references/continuation-format.md` | `ce73e57d053ab8a7949ebeadbf5d0d56563603375e23c9d59a7787746fa0e3f4` |
| `gsd-core/workflows/pause-work.md` | `b971a2f72e2263cfd52bb825359b634cf65b0166421e712bfffeee14bf6a58a0` |
| `gsd-core/workflows/resume-project.md` | `2231f34145d63c5b506a4a0489ae42684fe97b65e6f046281f279471d9e52b0b` |
| `gsd-core/workflows/session-report.md` | `89517979ea23f46ea351592ac3d29075eafbbba9e1b0511ede7470129aa93f6c` |

## r43 T5: review and review-backlog

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-review` and `/gsd-review-backlog`. `reviewer-instances.md` is kept as `.md.txt`: its link to an ADR leaves the tree.

| File | sha256 |
|---|---|
| `commands/gsd/review-backlog.md` | `08d7f8cc8f15a3d80a4f0ec79b026285045387e9c43d064dedb32334fcb429c4` |
| `commands/gsd/review.md` | `6d13fb69f8f9afb299de44b3d2d60f20b31dde59413dfa7b793a2371ed61a16c` |
| `gsd-core/references/reviewer-instances.md.txt` | `ae52636dbb6c3319488921c9227ec6c60e7418038846d9413d8711e071c2ad9f` |
| `gsd-core/workflows/review.md` | `eba23a135ab1698410530280c5247ebf1bd50beb58e8acf9812b01862b6d3500` |
| `gsd-core/workflows/review/steps/reviewer-instances-note-1.md` | `8e99eab70c786614de4cee08bea6ab3522361dcacb11a54cf3561caee52b524f` |
| `gsd-core/workflows/review/steps/reviewer-instances-note-2.md` | `25672f5511d739d9a7396f85313b899b9e9de53c43797bfae4d3f017424f1cbc` |

## r43 T6: settings and config

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-settings` and `/gsd-config`. `planning-config.md` is kept as `.md.txt`: its link to a doc leaves the tree.

| File | sha256 |
|---|---|
| `commands/gsd/config.md` | `cbb67008f8701f4611d1452f4e9be4ad7427bf21ccd09b101a0ed6679a642cec` |
| `commands/gsd/settings.md` | `ad4cd4b4a5a3bab5f5fe2df1db1932d7629a0445fe42e1fbf571c135f79597f1` |
| `gsd-core/references/planning-config.md.txt` | `914049ac1a91e09afa9cc9b6b9ca350babc5dfb28d3736e4a4c4a2b44ffed2d9` |
| `gsd-core/workflows/settings-advanced.md` | `52fa17f3f3fcf022cd5e2fd8dd60055554b3195c265dc5f075c0495cd1621d4e` |
| `gsd-core/workflows/settings-integrations.md` | `27cd8632a0db79d7af19794376f528083478c383c496e2d5f5cbf4039d7680c2` |
| `gsd-core/workflows/settings.md` | `cb54b9e236efb24487d23691de03342a821d0680129694854e0528b89127e335` |

## r43 T7: undo and pr-branch

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-undo` and `/gsd-pr-branch`.

| File | sha256 |
|---|---|
| `commands/gsd/pr-branch.md` | `b7eccd9e24f97f3612ce93f2199edab58133d0706b27745fbb442d0eb37ee2c4` |
| `commands/gsd/undo.md` | `d0fbc584d2d21ad565d4d4be4ede33feff5d631324927e9abecf64dd8cae5b73` |
| `gsd-core/workflows/pr-branch.md` | `f0f433de205b2d7ab19e7595e5b65159d58721af8359d11955b506c2fde5171f` |
| `gsd-core/workflows/undo.md` | `0812391ee95fb221d360dd22c7b97721200be536dc5b8c6a9c4740970be7ac73` |

## r43 T8: milestone-summary and extract-learnings

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-milestone-summary` and `/gsd-extract-learnings`.

| File | sha256 |
|---|---|
| `commands/gsd/extract-learnings.md` | `16e09bc1cee90e60c0cae14e273c1ed1e569b66f10f81d4c72cdbbfd01bbfb94` |
| `commands/gsd/milestone-summary.md` | `fba399feac745d5978e52eed29a3b636670e1f4a978668395bf99d482dd753aa` |
| `gsd-core/workflows/extract-learnings.md` | `2f3017d968bbe8566819313cfcb24e2eee075669d7d54ad77dbafbb8be0996ee` |
| `gsd-core/workflows/milestone-summary.md` | `a8605a8678fe770e40afaeb97ecc62234800b13612c0d53e930048f6d8cc23a2` |

## r43 T9: ingest-docs and onboard

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-ingest-docs` and `/gsd-onboard`.

| File | sha256 |
|---|---|
| `commands/gsd/ingest-docs.md` | `b5fc2db95efedc11d550ba1ee3cbb34e62b2a56787285f59faca0bf8edfc92cc` |
| `commands/gsd/onboard.md` | `97eebe6830989d96f71eb48be3aa2b588a6d17efa70826dea1e73d3247beac29` |
| `gsd-core/workflows/ingest-docs.md` | `2a88afec315cab39d1bf278892bdbf1cafa53f5f92c6a705a9cac8f4aeeaf72d` |
| `gsd-core/workflows/onboard.md` | `92cf86bfef2d2ec5b8c46ca44f9c5523cfe89b0eba798637d9457502fb66ede9` |

## r43 T10: workspace and update

Vendored byte for byte from gsd-core v1.24.0: the three workspace workflows and `/gsd-workspace` are ported; `commands/gsd/update.md` is vendored for the slash metadata only (the update text is ours, D-r43-16).

| File | sha256 |
|---|---|
| `commands/gsd/update.md` | `e584d54959291e2246943949b2c679b94a758d71943a163dd782a2bbca4be68d` |
| `commands/gsd/workspace.md` | `cc8cd6dad484ae91feb48457aef4e3a96b76874897cb32eb9b8c784100aec05e` |
| `gsd-core/workflows/list-workspaces.md` | `da446be2980632cc3b765f430a41cfbe00a8bbfcedc7656c0cf82646178680ba` |
| `gsd-core/workflows/new-workspace.md` | `55ccc4ee96b522eea2932d8ee977cd9617e32127650f77820e6c9e7fdd206e54` |
| `gsd-core/workflows/remove-workspace.md` | `d9cc19a118a68c81d436a698d9f803fed4152b439afc7c2aa27024d4db7da109` |

## r43 T11: the six namespace routers

Vendored byte for byte from gsd-core v1.24.0 for `/gsd-ns-context`, `/gsd-ns-ideate`, `/gsd-ns-manage`, `/gsd-ns-project`, `/gsd-ns-review` and `/gsd-ns-workflow`.

| File | sha256 |
|---|---|
| `commands/gsd/ns-context.md` | `9671e855bdb8339a40f6ab73735254977470072d1eb4080154b55568913ef78f` |
| `commands/gsd/ns-ideate.md` | `53a446e2c39be49c863f7c9253fd4328201ce68e2becd24db95a18f79db5f3d5` |
| `commands/gsd/ns-manage.md` | `83dd7c64de6618bd1f7ba6c43877a9eda0e4ffaade47e9455cd3757239d724dc` |
| `commands/gsd/ns-project.md` | `2965014b60f6951e8b10526dd16c2dfa7e1e737c414384efff6f5bb495fa718f` |
| `commands/gsd/ns-review.md` | `5af65e411b1cc5baa6a2fbf3cfdf9452f671c11a72c21d5b88e89ee78dfbcfd5` |
| `commands/gsd/ns-workflow.md` | `9492a9cdcb4ea148f598688a252b45ee9b695e83b997bfe56834d701ec369c2d` |

## r44 T1: the read, write and secret-read guards

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the three guard scripts, the filename classifier the secret guard requires, their test suites (read by `gsd/core/src/hooks/{guards,secrets}/tests.rs` for the accounting of every case), and the inventory manifest the hook roster is compared with. The secret guard has three more suites at v1.24.0: `gsd-secret-read-guard-regex-escape.test.cjs` (#6244) and `gsd-secret-read-guard-search-operands.test.cjs` (#6247), which spawn the guard, and `secret-read-exemptions.test.cjs`, which tests `hooks/lib/secret-read-exemptions.js` in process and never spawns it, so it has no recording (the key is declared and inert here: ACCEPTANCE's `[secret-read-exempt-inert]`). `tests/fixtures/ansi-c-decode-oracle.json` is upstream's oracle for the `$'…'` decoders, 1200 words measured on bash 5.2.21 and zsh 5.9. `hook-cases/` holds the calls the three guard suites make, recorded by `gsd/parity/record-hook-cases.cjs` on a `git archive` of the tag under node v24.21.0 (2026-12-03).

| File | sha256 |
|---|---|
| `hooks/gsd-read-guard.js` | `87dcd4118921ed7de1a9db420f558fa86e713178fc242e83f5898c1ab0564d14` |
| `hooks/gsd-write-guard.js` | `1ec4bb014724ee3e7c636658decb96ec2e271867e1356e38e4a6b87fc8cddbae` |
| `hooks/gsd-secret-read-guard.js` | `55bf724a9d099702c4a4f42202e9e15d8727a1b1535fa43178de0c025515600c` |
| `hooks/lib/filename-classification.js` | `f2732c99dc635517f163246f838a59653ff4d8e90e5882b4d924d90b24578721` |
| `tests/read-guard.test.cjs` | `1200523c46e2362f9f81bec83363a3e6e15b2b3bc012b24083d5e016dae2fcd4` |
| `tests/gsd-write-guard.test.cjs` | `ef0fdad73c46f533a53a76bbcf44ea413c818aad0d5cf975048205680935870d` |
| `tests/gsd-write-guard.property.test.cjs` | `be3f162aacfd6cf26e8a36d73b17fff4bbba925d1154b1851aa6850fa130dcab` |
| `tests/gsd-secret-read-guard.test.cjs` | `1e3869cfdaaa0ef76501619324b95280c56c4908a62c1853761a72c73d765c40` |
| `tests/gsd-secret-read-guard-regex-escape.test.cjs` | `5e7e56324c7c955e9536f0e6de2941062654ce958b25efec6cbc9ef237cdf4bb` |
| `tests/gsd-secret-read-guard-search-operands.test.cjs` | `9d27f3436b02a626850c2b0b57b9225394886b82d75bee4c20aebacdeb992ee3` |
| `tests/secret-read-exemptions.test.cjs` | `cfa370ed42311403b928a0dd76effd5b6a4f93e106ceb8c6ba1551a735e72318` |
| `tests/fixtures/ansi-c-decode-oracle.json` | `40dbd59de0146ee916876e81f05700ded496c9ff478071ab7133b75f4796eb16` |
| `INVENTORY-MANIFEST.json` (taken from `docs/INVENTORY-MANIFEST.json`) | `00e912475fbac8bad339efebd61c8a5647daf2e4fa23a74483e0094727ed3627` |
| `hook-cases/gsd-secret-read-guard.json` (recorded by `gsd/parity/record-hook-cases.cjs` with `REC_KEEP=2000` under node v24.21.0 from `tests/gsd-secret-read-guard.test.cjs`, not upstream bytes) | `a1834adf41ffb88e9edc4bc8de5511490e429b78c298a4e51f78d0b203777234` |
| `hook-cases/gsd-secret-read-guard-regex-escape.json` (recorded by `gsd/parity/record-hook-cases.cjs` with `REC_KEEP=2000` under node v24.21.0 from `tests/gsd-secret-read-guard-regex-escape.test.cjs`, not upstream bytes) | `02ae06a3ba83ac7b227b8974ace34a7ee15af575daf1557d4ebafa4e465deb25` |
| `hook-cases/gsd-secret-read-guard-search-operands.json` (recorded by `gsd/parity/record-hook-cases.cjs` with `REC_KEEP=2000` under node v24.21.0 from `tests/gsd-secret-read-guard-search-operands.test.cjs`, not upstream bytes) | `025793c7ed6f4ec03326d722e15e1588de24894191fe0623d55bb158724d1b66` |

## r44 T2: the injection scanner and the prompt guard

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the two hook scripts and their shared pattern list, and the five suites that test them (read by `gsd/core/src/hooks/injection/tests.rs`; `prompt-injection-scan.security.test.cjs` and `injection-blocking-config.test.cjs` call no hook and are skipped case by case). `hook-cases/` holds the calls the suites make to a hook script and the answers upstream gave, recorded by `gsd/parity/record-hook-cases.cjs` with `REC_KEEP=100000 REC_INPUT_MAX=100000`. The three recordings are v1.24.0's, recorded in phase 22 (G11) under node v24.21.0 on a `git archive` extract of the tag: upstream's answers are v1.18.0's call for call, and the files differ from the v1.18.0 recordings only in the names of the temporary directories the suites create.

| File | sha256 |
|---|---|
| `hooks/gsd-read-injection-scanner.js` | `3940573b66d04d5610f458a259797daa1821b19617300731d5d3f56a6b680acf` |
| `hooks/gsd-prompt-guard.js` | `f7a5da2130d76cec3d08eb30156f17721ac954e90d18685b620abbf2ab701cab` |
| `hooks/lib/injection-patterns.js` | `f99dc1db23291adf7e3f46f9fb20ad475d7747e8293b2322d1e2d0c94ef1dd70` |
| `tests/read-injection-scanner.security.test.cjs` | `b7b031a09db008425eac90fac59f7f438e1533f8fec78586c8c3d623bcd9c53e` |
| `tests/read-injection-scanner.property.test.cjs` | `eefb42758f39ca42d607ae5445a1a853bc4802f91198bebbbea66710dc22d063` |
| `tests/injection-patterns-parity.security.test.cjs` | `0e6665ecd027b0af65ad97abe72a32f6eb589d0fa9c35a543a885e6f3b5e8d51` |
| `tests/prompt-injection-scan.security.test.cjs` | `ea5d41a667f67a4f29b8995e34beca2c327d3410a87a5aff482a06b0d6090256` |
| `tests/injection-blocking-config.test.cjs` | `8a4b6136de66b43419e401dd13a9549179073d2ba3e0d8b5924da8f329b151b4` |
| `hook-cases/read-injection-scanner.security.json` (recorded from v1.24.0 by `gsd/parity/record-hook-cases.cjs` with `REC_KEEP=100000 REC_INPUT_MAX=100000` under node v24.21.0 from `tests/read-injection-scanner.security.test.cjs` in phase 22, not upstream bytes) | `1dfcdd9fdd158cdaf2d066bd069eb3a6b6f7b8bf812d2644ee0958bfc0a6a2e1` |
| `hook-cases/read-injection-scanner.property.json` (recorded from v1.24.0 by `gsd/parity/record-hook-cases.cjs` with `REC_KEEP=100000 REC_INPUT_MAX=100000` under node v24.21.0 from `tests/read-injection-scanner.property.test.cjs` in phase 22, not upstream bytes) | `e7084608eea38bee907e00e81532fcee0955a907a70fde5222493892f5cd6080` |
| `hook-cases/injection-patterns-parity.security.json` (recorded from v1.24.0 by `gsd/parity/record-hook-cases.cjs` with `REC_KEEP=100000 REC_INPUT_MAX=100000` under node v24.21.0 from `tests/injection-patterns-parity.security.test.cjs` in phase 22, not upstream bytes) | `9b85d0df74e20b37d8758efe4a2fc11b010cb9927879a5c9a2f5a479642a1170` |

## r44 T3: the agent isolation and worktree path guards

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the two hook scripts, the reason codes the isolation guard requires, and their suites (read by `gsd/core/src/hooks/isolation/tests.rs`). `worktree-safety.test.cjs` is vendored whole (389 cases); only its `bug #260: gsd-worktree-path-guard.js` and `#1342` blocks are in scope, and every other top-level block is one skipped prefix.

| File | sha256 |
|---|---|
| `hooks/gsd-agent-isolation-guard.js` | `fe36b50683880587dc78e566d1836dd4b099e8c20fcec1826cf8c769fe4745cc` |
| `hooks/gsd-worktree-path-guard.js` | `84cde12250bce571e03aad139019b87ec79d0566d4f06d97fb9295a160a2a1b9` |
| `hooks/lib/isolation-deny-reason.js` | `9eae1cd0938cedca636343ead082676fad871f7800736624112f41fa45d76eb2` |
| `tests/gsd-agent-isolation-guard.test.cjs` | `1d75fd922c2c913103562543ee9865b634682234bbd47e8c86080bbc6ec946f4` |
| `tests/worktree-safety.test.cjs` | `c767c90b0a91d6d5e73bae40e893e54e3919a25a4ce7ca1449fed75c549945d0` |

## r44 T4: the workflow marker and guard

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the guard hook and its two suites (read by `gsd/core/src/hooks/workflow/tests.rs`). The hook's `git add -f` block uses `lib/git-cmd.js`'s `skipToSubcommand` (vendored here, K20c T15; ported in `workflow.rs`); its other requires (`git-probe.js`, `hook-exit.js`) belong to the node hook's process and are not vendored.

| File | sha256 |
|---|---|
| `hooks/gsd-workflow-guard.js` | `baca3097697e9c13fd935fb0f667eda6c0315f043a815c3cde3afd099558b0fe` |
| `hooks/lib/git-cmd.js` | `ca2ee1384e50ba26d8e5c7969383c8faeac4e6e1b5053ae5591806707cce004e` |
| `tests/workflow-guard.test.cjs` | `069e9baf3f610f353d2edd322f02ea214403b1eabb058e16d1e30c64afe68e9b` |
| `tests/workflow-guard-registration.test.cjs` | `256e8ac2fb230ca75ee6186204bcffb04d003a27f62d88c9120be44b6c877458` |

## r44 T5: the context monitor

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the hook and its two suites (read by `gsd/core/src/hooks/context/tests.rs`). `perf-317-context-monitor-fs.test.cjs` is vendored whole (the home of every monitor case); its fs-hardening, #1974, #4905 and event-name blocks are skipped by prefix.

| File | sha256 |
|---|---|
| `hooks/gsd-context-monitor.js` | `4337b75692391498fd00c0bf6ec5ed9619b5402d435c1e66a4ef47c50cc72cf8` |
| `tests/context-monitor-host-contract.test.cjs` | `db73d436d66f6d01383e56288fdd2ed32a1bbd318aeabef21f76d14fd2ce1f05` |
| `tests/perf-317-context-monitor-fs.test.cjs` | `842e95844a05f8cfcbcb31bc37af5b9cda92d659d629fe82d70a93e4a900cef1` |

## r44 T6: the statusline

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the hook and its three suites (read by `gsd/core/src/hooks/statusline/tests.rs`). `gsd-statusline.test.cjs` is vendored whole; its STATE.md reading, git, todo, update-banner, environment and other-runtime blocks are skipped by prefix with their reasons, and `gsd-statusline-git.property.test.cjs` is wholly skipped (git).

| File | sha256 |
|---|---|
| `hooks/gsd-statusline.js` | `96015e1155abf8f7a3228b0268ff7c105cf4446472c43917beeac959d51681e2` |
| `tests/gsd-statusline.test.cjs` | `897d509ed5e6f5fda4602d80fa8039ee0b230dcdc8e84b6b4a8d5225e390d3a8` |
| `tests/gsd-statusline-state.property.test.cjs` | `53b9ab7bb6b293de821b75d4488c9c31c530efeaeda6840c4e80b80d6dee43e6` |
| `tests/gsd-statusline-git.property.test.cjs` | `51b79c73a60510cc905027f56d1d8407462eed110a5b1d50e0ad966920f64c54` |

## r44 T7: validate-commit, phase-boundary, session-state

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the three opt-in community scripts and the three suites that spawn them: the two suites of the commit validator and `tests/hooks-opt-in.test.cjs` (80 cases, about 60 of them validate-commit verdicts; read by `gsd/core/src/hooks/community/tests.rs` and `tests/opt_in.rs`, every case ported or skipped with a reason). Upstream's own test file for phase-boundary and session-state is that same `hooks-opt-in` suite; the module's own cases follow it. The validator's `lib/git-cmd.js` is vendored under r44 T4 and not read here: the host classifies the command (`pre_commit`) and hands the hook the message.

| File | sha256 |
|---|---|
| `hooks/gsd-validate-commit.sh` | `75ab1d087f17f7e57cf7cf7e8a54ebe2b11503868ae6aaa1b5c6aacbfa24c55b` |
| `hooks/gsd-phase-boundary.sh` | `ff5a1f242b31f689dc8c856d508b5a9bc4a9c4713c096745f429aa7bab22237d` |
| `hooks/gsd-session-state.sh` | `e7c8f2a8a973e95463804234c87c563bb86678209f5275494fcbe3095f4033cb` |
| `tests/gsd-validate-commit-crash-policy.test.cjs` | `ff75f854974e02751cdff9a432a96c2c488bfbf6f96d58fd13d90b68939dfc92` |
| `tests/gsd-validate-commit-sigpipe.test.cjs` | `715248bb17b0ed93c4ec04a9acdc47e60a5809695b776171c96a346716d6f78b` |
| `tests/hooks-opt-in.test.cjs` | `345fc9f0b4b5dc6c824fb62d001b05dfdaa93d712dadde65403b337dbf921b75` |

## r44 T9: capability ids

`capability-ids.json` is the sorted list of the 47 directory names of `capabilities/` at the tag (`git ls-tree --name-only v1.24.0 capabilities/`, the `capabilities/` prefix removed). The vendored `capabilities.json` holds only the 34 capabilities that have a `config` block, so it cannot say which capabilities exist; `gsd/core/tests/parity_roster.rs` reads this file against the README's capability table.

| File | sha256 |
|---|---|
| `capability-ids.json` | `26ff1c2d159a172857112224779b1e0580c07eab11446f09571ebbf8021abae2` |

## r44 T10: all of `gate-cutover/`

All 171 verdicts of `tests/fixtures/gate-cutover/` at the tag, copied byte for byte (`git show v1.24.0:tests/fixtures/gate-cutover/<file>.json`, each compared with `cmp`); the 161 new ones are the `ui-*`, `api-coverage-*`, `verify-*-drift*`, `tdd-*`, `prohibition-*`, `predicate-*`, `auto-mode-*`, `r2-*`, `r4-*` and remaining `decision-coverage-*` files. `arms.cjs`, which builds their fixture projects, is not vendored: the twins are `gsd/core/tests/projects/`. `gsd/core/tests/parity_rules/cutover.rs` classifies every file once, and `parity_rules.rs` requires the table and this directory to name the same 171.

| Set | sha256 |
|---|---|
| `cd gate-cutover && sha256sum *.json \| sha256sum` (sorted by name) | `b9a9882eae9960e65427037b6d99b65bf6b1ce8ef5a6f2800ced4ba4f78129dd` |

## K20c T18: the config reload

Vendored byte for byte from gsd-core v1.24.0 with `git show`: the hook (read by `gsd/core/src/hooks/config.rs`'s header only; upstream has no suite for it). Its `lib/hook-exit.js` is not vendored: a hook here does not exit.

| File | sha256 |
|---|---|
| `hooks/gsd-config-reload.js` | `45f335e9b2b1160cbb2b32bb6abdd4bdd2f65b9fc59f5e76863d6c40feb32848` |

## Plan 16 T19: the security capability

Vendored byte for byte from gsd-core v1.24.0 with `git show v1.24.0:<path>`, except `src/security.exports.txt`, which is **not upstream bytes**: the `export` lines of `src/security.cts` (`rg '^export'`) under a one-line header, the roster of the hardening library that `@gsd/security` does not port (plan 16). `gsd/security/tests/port.rs` compares the two agent bodies with the ports under `gsd/security/assets/agents/`. v1.24.0 deleted `tests/secure-phase-single-writer.test.cjs` and folded its checks into `tests/text-contracts.batch8.test.cjs` (its `secure-phase-single-writer` rows, #2119), which is not vendored: `port.rs` keeps the two cases it ported.

| File | sha256 |
|---|---|
| `agents/gsd-security-auditor.md` | `9155bb565b6716c68f7b80a8923001e5c80ec66cec839a38f025cfe83d474535` |
| `agents/gsd-security-auditor.compact.md` | `dcbe9569bfb6a728edd8d98c34015c08bba680b0974961c2fb3c2a18ca0a59f2` |
| `commands/gsd/secure-phase.md` | `1bc5b11bf6222fba66685d0f5e5632ba14707e17e0f750df316c02ccf7bb97ca` |
| `gsd-core/workflows/secure-phase.md` | `d11f5cc58c4b80acb5275e28edb7e4a09a5520d9cd169bf61eea8067ff3062ba` |
| `gsd-core/templates/SECURITY.md` | `4a60dd6efdc4667584afca619d360de22ee7cb7986abe3d6e268cd09b19eeb45` |
| `capabilities/security/capability.json` | `044618da9eef2908f90fe9939664afe9dc1034070ebc3df1dc0584607c1dbbfb` |
| `tests/secure-phase.test.cjs` | `72c8554e35a903e47346026c0e3ef1619584649bae782e984c209e217aebcfe3` |
| `tests/injection-blocking-config.test.cjs` | `8a4b6136de66b43419e401dd13a9549179073d2ba3e0d8b5924da8f329b151b4` |
| `src/security.exports.txt` | `3853519818471b0de01404cbab51fca172df52e0262a59dd97e0e044beaeff98` |
